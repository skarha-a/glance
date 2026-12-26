//! Gadgetbridge (fascia Garmin): `gadgetbridge/Gadgetbridge.db`, l'export automatico del
//! database SQLite di Gadgetbridge nella cartella di Syncthing. Si apre in sola lettura
//! (`immutable=1`: nessun file di journal nella cartella sincronizzata).
//!
//! Tabelle usate (formato di Gadgetbridge, verificato sul suo codice):
//! - `GARMIN_ACTIVITY_SAMPLE`: TIMESTAMP in **secondi**, STEPS = contatore **cumulativo** del
//!   giorno (si azzera a mezzanotte; −1 = non misurato).
//! - le altre tabelle `GARMIN_*`: TIMESTAMP in **millisecondi**.
//! - sonno: `GARMIN_EVENT_SAMPLE` con EVENT = 74, EVENT_TYPE 0 = inizio, 1 = fine; DATA = −2 se
//!   gli stadi sono stimati (in `GARMIN_ESTIMATED_SLEEP_STAGE_SAMPLE`), altrimenti in
//!   `GARMIN_SLEEP_STAGE_SAMPLE`. Ogni campione di stadio è la **fine** dello stadio (che parte
//!   dal campione precedente o dall'inizio della sessione). Stadi: 0 non misurabile, 1 sveglio,
//!   2 leggero, 3 profondo, 4 REM. Senza stadi la sessione intera conta come sonno.
//! - `GARMIN_SPO2_SAMPLE`: SPO2 in %, un campione al minuto, solo di notte.
//!
//! Il sonno vale per il giorno del risveglio; l'ora in cui ci si addormenta è in ore dalla
//! mezzanotte del giorno prima se è prima di mezzogiorno (01:30 → 25,5), così resta continua.

use crate::Metric;
use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate, Offset, TimeZone, Timelike};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::path::Path;

/// Minimo di campioni (minuti) perché una media del giorno conti (fascia indossata davvero).
const MIN_SAMPLES: usize = 60;

pub fn load(path: &Path, today: NaiveDate) -> Result<Vec<Metric>> {
    load_tz(path, today, &Local)
}

/// Indirizzo Bluetooth dell'ultimo dispositivo Garmin aggiunto a Gadgetbridge.
pub fn garmin_address(path: &Path) -> Option<String> {
    open(path).ok()?.query_row("SELECT IDENTIFIER FROM DEVICE WHERE TYPE_NAME LIKE 'GARMIN%' ORDER BY _id DESC LIMIT 1", [], |r| r.get(0)).ok()
}

pub fn load_tz<Tz: TimeZone>(path: &Path, today: NaiveDate, tz: &Tz) -> Result<Vec<Metric>> {
    let conn = open(path)?;
    let day_s = local_day(tz);
    let day_ms = |ts: i64| day_s(ts.div_euclid(1000));
    let mut out = Vec::new();

    // Passi: massimo del contatore cumulativo dopo l'ultimo azzeramento del giorno (un campione
    // a cavallo della mezzanotte può portare ancora il totale del giorno prima).
    let mut steps = Metric::new("gb.steps", "Passi", "passi", "Movimento", 0).with_better("higher");
    let mut last: Option<(NaiveDate, i64)> = None;
    // Ordinate in Rust e non con ORDER BY: senza indice SQLite ordina in un B-tree temporaneo
    // (~2× più lento); il sort stabile tiene i pari merito nell'ordine della tabella come SQLite.
    let mut act = rows_i(&conn, "SELECT TIMESTAMP, STEPS FROM GARMIN_ACTIVITY_SAMPLE WHERE STEPS >= 0")?;
    act.sort_by_key(|r| r.0);
    for (ts, v) in act {
        let Some(d) = day_s(ts) else { continue };
        let cur = steps.days.entry(d).or_insert(0.0);
        match last {
            Some((ld, lv)) if ld == d && v < lv => *cur = v as f64,
            _ => *cur = cur.max(v as f64),
        }
        last = Some((d, v));
    }

    // Minuti intensi (come Garmin: i vigorosi contano doppio); 0 nei giorni con passi.
    let mut intensity = Metric::new("gb.intensity", "Minuti intensi", "min", "Movimento", 0).with_better("higher");
    for d in steps.days.keys() {
        intensity.days.insert(*d, 0.0);
    }
    for (ts, m, v) in rows_ii(&conn, "SELECT TIMESTAMP, IFNULL(MODERATE,0), IFNULL(VIGOROUS,0) FROM GARMIN_INTENSITY_MINUTES_SAMPLE")? {
        if let Some(d) = day_ms(ts) {
            intensity.add(d, (m + 2 * v) as f64);
        }
    }
    out.push(steps);
    out.push(intensity);

    // Sonno.
    out.extend(sleep(&conn, tz)?);

    // Valori notturni / del giorno: l'ultimo del giorno.
    let mut hr = Metric::new("gb.hr_rest", "FC a riposo", "bpm", "Salute", 0).with_better("lower");
    for (ts, v) in rows_i(&conn, "SELECT TIMESTAMP, HEART_RATE FROM GARMIN_HEART_RATE_RESTING_SAMPLE WHERE HEART_RATE > 0 ORDER BY TIMESTAMP")? {
        if let Some(d) = day_ms(ts) {
            hr.days.insert(d, v as f64);
        }
    }
    let mut hrv = Metric::new("gb.hrv", "HRV notturna", "ms", "Salute", 0).with_better("higher");
    for (ts, v) in rows_i(&conn, "SELECT TIMESTAMP, LAST_NIGHT_AVERAGE FROM GARMIN_HRV_SUMMARY_SAMPLE WHERE LAST_NIGHT_AVERAGE > 0 ORDER BY TIMESTAMP")? {
        if let Some(d) = day_ms(ts) {
            hrv.days.insert(d, v as f64);
        }
    }
    out.push(hr);
    out.push(hrv);

    // Medie e massimi del giorno dai campioni al minuto.
    let mut stress = Metric::new("gb.stress", "Stress medio", "", "Salute", 0).with_better("lower");
    for (d, vs) in by_day(rows_f(&conn, "SELECT TIMESTAMP, STRESS FROM GARMIN_STRESS_SAMPLE WHERE STRESS BETWEEN 0 AND 100")?, &day_ms) {
        stress.days.insert(d, vs.iter().sum::<f64>() / vs.len() as f64);
    }
    let mut energy = Metric::new("gb.energy", "Body Battery massima", "", "Salute", 0).with_better("higher");
    for (d, vs) in by_day(rows_f(&conn, "SELECT TIMESTAMP, ENERGY FROM GARMIN_BODY_ENERGY_SAMPLE WHERE ENERGY BETWEEN 0 AND 100")?, &day_ms) {
        energy.days.insert(d, vs.iter().copied().fold(0.0, f64::max));
    }
    let mut resp = Metric::new("gb.resp", "Respirazione", "resp/min", "Salute", 1);
    for (d, vs) in by_day(rows_f(&conn, "SELECT TIMESTAMP, RESPIRATORY_RATE FROM GARMIN_RESPIRATORY_RATE_SAMPLE WHERE RESPIRATORY_RATE > 0")?, &day_ms) {
        resp.days.insert(d, vs.iter().sum::<f64>() / vs.len() as f64);
    }
    // SpO2: misurata solo di notte; i campioni dal mezzogiorno in poi valgono per il giorno dopo
    // (quello del risveglio, come il sonno). 0 = non misurato.
    let night_day = |ts: i64| day_ms(ts + 12 * 3_600_000);
    let mut spo2 = Metric::new("gb.spo2", "SpO2 notturna", "%", "Salute", 1).with_better("higher");
    let mut spo2_min = Metric::new("gb.spo2_min", "SpO2 minima", "%", "Salute", 0).with_better("higher");
    for (d, vs) in by_day(rows_f(&conn, "SELECT TIMESTAMP, SPO2 FROM GARMIN_SPO2_SAMPLE WHERE SPO2 BETWEEN 1 AND 100")?, &night_day) {
        spo2.days.insert(d, vs.iter().sum::<f64>() / vs.len() as f64);
        spo2_min.days.insert(d, vs.iter().copied().fold(f64::INFINITY, f64::min));
    }
    out.extend([stress, energy, resp, spo2, spo2_min]);

    for m in &mut out {
        m.days.retain(|d, _| *d <= today);
    }
    Ok(out)
}

/// Giorno locale di un timestamp in secondi, con memoria dell'ultimo giorno: i campioni al minuto
/// cadono quasi tutti nello stesso giorno del precedente e il fuso orario per ogni campione costa
/// (~70 ns × centinaia di migliaia). Il giorno [mezzanotte, mezzanotte + 24 h) si ricorda solo se
/// l'offset è lo stesso ai due estremi e nel mezzo (nei giorni del cambio d'ora: calcolo per campione).
fn local_day<Tz: TimeZone>(tz: &Tz) -> impl Fn(i64) -> Option<NaiveDate> + '_ {
    let memo = std::cell::Cell::new((0i64, 0i64, NaiveDate::MIN));
    move |ts: i64| {
        let (lo, hi, d) = memo.get();
        if lo <= ts && ts < hi {
            return Some(d);
        }
        let dt = tz.timestamp_opt(ts, 0).single()?;
        let d = dt.date_naive();
        let off = dt.offset().fix();
        let lo = ts - dt.num_seconds_from_midnight() as i64;
        let hi = lo + 86_400;
        let same = |t: i64| tz.timestamp_opt(t, 0).single().map(|x| x.offset().fix()) == Some(off);
        if same(lo) && same(hi - 1) {
            memo.set((lo, hi, d));
        }
        Some(d)
    }
}

fn open(path: &Path) -> Result<Connection> {
    // URI: i caratteri speciali del percorso vanno codificati.
    let mut p = String::new();
    for c in path.to_string_lossy().chars() {
        match c {
            '%' | '?' | '#' => p.push_str(&format!("%{:02X}", c as u32)),
            _ => p.push(c),
        }
    }
    Connection::open_with_flags(format!("file:{p}?immutable=1"), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("apertura di {}", path.display()))
}

/// Le tabelle mancano nei database di versioni vecchie di Gadgetbridge: nessuna riga.
fn missing_table(e: &rusqlite::Error) -> bool {
    e.to_string().contains("no such table")
}

fn rows<T>(conn: &Connection, sql: &str, f: impl Fn(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    let mut st = match conn.prepare(sql) {
        Ok(s) => s,
        Err(e) if missing_table(&e) => return Ok(Vec::new()),
        Err(e) => return Err(e).context("Gadgetbridge.db"),
    };
    let r = st.query_map([], f)?.collect::<rusqlite::Result<Vec<T>>>().context("Gadgetbridge.db")?;
    Ok(r)
}

fn rows_i(conn: &Connection, sql: &str) -> Result<Vec<(i64, i64)>> {
    rows(conn, sql, |r| Ok((r.get(0)?, r.get(1)?)))
}

fn rows_ii(conn: &Connection, sql: &str) -> Result<Vec<(i64, i64, i64)>> {
    rows(conn, sql, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
}

fn rows_f(conn: &Connection, sql: &str) -> Result<Vec<(i64, f64)>> {
    rows(conn, sql, |r| Ok((r.get(0)?, r.get(1)?)))
}

fn by_day(rs: Vec<(i64, f64)>, day: &impl Fn(i64) -> Option<NaiveDate>) -> BTreeMap<NaiveDate, Vec<f64>> {
    let mut m: BTreeMap<NaiveDate, Vec<f64>> = BTreeMap::new();
    for (ts, v) in rs {
        if let Some(d) = day(ts) {
            m.entry(d).or_default().push(v);
        }
    }
    m.retain(|_, vs| vs.len() >= MIN_SAMPLES);
    m
}

fn sleep<Tz: TimeZone>(conn: &Connection, tz: &Tz) -> Result<Vec<Metric>> {
    let mut total = Metric::new("gb.sleep", "Sonno", "h", "Sonno", 1).with_better("higher");
    let mut deep = Metric::new("gb.sleep_deep", "Sonno profondo", "h", "Sonno", 1).with_better("higher");
    let mut score = Metric::new("gb.sleep_score", "Punteggio del sonno", "", "Sonno", 0).with_better("higher");
    let mut bed = Metric::new("gb.bedtime", "Addormentamento", "ora", "Sonno", 1);
    let mut wake = Metric::new("gb.wake", "Risveglio", "ora", "Sonno", 1);

    let events = rows(conn, "SELECT TIMESTAMP, EVENT_TYPE, DATA FROM GARMIN_EVENT_SAMPLE WHERE EVENT = 74 ORDER BY TIMESTAMP", |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?))
    })?;
    let stages = rows_i(conn, "SELECT TIMESTAMP, STAGE FROM GARMIN_SLEEP_STAGE_SAMPLE ORDER BY TIMESTAMP")?;
    let estimated = rows_i(conn, "SELECT TIMESTAMP, STAGE FROM GARMIN_ESTIMATED_SLEEP_STAGE_SAMPLE ORDER BY TIMESTAMP")?;

    // Sessione più lunga del giorno, per l'ora di addormentamento e di risveglio.
    let mut longest: BTreeMap<NaiveDate, (f64, i64, i64)> = BTreeMap::new();
    let mut start: Option<i64> = None;
    for (ts, kind, data) in events {
        match kind {
            Some(0) => start = Some(ts),
            Some(1) => {
                let Some(s) = start.take() else { continue };
                if ts <= s {
                    continue;
                }
                let src = if data == Some(-2) { &estimated } else { &stages };
                let (asleep, deep_ms) = asleep_ms(src, s, ts);
                let Some(end) = tz.timestamp_millis_opt(ts).single() else { continue };
                let d = end.date_naive();
                total.add(d, asleep as f64 / 3_600_000.0);
                deep.add(d, deep_ms as f64 / 3_600_000.0);
                let e = longest.entry(d).or_insert((0.0, s, ts));
                if asleep as f64 > e.0 {
                    *e = (asleep as f64, s, ts);
                }
            }
            _ => {}
        }
    }
    for (d, (_, s, e)) in longest {
        if let (Some(s), Some(e)) = (tz.timestamp_millis_opt(s).single(), tz.timestamp_millis_opt(e).single()) {
            let h = hours(&s);
            bed.days.insert(d, if h < 12.0 { h + 24.0 } else { h });
            wake.days.insert(d, hours(&e));
        }
    }
    // Senza sessioni (es. stadi non ancora arrivati) i giorni con solo il totale non hanno "profondo".
    deep.days.retain(|d, v| *v > 0.0 || total.days.get(d).is_some_and(|t| *t > 0.0));

    for (ts, v) in rows_i(conn, "SELECT TIMESTAMP, SLEEP_SCORE FROM GARMIN_SLEEP_STATS_SAMPLE WHERE SLEEP_SCORE > 0 ORDER BY TIMESTAMP")? {
        if let Some(d) = tz.timestamp_millis_opt(ts).single().map(|t| t.date_naive()) {
            score.days.insert(d, v as f64);
        }
    }
    Ok(vec![total, deep, score, bed, wake])
}

/// Millisecondi di sonno (stadi 2, 3, 4) e di sonno profondo (3) fra `s` ed `e`.
fn asleep_ms(stages: &[(i64, i64)], s: i64, e: i64) -> (i64, i64) {
    let i = stages.partition_point(|(t, _)| *t <= s);
    let mut prev = s;
    let (mut asleep, mut deep, mut any) = (0, 0, false);
    for &(t, st) in stages[i..].iter().take_while(|(t, _)| *t <= e) {
        any = true;
        let dur = t - prev;
        if (2..=4).contains(&st) {
            asleep += dur;
        }
        if st == 3 {
            deep += dur;
        }
        prev = t;
    }
    if !any {
        return (e - s, 0);
    }
    (asleep, deep)
}

fn hours<Tz: TimeZone>(t: &DateTime<Tz>) -> f64 {
    t.hour() as f64 + t.minute() as f64 / 60.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, NaiveDateTime};

    /// O-12: il giorno locale con memoria è quello calcolato campione per campione, anche nei
    /// giorni del cambio d'ora (fuso del sistema: su questa macchina Europe/Rome, CET/CEST) e con
    /// timestamp in ordine sparso.
    #[test]
    fn giorno_locale_con_memoria_uguale_al_calcolo_diretto() {
        let direct = |ts: i64| Local.timestamp_opt(ts, 0).single().map(|d| d.date_naive());
        let memo = local_day(&Local);
        let start = NaiveDateTime::parse_from_str("2024-01-01 00:00", "%Y-%m-%d %H:%M").unwrap().and_utc().timestamp();
        let mut s = 1u64;
        for i in 0..(3 * 365 * 24 * 12) {
            let ts = start + i * 300 + 7;
            assert_eq!(memo(ts), direct(ts), "ts {ts}");
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let back = ts - (s >> 40) as i64 % 200_000;
            assert_eq!(memo(back), direct(back), "ts {back}");
        }
        let fo = FixedOffset::east_opt(-5 * 3600 - 1800).unwrap();
        let memo = local_day(&fo);
        for i in 0..100_000 {
            let ts = start + i * 997;
            assert_eq!(memo(ts), fo.timestamp_opt(ts, 0).single().map(|d| d.date_naive()));
        }
    }

    fn ms(s: &str) -> i64 {
        // Ore locali UTC+1.
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap().and_utc().timestamp_millis() - 3_600_000
    }

    fn db(dir: &Path) -> std::path::PathBuf {
        let p = dir.join("Gadgetbridge.db");
        let c = Connection::open(&p).unwrap();
        c.execute_batch(
            "CREATE TABLE GARMIN_ACTIVITY_SAMPLE (TIMESTAMP INTEGER, DEVICE_ID INTEGER, STEPS INTEGER);
             CREATE TABLE GARMIN_EVENT_SAMPLE (TIMESTAMP INTEGER, EVENT INTEGER, EVENT_TYPE INTEGER, DATA INTEGER);
             CREATE TABLE GARMIN_SLEEP_STAGE_SAMPLE (TIMESTAMP INTEGER, STAGE INTEGER);
             CREATE TABLE GARMIN_STRESS_SAMPLE (TIMESTAMP INTEGER, STRESS INTEGER);
             CREATE TABLE GARMIN_INTENSITY_MINUTES_SAMPLE (TIMESTAMP INTEGER, MODERATE INTEGER, VIGOROUS INTEGER);
             CREATE TABLE GARMIN_SPO2_SAMPLE (TIMESTAMP INTEGER, SPO2 INTEGER);",
        )
        .unwrap();
        // Passi: il 10 arriva a 5000; il primo campione dell'11 porta ancora 5000, poi riparte.
        for (t, v) in [("2026-11-10 09:00", 100), ("2026-11-10 20:00", 5000), ("2026-11-11 00:00", 5000), ("2026-11-11 00:15", 3), ("2026-11-11 10:00", 800)] {
            c.execute("INSERT INTO GARMIN_ACTIVITY_SAMPLE VALUES (?1, 1, ?2)", (ms(t) / 1000, v)).unwrap();
        }
        // Notte fra il 10 e l'11: 23:30 → 07:00, leggero fino all'1:00, profondo fino alle 3:00,
        // sveglio fino alle 3:30, REM fino alle 7:00.
        c.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 0, -1)", [ms("2026-11-10 23:30")]).unwrap();
        c.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 1, -1)", [ms("2026-11-11 07:00")]).unwrap();
        for (t, s) in [("2026-11-11 01:00", 2), ("2026-11-11 03:00", 3), ("2026-11-11 03:30", 1), ("2026-11-11 07:00", 4)] {
            c.execute("INSERT INTO GARMIN_SLEEP_STAGE_SAMPLE VALUES (?1, ?2)", (ms(t), s)).unwrap();
        }
        // Stress: 60 campioni l'11 (conta), 10 il 10 (troppo pochi); −1 = non valido.
        for i in 0..60 {
            c.execute("INSERT INTO GARMIN_STRESS_SAMPLE VALUES (?1, ?2)", (ms("2026-11-11 12:00") + i * 60_000, if i % 2 == 0 { 20 } else { 40 })).unwrap();
        }
        for i in 0..10 {
            c.execute("INSERT INTO GARMIN_STRESS_SAMPLE VALUES (?1, 50)", [ms("2026-11-10 12:00") + i * 60_000]).unwrap();
        }
        c.execute("INSERT INTO GARMIN_STRESS_SAMPLE VALUES (?1, -1)", [ms("2026-11-11 18:00")]).unwrap();
        c.execute("INSERT INTO GARMIN_INTENSITY_MINUTES_SAMPLE VALUES (?1, 10, 5)", [ms("2026-11-11 18:00")]).unwrap();
        // SpO2: notte fra il 10 e l'11, 30 minuti prima e 30 dopo la mezzanotte (98 e 94, una
        // punta a 90, uno 0 non misurato): tutto per l'11.
        for i in 0..60 {
            let v = if i == 45 { 90 } else if i < 30 { 98 } else { 94 };
            c.execute("INSERT INTO GARMIN_SPO2_SAMPLE VALUES (?1, ?2)", (ms("2026-11-10 23:30") + i * 60_000, v)).unwrap();
        }
        c.execute("INSERT INTO GARMIN_SPO2_SAMPLE VALUES (?1, 0)", [ms("2026-11-11 02:00")]).unwrap();
        p
    }

    #[test]
    fn metriche_del_giorno() {
        let dir = tempfile::tempdir().unwrap();
        let p = db(dir.path());
        let tz = FixedOffset::east_opt(3600).unwrap();
        let ms = load_tz(&p, "2026-11-11".parse().unwrap(), &tz).unwrap();
        let get = |id: &str| ms.iter().find(|m| m.id == id).unwrap();
        let d10: NaiveDate = "2026-11-10".parse().unwrap();
        let d11: NaiveDate = "2026-11-11".parse().unwrap();
        assert_eq!(get("gb.steps").days[&d10], 5000.0);
        assert_eq!(get("gb.steps").days[&d11], 800.0);
        assert_eq!(get("gb.intensity").days[&d10], 0.0);
        assert_eq!(get("gb.intensity").days[&d11], 20.0);
        assert_eq!(get("gb.sleep").days[&d11], 7.0);
        assert!(!get("gb.sleep").days.contains_key(&d10));
        assert_eq!(get("gb.sleep_deep").days[&d11], 2.0);
        assert_eq!(get("gb.bedtime").days[&d11], 23.5);
        assert_eq!(get("gb.wake").days[&d11], 7.0);
        assert_eq!(get("gb.stress").days[&d11], 30.0);
        assert!(!get("gb.stress").days.contains_key(&d10));
        assert_eq!(get("gb.spo2").days[&d11], (30.0 * 98.0 + 29.0 * 94.0 + 90.0) / 60.0);
        assert_eq!(get("gb.spo2_min").days[&d11], 90.0);
        assert!(!get("gb.spo2").days.contains_key(&d10));
        // Tabelle assenti: metriche vuote, nessun errore.
        assert!(get("gb.hrv").days.is_empty());
    }

    #[test]
    fn sessione_senza_stadi_e_dopo_mezzanotte() {
        let (s, e) = (ms("2026-11-11 01:30"), ms("2026-11-11 08:00"));
        assert_eq!(asleep_ms(&[], s, e), (e - s, 0));
        let tz = FixedOffset::east_opt(3600).unwrap();
        let t = tz.timestamp_millis_opt(s).unwrap();
        assert_eq!(hours(&t), 1.5);
    }
}
