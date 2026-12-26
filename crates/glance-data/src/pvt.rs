//! PVT-B (Psychomotor Vigilance Task breve, 3 minuti) fatto sul telefono: una sessione = un file
//! cifrato `data/<dispositivo>/pvt/<id>.glc`, scritto con la chiave pubblica (come gli eventi).
//!
//! Parametri ed esiti come nel PVT-B (Basner, Mollicone & Dinges, Acta
//! Astronautica 2011, PMC3197786): risposta valida se TR ≥ 100 ms, lapsus TR ≥ 355 ms (anche
//! ≥ 500 ms), nessuna risposta entro 30 s = lapsus con TR = 30 s; performance score
//! = 1 − (lapsus + falsi) / (stimoli validi + falsi). Gli arrotondamenti sono quelli dello script
//! (`round` di Python: metà al pari), così le due fonti si confrontano nello stesso CSV.

use crate::Metric;
use anyhow::{Result, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Timelike};
use glance_core::{PublicKey, SecretKey, Vault, vault::valid_name};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SOURCE: &str = "pvt";
pub const MIN_RT_MS: f64 = 100.0;
pub const LAPSE_B_MS: f64 = 355.0;
pub const LAPSE_CLASSIC_MS: f64 = 500.0;
pub const TIMEOUT_MS: f64 = 30_000.0;
/// Durata standard del PVT-B: solo queste sessioni entrano nelle metriche giornaliere
/// (quelle più corte sono prove).
pub const STANDARD_S: f64 = 180.0;
/// Durata del PVT nella batteria da 5 minuti (PVT → SART → 2-back): metriche a parte.
pub const BATTERY_S: f64 = 120.0;

/// Una prova: `valid` (TR ≥ 100 ms), `false` (tocco durante l'attesa → `rt_ms` nullo, o TR < 100 ms),
/// `timeout` (nessuna risposta entro 30 s, `rt_ms` = 30000).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Trial {
    pub n: u32,
    pub kind: String,
    pub rt_ms: Option<f64>,
    /// Attesa dopo il secondo di feedback: per uno stimolo quella vera (dalla fine del feedback al
    /// fotogramma dello stimolo), per una falsa partenza nell'attesa quella estratta (0–3000 ms).
    pub isi_ms: f64,
    /// Dall'inizio del test: allo stimolo (o al tocco, per una falsa partenza nell'attesa).
    pub t_ms: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Summary {
    /// Stimoli validi (TR ≥ 100 ms, compresi i timeout).
    pub n_stimuli: u32,
    pub rt_median_ms: f64,
    pub rt_mean_ms: f64,
    /// 1/TR medio, in 1/s.
    pub speed_mean: f64,
    /// TR medio del 10% più veloce.
    pub rt_fast10_ms: f64,
    /// 1/TR medio del 10% più lento, in 1/s.
    pub speed_slow10: f64,
    pub lapses_355: u32,
    pub lapses_500: u32,
    pub false_starts: u32,
    /// 100 · (1 − (lapsus_355 + falsi) / (stimoli + falsi)).
    pub score_pct: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Session {
    pub format: u32,
    pub id: String,
    /// Id della batteria da 5 minuti di cui fa parte (stesso id in `cognitivi`); vuoto = PVT da solo
    /// (tutte le sessioni fino al 2026-11-19). Facoltativo: i file già scritti restano validi.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub battery: String,
    /// Inizio del test, secondi Unix.
    pub start: i64,
    /// Offset locale da UTC all'inizio, in minuti.
    pub utc_offset_min: i32,
    pub duration_s: f64,
    /// Karolinska Sleepiness Scale 1 (estremamente sveglio) – 9 (molto assonnato, lotto contro il sonno).
    pub kss: u8,
    /// Nebbia mentale 0 (testa lucida) – 10 (peggiore).
    pub fog: u8,
    /// Contesto facoltativo (id: before_lunch, after_lunch, after_gym, just_woke, evening).
    #[serde(default)]
    pub context: Vec<String>,
    /// Ricalcolato dalle prove a ogni salvataggio e lettura: qui solo per chi legge il file da fuori.
    #[serde(default)]
    pub summary: Summary,
    pub trials: Vec<Trial>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Stored {
    pub rel: String,
    pub device: String,
    #[serde(flatten)]
    pub session: Session,
}

/// `round(x, nd)` di Python: sul valore binario esatto, metà al pari (lo fa anche `format!`).
fn round_py(x: f64, nd: usize) -> f64 {
    format!("{x:.nd$}").parse().unwrap_or(x)
}

fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 { sorted[n / 2] } else { (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0 }
}

fn mean(v: impl Iterator<Item = f64>) -> f64 {
    let (s, n) = v.fold((0.0, 0usize), |(s, n), x| (s + x, n + 1));
    s / n as f64
}

/// Esiti della sessione; `None` se non c'è nessuno stimolo valido (come lo script: niente salvato).
/// I calcoli si fanno in secondi come in Python.
pub fn summarize(trials: &[Trial]) -> Option<Summary> {
    let mut rts: Vec<f64> = trials
        .iter()
        .filter(|t| t.kind == "valid" || t.kind == "timeout")
        .filter_map(|t| t.rt_ms)
        .map(|ms| ms / 1000.0)
        .collect();
    let fs = trials.iter().filter(|t| t.kind == "false").count() as u32;
    if rts.is_empty() {
        return None;
    }
    let lap_b = rts.iter().filter(|r| **r >= LAPSE_B_MS / 1000.0).count() as u32;
    let lap_c = rts.iter().filter(|r| **r >= LAPSE_CLASSIC_MS / 1000.0).count() as u32;
    let n = rts.len();
    let mean_rt = mean(rts.iter().copied());
    let speed = mean(rts.iter().map(|r| 1.0 / r));
    rts.sort_by(f64::total_cmp);
    // max(1, round(len * 0.10)) con l'arrotondamento al pari di Python.
    let k = ((n as f64 * 0.10).round_ties_even() as usize).max(1);
    Some(Summary {
        n_stimuli: n as u32,
        rt_median_ms: round_py(median(&rts) * 1000.0, 1),
        rt_mean_ms: round_py(mean_rt * 1000.0, 1),
        speed_mean: round_py(speed, 3),
        rt_fast10_ms: round_py(mean(rts[..k].iter().copied()) * 1000.0, 1),
        speed_slow10: round_py(mean(rts[n - k..].iter().map(|r| 1.0 / r)), 3),
        lapses_355: lap_b,
        lapses_500: lap_c,
        false_starts: fs,
        score_pct: round_py(100.0 * (1.0 - (lap_b + fs) as f64 / (n as u32 + fs) as f64), 1),
    })
}

/// Id dei contesti che l'app propone (gli altri si rifiutano: niente testo libero nel file).
pub const CONTEXTS: [(&str, &str); 5] = [
    ("just_woke", "appena sveglio"),
    ("before_lunch", "prima di pranzo"),
    ("after_lunch", "dopo pranzo"),
    ("after_gym", "dopo palestra"),
    ("evening", "sera"),
];

pub fn context_label(id: &str) -> &str {
    CONTEXTS.iter().find(|(i, _)| *i == id).map_or(id, |(_, l)| l)
}

impl Session {
    pub fn validate(&self) -> Result<()> {
        if self.format != 1 {
            bail!("formato PVT sconosciuto: {}", self.format);
        }
        if !valid_name(&self.id) {
            bail!("id non valido");
        }
        if !self.battery.is_empty() && !valid_name(&self.battery) {
            bail!("id della batteria non valido");
        }
        if !(1..=9).contains(&self.kss) {
            bail!("KSS fuori scala (1–9)");
        }
        if self.fog > 10 {
            bail!("nebbia mentale fuori scala (0–10)");
        }
        if !(self.duration_s.is_finite() && self.duration_s > 0.0 && self.duration_s <= 600.0) {
            bail!("durata non valida");
        }
        if self.start < 1_500_000_000 || self.utc_offset_min.abs() > 18 * 60 {
            bail!("inizio non valido");
        }
        if self.context.len() > CONTEXTS.len() || !self.context.iter().all(|c| CONTEXTS.iter().any(|(i, _)| i == c)) {
            bail!("contesto non valido");
        }
        let fin = |x: f64| x.is_finite() && x >= 0.0;
        for (i, t) in self.trials.iter().enumerate() {
            let ok = t.n as usize == i + 1
                && fin(t.isi_ms)
                && t.isi_ms <= 10_000.0
                && fin(t.t_ms)
                && match (t.kind.as_str(), t.rt_ms) {
                    ("valid", Some(r)) => fin(r) && (MIN_RT_MS..TIMEOUT_MS).contains(&r),
                    ("timeout", Some(r)) => r == TIMEOUT_MS,
                    ("false", None) => true,
                    ("false", Some(r)) => fin(r) && r < MIN_RT_MS,
                    _ => false,
                };
            if !ok {
                bail!("prova {} non valida", i + 1);
            }
        }
        if summarize(&self.trials).is_none() {
            bail!("nessuno stimolo valido");
        }
        Ok(())
    }

    /// Inizio in ora locale (con l'offset salvato).
    pub fn local_start(&self) -> Option<NaiveDateTime> {
        DateTime::from_timestamp(self.start + self.utc_offset_min as i64 * 60, 0).map(|d| d.naive_utc())
    }
}

/// Salva una sessione (gli esiti si ricalcolano dalle prove). Restituisce il percorso relativo.
pub fn save(vault: &Vault, pk: &PublicKey, device: &str, s: &Session) -> Result<String> {
    s.validate()?;
    let mut s = s.clone();
    s.summary = summarize(&s.trials).unwrap_or_default();
    let rel = Vault::rel_path(device, SOURCE, &s.id)?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(&s)?)?;
    Ok(rel)
}

/// Tutte le sessioni valide di tutti i dispositivi, dalla più vecchia.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<Vec<Stored>> {
    let rels: Vec<(String, String)> = vault.list()?.into_iter().filter_map(|r| crate::device_of(&r, SOURCE).map(|d| (r, d))).collect();
    let parsed = crate::par_map(&rels, |(rel, _)| {
        crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<Session>(&p).ok()).filter(|s| s.validate().is_ok())
    });
    let mut out: Vec<Stored> = rels
        .into_iter()
        .zip(parsed)
        .filter_map(|((rel, device), s)| {
            let mut s = s?;
            s.summary = summarize(&s.trials)?;
            Some(Stored { rel, device, session: s })
        })
        .collect();
    out.sort_by(|a, b| (a.session.start, &a.session.id).cmp(&(b.session.start, &b.session.id)));
    Ok(out)
}

/// Elimina una sessione (registrata per errore). Accetta solo percorsi del PVT
/// (`data/<dispositivo>/pvt/<id>.glc`): niente altri file del vault.
pub fn delete(vault: &Vault, rel: &str) -> Result<()> {
    if crate::device_of(rel, SOURCE).is_none() {
        bail!("non è una sessione del PVT: {rel}");
    }
    std::fs::remove_file(vault.root.join(rel))?;
    Ok(())
}

/// Metriche giornaliere (gruppo "Vigilanza", tutte "meno è meglio"), solo sessioni di 3 minuti:
/// TR mediano del giorno (mediana delle mediane delle sessioni), lapsus medi (≥ 355 ms) per
/// sessione, TR mediano della mattina (< 12) e del pomeriggio (12–18). Le sessioni da 120 s della batteria
/// hanno due metriche a parte (`pvt.rt_bat`, `pvt.lapses_bat`): con durate diverse i lapsus non si sommano.
pub fn metrics(sessions: &[Stored]) -> Vec<Metric> {
    let mut by_day: BTreeMap<NaiveDate, Vec<(u32, &Summary)>> = BTreeMap::new();
    for s in sessions.iter().map(|s| &s.session).filter(|s| (s.duration_s - STANDARD_S).abs() < 0.5) {
        let Some(t) = s.local_start() else { continue };
        by_day.entry(t.date()).or_default().push((t.hour(), &s.summary));
    }
    let mk = |id: &str, name: &str, unit: &str, dec: u8| Metric::new(id, name, unit, "Vigilanza", dec).with_better("lower");
    let mut rt = mk("pvt.rt", "PVT: TR mediano", "ms", 0);
    let mut lapses = mk("pvt.lapses", "PVT: lapsus", "", 1);
    let mut am = mk("pvt.rt_am", "PVT: TR mattina", "ms", 0);
    let mut pm = mk("pvt.rt_pm", "PVT: TR pomeriggio", "ms", 0);
    let med = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        median(&v)
    };
    for (day, list) in &by_day {
        rt.days.insert(*day, med(list.iter().map(|(_, s)| s.rt_median_ms).collect()));
        lapses.days.insert(*day, mean(list.iter().map(|(_, s)| s.lapses_355 as f64)));
        let band = |lo: u32, hi: u32| list.iter().filter(|(h, _)| (lo..hi).contains(h)).map(|(_, s)| s.rt_median_ms).collect::<Vec<_>>();
        let (a, p) = (band(0, 12), band(12, 18));
        if !a.is_empty() {
            am.days.insert(*day, med(a));
        }
        if !p.is_empty() {
            pm.days.insert(*day, med(p));
        }
    }
    let mut rt_b = mk("pvt.rt_bat", "PVT batteria: TR mediano", "ms", 0);
    let mut lap_b = mk("pvt.lapses_bat", "PVT batteria: lapsus", "", 1);
    let mut bat: BTreeMap<NaiveDate, Vec<&Summary>> = BTreeMap::new();
    for s in sessions.iter().map(|s| &s.session).filter(|s| (s.duration_s - BATTERY_S).abs() < 0.5) {
        if let Some(t) = s.local_start() {
            bat.entry(t.date()).or_default().push(&s.summary);
        }
    }
    for (day, list) in &bat {
        rt_b.days.insert(*day, med(list.iter().map(|s| s.rt_median_ms).collect()));
        lap_b.days.insert(*day, mean(list.iter().map(|s| s.lapses_355 as f64)));
    }
    vec![rt, lapses, am, pm, rt_b, lap_b].into_iter().filter(|m| !m.days.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(n: u32, kind: &str, rt: Option<f64>) -> Trial {
        Trial { n, kind: kind.into(), rt_ms: rt, isi_ms: 1500.0, t_ms: n as f64 * 3000.0 }
    }

    /// Prove dai TR in secondi del CSV dello script ("" = falsa partenza nell'attesa).
    fn from_py(rows: &[(&str, &str)]) -> Vec<Trial> {
        rows.iter()
            .enumerate()
            .map(|(i, (k, r))| {
                let kind = match *k {
                    "valida" => "valid",
                    "timeout" => "timeout",
                    _ => "false",
                };
                tr(i as u32 + 1, kind, r.parse::<f64>().ok().map(|s| s * 1000.0))
            })
            .collect()
    }

    /// Valori attesi calcolati con `summarize` di `pvt_v1.0.py` sugli stessi TR.
    #[test]
    fn esiti_come_lo_script_python() {
        let rows = [
            ("valida", "0.2512"), ("valida", "0.3101"), ("falsa_partenza", ""), ("valida", "0.2875"),
            ("valida", "0.4999"), ("valida", "0.5000"), ("falsa_partenza", "0.0831"), ("valida", "0.3550"),
            ("valida", "0.3549"), ("timeout", "30.0000"), ("valida", "0.2203"), ("valida", "0.1999"),
            ("valida", "0.6620"), ("valida", "0.3333"), ("valida", "0.2950"), ("valida", "0.3125"),
            ("valida", "0.2788"), ("valida", "0.4012"), ("valida", "0.2654"), ("valida", "0.3001"),
            ("valida", "0.2477"), ("valida", "0.3890"), ("valida", "0.2990"), ("valida", "0.3145"),
            ("valida", "0.2711"),
        ];
        let s = summarize(&from_py(&rows)).unwrap();
        // python3 -c 'import pvt; print(pvt.summarize(...))' (vedi docs/PIANO.md, sezione PVT-B)
        assert_eq!(
            s,
            Summary {
                n_stimuli: 23,
                rt_median_ms: 310.1,
                rt_mean_ms: 1623.8,
                speed_mean: 3.087,
                rt_fast10_ms: 210.1,
                speed_slow10: 0.772,
                lapses_355: 7,
                lapses_500: 3,
                false_starts: 2,
                score_pct: 64.0,
            }
        );
        // Numero pari di stimoli, k = round(2.5) = 2 (metà al pari, come Python).
        let even: Vec<Trial> = (1..=25).map(|i| tr(i, "valid", Some(200.0 + i as f64 * 10.0))).collect();
        let s = summarize(&even).unwrap();
        assert_eq!((s.rt_fast10_ms, s.speed_slow10, s.rt_median_ms), (215.0, 2.247, 330.0));
        assert!(summarize(&[tr(1, "false", None)]).is_none());
    }

    /// Con `GLANCE_PVT_CSV` = cartella dei CSV di uno script di riferimento, si confronta con le sue righe di esiti.
    #[test]
    fn esiti_come_il_csv_dello_script() {
        let Some(dir) = std::env::var_os("GLANCE_PVT_CSV").map(std::path::PathBuf::from) else { return };
        let (Ok(trials), Ok(sessions)) = (std::fs::read_to_string(dir.join("pvt_trials.csv")), std::fs::read_to_string(dir.join("pvt.csv"))) else {
            return;
        };
        let head: Vec<&str> = sessions.lines().next().unwrap().split(',').collect();
        for row in sessions.lines().skip(1) {
            let cols: Vec<&str> = row.split(',').collect();
            let col = |name: &str| cols[head.iter().position(|h| *h == name).unwrap()];
            let rows: Vec<(&str, &str)> = trials
                .lines()
                .skip(1)
                .filter_map(|l| {
                    let c: Vec<&str> = l.split(',').collect();
                    (c[0] == col("sessione")).then(|| (c[2], c.get(3).copied().unwrap_or("")))
                })
                .collect();
            let s = summarize(&from_py(&rows)).unwrap();
            let f = |n: &str| col(n).parse::<f64>().unwrap();
            assert_eq!(s.n_stimuli as f64, f("n_stimoli"));
            assert_eq!(s.rt_median_ms, f("tr_mediano_ms"));
            assert_eq!(s.rt_mean_ms, f("tr_medio_ms"));
            assert_eq!(s.speed_mean, f("inv_tr_medio"));
            assert_eq!(s.rt_fast10_ms, f("tr_10pct_veloci_ms"));
            assert_eq!(s.speed_slow10, f("inv_tr_10pct_lenti"));
            assert_eq!(s.lapses_355 as f64, f("lapsus_355"));
            assert_eq!(s.lapses_500 as f64, f("lapsus_500"));
            assert_eq!(s.false_starts as f64, f("false_partenze"));
            assert_eq!(s.score_pct, f("perf_score_pct"));
        }
    }

    use crate::test_vault as vault;

    fn session(id: &str, start: i64, rts: &[f64]) -> Session {
        let mut trials: Vec<Trial> = rts.iter().enumerate().map(|(i, r)| tr(i as u32 + 1, "valid", Some(*r))).collect();
        trials.push(tr(trials.len() as u32 + 1, "false", None));
        Session {
            format: 1,
            id: id.into(),
            battery: String::new(),
            start,
            utc_offset_min: 60,
            duration_s: 180.0,
            kss: 6,
            fog: 4,
            context: vec!["after_lunch".into()],
            summary: Summary::default(),
            trials,
        }
    }

    #[test]
    fn salva_rileggi_cifrato() {
        let (_d, v, pk, sk) = vault();
        // 2026-11-24 09:30 e 15:00 ora locale (UTC+1), poi il 25 alle 12:10.
        let s1 = session("p1", 1_795_509_000, &[300.0, 320.0, 340.0]);
        let s2 = session("p2", 1_795_528_800, &[400.0, 420.0, 360.0]);
        let s3 = Session { duration_s: 30.0, ..session("p3", 1_795_528_900, &[900.0]) };
        let s4 = session("p4", 1_795_605_000, &[250.0]);
        let rel = save(&v, &pk, "tel-a", &s1).unwrap();
        assert_eq!(rel, "data/tel-a/pvt/p1.glc");
        for s in [&s2, &s3, &s4] {
            save(&v, &pk, "tel-a", s).unwrap();
        }
        // Il file è cifrato (niente JSON in chiaro) e la sua AAD è il percorso.
        let raw = std::fs::read(v.root.join(&rel)).unwrap();
        assert!(raw.starts_with(b"GLC1") && !raw.windows(5).any(|w| w == b"trial"));
        let json: serde_json::Value = serde_json::from_slice(&v.read_sealed(&sk, &rel).unwrap()).unwrap();
        assert_eq!(json["format"], 1);
        assert_eq!(json["summary"]["rt_median_ms"], 320.0);
        assert_eq!(json["summary"]["false_starts"], 1);
        assert_eq!(json["trials"][3]["rt_ms"], serde_json::Value::Null);
        assert_eq!(json["context"][0], "after_lunch");

        let all = load(&v, &sk).unwrap();
        assert_eq!(all.iter().map(|s| s.session.id.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3", "p4"]);
        assert_eq!(all[0].session.summary.score_pct, 75.0);
        assert_eq!(all[0].device, "tel-a");

        let ms = metrics(&all);
        let get = |id: &str| ms.iter().find(|m| m.id == id).unwrap();
        let d18: NaiveDate = "2026-11-24".parse().unwrap();
        let d19: NaiveDate = "2026-11-25".parse().unwrap();
        // p3 (30 s) è una prova: non conta.
        assert_eq!(get("pvt.rt").days[&d18], (320.0 + 400.0) / 2.0);
        assert_eq!(get("pvt.lapses").days[&d18], 1.5);
        assert_eq!(get("pvt.rt_am").days[&d18], 320.0);
        assert_eq!(get("pvt.rt_pm").days[&d18], 400.0);
        assert_eq!(get("pvt.rt_pm").days[&d19], 250.0);
        assert!(!get("pvt.rt_am").days.contains_key(&d19));
        assert!(ms.iter().all(|m| m.id != "pvt.rt_bat"), "nessuna sessione da 120 s");
        // Batteria: 120 s, metriche a parte; il campo battery si salva e si rilegge.
        let b = Session { duration_s: 120.0, battery: "bat1".into(), ..session("p5", 1_795_529_000, &[500.0, 600.0]) };
        save(&v, &pk, "tel-a", &b).unwrap();
        let all = load(&v, &sk).unwrap();
        assert_eq!(all.iter().find(|s| s.session.id == "p5").unwrap().session.battery, "bat1");
        let ms = metrics(&all);
        let get = |id: &str| ms.iter().find(|m| m.id == id).unwrap();
        assert_eq!(get("pvt.rt_bat").days[&d18], 550.0);
        assert_eq!(get("pvt.lapses_bat").days[&d18], 2.0);
        assert_eq!(get("pvt.rt").days[&d18], (320.0 + 400.0) / 2.0, "la batteria non entra nel PVT da 3 minuti");
        let json: serde_json::Value = serde_json::from_slice(&v.read_sealed(&sk, &rel).unwrap()).unwrap();
        assert!(json.get("battery").is_none(), "PVT da solo: niente campo battery, file come prima");
        assert!(ms.iter().all(|m| m.group == "Vigilanza" && m.better == "lower"));
    }

    #[test]
    fn elimina_solo_sessioni_pvt() {
        let (_d, v, pk, sk) = vault();
        let rel = save(&v, &pk, "tel-a", &session("p1", 1_795_509_000, &[300.0])).unwrap();
        save(&v, &pk, "tel-a", &session("p2", 1_795_509_100, &[310.0])).unwrap();
        let ev = crate::events::Event {
            id: "e1".into(), date: "2026-11-24".parse().unwrap(), time: None, text: "x".into(), note: String::new(),
            emotions: vec![], emotion: None, intensity: None, created: 1,
        };
        let ev_rel = crate::events::save(&v, &pk, "tel-a", &ev).unwrap();
        for bad in [ev_rel.as_str(), "glance-vault.json", "data/tel-a/pvt/../events/e1.glc", "data/tel-a/pvt/p1.json", "data/tel-a/pvt"] {
            assert!(delete(&v, bad).is_err(), "{bad}");
        }
        assert!(v.root.join(&ev_rel).is_file() && v.root.join("glance-vault.json").is_file());
        delete(&v, &rel).unwrap();
        assert!(!v.root.join(&rel).exists());
        assert_eq!(load(&v, &sk).unwrap().iter().map(|s| s.session.id.as_str()).collect::<Vec<_>>(), ["p2"]);
        assert!(delete(&v, &rel).is_err(), "già eliminata");
    }

    #[test]
    fn validazione() {
        let (_d, v, pk, _sk) = vault();
        let ok = session("p1", 1_795_509_000, &[300.0]);
        assert!(save(&v, &pk, "tel-a", &ok).is_ok());
        let bad = |f: &dyn Fn(&mut Session)| {
            let mut s = ok.clone();
            f(&mut s);
            save(&v, &pk, "tel-a", &s).is_err()
        };
        assert!(bad(&|s| s.format = 2));
        assert!(bad(&|s| s.id = "../x".into()));
        assert!(bad(&|s| s.kss = 0));
        assert!(bad(&|s| s.kss = 10));
        assert!(bad(&|s| s.battery = "../b".into()));
        assert!(bad(&|s| s.fog = 11));
        assert!(bad(&|s| s.duration_s = f64::NAN));
        assert!(bad(&|s| s.context = vec!["testo libero".into()]));
        assert!(bad(&|s| s.trials[0].rt_ms = Some(99.0)), "valida sotto i 100 ms");
        assert!(bad(&|s| s.trials[0].rt_ms = None));
        assert!(bad(&|s| s.trials[0].kind = "timeout".into()), "timeout senza 30 s");
        assert!(bad(&|s| s.trials[1].rt_ms = Some(150.0)), "falsa partenza con TR ≥ 100 ms");
        assert!(bad(&|s| s.trials[1].n = 5), "numerazione");
        assert!(bad(&|s| s.trials.clear()), "nessuno stimolo valido");
        assert!(bad(&|s| s.trials[0].kind = "boh".into()));
        // Un file con un percorso diverso da quello con cui è stato scritto non si apre (AAD).
        std::fs::create_dir_all(v.root.join("data/tel-a/events")).unwrap();
        std::fs::copy(v.root.join("data/tel-a/pvt/p1.glc"), v.root.join("data/tel-a/pvt/p2.glc")).unwrap();
        assert_eq!(load(&v, &_sk).unwrap().len(), 1);
    }
}
