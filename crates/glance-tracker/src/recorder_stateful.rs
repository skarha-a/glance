//! Fase 3 del bug hunt: sequenze casuali di eventi del tracker (finestre, inattività retroattiva,
//! sospensioni, giorni che passano, salvataggi riusciti o falliti) confrontate con un modello.
//! Il "disco" tiene, per giorno, l'ultimo salvataggio riuscito (come il file `<data>_<sessione>`).
//! `cargo test -p glance-tracker recorder_stateful -- --nocapture`

use crate::recorder::{Recorder, Span, State};
use chrono::{FixedOffset, NaiveDate, TimeZone};
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const D13: i64 = 1_794_524_400; // 2026-11-13 00:00 UTC+1

fn tz() -> FixedOffset {
    FixedOffset::east_opt(3600).unwrap()
}

fn date_of(t: i64) -> NaiveDate {
    tz().timestamp_opt(t, 0).unwrap().date_naive()
}

fn app(i: u64) -> State {
    State::App { app: ["firefox", "anki", "", "code"][i as usize % 4].into(), title: String::new() }
}

/// Modello: intervalli chiusi + intervallo aperto, con la stessa regola del recorder
/// ("il passato già chiuso non cambia": `at` limitato all'inizio dell'intervallo aperto).
#[derive(Default)]
struct Model {
    closed: Vec<(State, i64, i64)>,
    current: Option<(State, i64)>,
}

impl Model {
    fn set(&mut self, st: Option<State>, at: i64) {
        if self.current.as_ref().map(|c| &c.0) == st.as_ref() {
            return;
        }
        let at = self.current.as_ref().map_or(at, |(_, s)| at.max(*s));
        if let Some((s0, start)) = self.current.take() && at > start {
            self.closed.push((s0, start, at));
        }
        self.current = st.map(|s| (s, at));
    }

    /// Come `Recorder::roll`: a mezzanotte l'intervallo aperto si chiude e riparte (il giorno
    /// prima non cambia più, nemmeno con un'inattività retroattiva).
    fn roll(&mut self, now: i64) {
        while let Some((st, start)) = self.current.clone() {
            let mid = tz().from_local_datetime(&date_of(start).succ_opt().unwrap().and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp();
            if mid > now {
                break;
            }
            self.closed.push((st.clone(), start, mid));
            self.current = Some((st, mid));
        }
    }

    /// Intervalli per giorno, divisi a mezzanotte e uniti se contigui e uguali.
    fn by_day(&self) -> BTreeMap<NaiveDate, Vec<Span>> {
        let mut out: BTreeMap<NaiveDate, Vec<Span>> = BTreeMap::new();
        for (st, s, e) in &self.closed {
            let mut s = *s;
            while s < *e {
                let d = date_of(s);
                let mid = tz().from_local_datetime(&d.succ_opt().unwrap().and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp();
                let cut = mid.min(*e);
                push_merge(out.entry(d).or_default(), Span { s, e: cut, state: st.clone() });
                s = cut;
            }
        }
        out
    }
}

fn push_merge(v: &mut Vec<Span>, sp: Span) {
    match v.last_mut() {
        Some(l) if l.e == sp.s && l.state == sp.state => l.e = sp.e,
        _ => v.push(sp),
    }
}

fn normalize(spans: &[Span]) -> Vec<Span> {
    let mut v = Vec::new();
    for s in spans {
        push_merge(&mut v, s.clone());
    }
    v
}

fn check_day(d: NaiveDate, spans: &[Span]) -> Result<(), String> {
    for (i, s) in spans.iter().enumerate() {
        if s.s >= s.e {
            return Err(format!("I-30 {d}: intervallo vuoto o rovesciato {s:?}"));
        }
        if date_of(s.s) != d || date_of(s.e - 1) != d {
            return Err(format!("I-30 {d}: intervallo fuori dal giorno {s:?}"));
        }
        if i > 0 && spans[i - 1].e > s.s {
            return Err(format!("I-30 {d}: sovrapposti {:?} {s:?}", spans[i - 1]));
        }
    }
    Ok(())
}

fn run_seq(seed: u64, len: u64, fail_pct: u64) -> Result<(), String> {
    let mut r = Rng(seed);
    let mut rec = Recorder::new(tz());
    let mut m = Model::default();
    let mut disk: BTreeMap<NaiveDate, Vec<Span>> = BTreeMap::new();
    let mut now = D13 - 3 * 3600 + r.below(6 * 3600) as i64;
    let mut log = Vec::new();
    let set = |rec: &mut Recorder<FixedOffset>, m: &mut Model, st: Option<State>, at: i64| {
        rec.set(st.clone(), at);
        m.set(st, at);
    };
    set(&mut rec, &mut m, Some(app(0)), now);
    log.push(format!("start {now}"));
    for _ in 0..(1 + r.below(len)) {
        match r.below(100) {
            0..=29 => {
                now += 1 + r.below(10) as i64;
                rec.roll(now);
                m.roll(now);
                log.push(format!("tick {now}"));
            }
            30..=49 => {
                let st = app(r.below(4));
                set(&mut rec, &mut m, Some(st.clone()), now);
                log.push(format!("finestra {st:?} {now}"));
            }
            50..=59 => {
                let at = now - 180;
                set(&mut rec, &mut m, Some(State::Idle), at);
                log.push(format!("inattivo da {at}"));
            }
            60..=64 => {
                set(&mut rec, &mut m, Some(State::Locked), now);
                log.push(format!("bloccato {now}"));
            }
            65..=74 => {
                now += r.below(30_000) as i64;
                rec.roll(now);
                m.roll(now);
                log.push(format!("passa il tempo → {now}"));
            }
            75..=79 => {
                // Sospensione come nel ciclo principale: buco dall'ultimo giro, poi di nuovo attivo.
                set(&mut rec, &mut m, None, now);
                now += 60 + r.below(40_000) as i64;
                let st = app(r.below(4));
                set(&mut rec, &mut m, Some(st), now);
                log.push(format!("sospeso, ripresa {now}"));
            }
            _ => {
                let out = rec.flush(now);
                m.roll(now);
                let ok = r.below(100) >= fail_pct;
                log.push(format!("flush {now} {} giorni {}", out.len(), if ok { "ok" } else { "FALLITO" }));
                if ok {
                    for (d, spans) in out {
                        check_day(d, &spans).map_err(|e| format!("seed {seed}: {e}\n  {}", log.join("\n  ")))?;
                        disk.insert(d, spans);
                        rec.saved(d, now);
                    }
                }
            }
        }
    }
    // Uscita: si chiude e si salva (riuscito).
    set(&mut rec, &mut m, None, now);
    for (d, spans) in rec.flush(now) {
        check_day(d, &spans).map_err(|e| format!("seed {seed}: {e}\n  {}", log.join("\n  ")))?;
        disk.insert(d, spans);
        rec.saved(d, now);
    }
    log.push(format!("uscita {now}"));
    let want = m.by_day();
    for (d, w) in &want {
        let got = disk.get(d).map(|v| normalize(v)).unwrap_or_default();
        if &got != w {
            let secs = |v: &[Span]| v.iter().map(|s| s.e - s.s).sum::<i64>();
            return Err(format!(
                "seed {seed}: I-32 giorno {d}: su disco {} s in {} intervalli, attesi {} s in {}\n  su disco {got:?}\n  attesi   {w:?}\n  {}",
                secs(&got), got.len(), secs(w), w.len(), log.join("\n  ")
            ));
        }
    }
    for d in disk.keys() {
        if !want.contains_key(d) && !disk[d].is_empty() {
            return Err(format!("seed {seed}: giorno {d} su disco ma non nel modello"));
        }
    }
    Ok(())
}

fn sequenze(seed0: u64, n: u64, len: u64, fail_pct: u64) -> Vec<String> {
    (0..n).filter_map(|k| run_seq(seed0 + k, len, fail_pct).err()).collect()
}

#[test]
fn sequenze_senza_errori_di_scrittura() {
    let f = sequenze(20261117, 1000, 50, 0);
    assert!(f.is_empty(), "{} fallimenti su 1000; primo:\n{}", f.len(), f[0]);
}

#[test]
fn sequenze_con_scritture_fallite() {
    let mut f = sequenze(20261117, 1000, 50, 30);
    f.sort_by_key(|s| s.lines().count());
    assert!(f.is_empty(), "{} fallimenti su 1000; il più corto:\n{}", f.len(), f[0]);
}

// ---- Regressioni (sequenze minime ridotte a mano) ----

fn firefox() -> State {
    State::App { app: "firefox".into(), title: String::new() }
}

/// B-01: un salvataggio fallito (il risultato di `flush` non arriva su disco) non deve far
/// perdere gli intervalli: il salvataggio successivo li deve riproporre.
#[test]
fn b01_salvataggio_fallito_stesso_giorno() {
    let t = D13 + 3600;
    let mut rec = Recorder::new(tz());
    rec.set(Some(firefox()), t);
    rec.set(Some(app(3)), t + 4);
    let _persi = rec.flush(t + 4); // scrittura fallita
    rec.set(None, t + 4); // uscita
    let out = rec.flush(t + 4);
    let day = out.iter().find(|(d, _)| *d == date_of(t)).map(|(_, s)| s.clone()).unwrap_or_default();
    assert!(day.iter().any(|s| s.state == firefox() && s.s == t && s.e == t + 4), "firefox perso: {out:?}");
}

#[test]
fn b01_salvataggio_fallito_a_mezzanotte() {
    let mut rec = Recorder::new(tz());
    rec.set(Some(firefox()), D13 - 100);
    let _persi = rec.flush(D13 + 30); // scrittura fallita subito dopo mezzanotte
    let out = rec.flush(D13 + 90);
    let ieri = date_of(D13 - 1);
    assert!(out.iter().any(|(d, s)| *d == ieri && s.iter().any(|x| x.s == D13 - 100 && x.e == D13)), "coda di ieri persa: {out:?}");
}

// ---- Fase 4, scenario S2 (B-03): sospensione con callback prima del giro che rileva il buco ----
// Dopo il fix i test usano `Core`, come `main.rs::run`: `tick` = un giro del ciclo,
// `awake` + ingressi + `apply` = un callback (KWin o Wayland).

fn core(t: i64) -> crate::Core {
    crate::Core { inputs: crate::recorder::Inputs::default(), rec: Recorder::new(chrono::Local), last_tick: t }
}

fn secs_of(out: &[(NaiveDate, Vec<Span>)], st: &State) -> i64 {
    out.iter().flat_map(|(_, s)| s).filter(|s| &s.state == st).map(|s| s.e - s.s).sum()
}

/// Il PC dorme 2 ore con firefox in primo piano; al risveglio il callback di KWin (nuova finestra)
/// arriva prima del giro del ciclo. Il buco deve restare (I-33).
#[test]
fn s2_sospensione_con_callback_prima_del_giro() {
    let t = D13 + 10 * 3600;
    let mut c = core(t);
    c.inputs.window = Some(("firefox".into(), String::new()));
    c.tick(t, false);
    c.tick(t + 5, false); // ultimo giro prima della sospensione
    let wake = t + 2 * 3600;
    c.awake(wake); // callback KWin al risveglio
    c.inputs.window = Some(("code".into(), String::new()));
    c.apply(wake);
    c.tick(wake + 1, false); // il giro arriva dopo
    let out = c.rec.flush(wake + 10);
    let ff = secs_of(&out, &firefox());
    assert!(ff <= 5, "la sospensione è diventata {ff} s di firefox");
    assert_eq!(secs_of(&out, &app(3)), 10, "code dal risveglio");
}

/// Stesso scenario da inattivo: lo schermo si riaccende (o arriva Resumed) prima del giro.
#[test]
fn s2_sospensione_da_inattivo() {
    let t = D13 + 10 * 3600;
    let mut c = core(t);
    c.inputs.window = Some(("firefox".into(), String::new()));
    c.inputs.idle_since = Some(t - 180);
    c.tick(t, false);
    c.tick(t + 5, false);
    let wake = t + 2 * 3600;
    c.awake(wake); // Resumed
    c.inputs.idle_since = None;
    c.apply(wake);
    c.tick(wake + 1, false);
    let out = c.rec.flush(wake + 10);
    let idle = secs_of(&out, &State::Idle);
    assert!(idle <= 5, "la sospensione è diventata {idle} s di inattività");
}

/// Senza sospensione i callback e i giri non creano buchi (nessun falso allarme).
#[test]
fn s2_nessun_buco_senza_sospensione() {
    let t = D13 + 10 * 3600;
    let mut c = core(t);
    c.inputs.window = Some(("firefox".into(), String::new()));
    for k in 0..100 {
        let now = t + k * 5;
        c.tick(now, false);
        // Callback con un orario letto un attimo prima del giro (thread diverso).
        c.awake(now - 1);
        c.apply(now - 1);
    }
    let out = c.rec.flush(t + 500);
    assert_eq!(secs_of(&out, &firefox()), 500, "{out:?}");
}

/// Altri seed (fase 6): 3 × 1000 sequenze, con e senza scritture fallite.
#[test]
fn sequenze_altri_seed() {
    for seed in [1u64, 777, 424_242] {
        for fail in [0, 30] {
            let f = sequenze(seed * 10_000, 1000, 50, fail);
            assert!(f.is_empty(), "seed {seed}, {fail}% fallite: {} fallimenti; primo:\n{}", f.len(), f[0]);
        }
    }
}

/// Giri extra del bug hunt: 5 seed nuovi, sequenze fino a 100 azioni, con e senza scritture fallite.
#[test]
fn sequenze_giro_extra() {
    for seed in [31_337u64, 2_718_281, 1_414_213, 161_803, 9_999_991, 4_242, 1_729, 65_537, 271_828, 577_215, 8_675_309, 1_123_581, 3_141_592] {
        for fail in [0, 30] {
            let f = sequenze(seed * 1000, 1000, 100, fail);
            assert!(f.is_empty(), "seed {seed}, {fail}%: {} fallimenti; primo:\n{}", f.len(), f[0]);
        }
    }
}

// ---- Giro extra 5: H-21, `glance-tracker report` con un file illeggibile ----

/// Un file del giorno ancora in sincronizzazione (o alterato) non deve impedire il riepilogo degli altri.
#[test]
fn h21_report_con_un_file_illeggibile() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("share");
    std::fs::create_dir_all(&root).unwrap();
    let v = glance_core::Vault::new(&root);
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 64;
    kdf.t = 1;
    kdf.p = 1;
    let pk = v.create_with("password", kdf).unwrap();
    let day = |run: &str| glance_core::Vault::rel_path("pc-a", "pc-activity", &format!("2026-11-13_{run}")).unwrap();
    let doc = r#"{"format":1,"source":"pc-activity","device":"pc-a","run":"r1","date":"2026-11-13","utc_offset_min":60,"idle_seconds":180,"spans":[{"s":1794560400,"e":1794564000,"k":"app","app":"anki"}]}"#;
    v.write_sealed(&pk, &day("r1"), doc.as_bytes()).unwrap();
    std::fs::write(root.join(day("r2")), b"GLC1 a meta").unwrap();
    let cfg = d.path().join("cfg");
    // SAFETY: solo questo test usa queste variabili d'ambiente.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        std::env::set_var("GLANCE_PASSWORD", "password");
    }
    std::fs::create_dir_all(cfg.join("glance")).unwrap();
    std::fs::write(cfg.join("glance/tracker.toml"), format!("root = {:?}\ndevice = 'pc-a'\npublic_key = '{}'\n", root, pk.to_hex())).unwrap();
    let r = crate::report(Some(&"2026-11-13".to_string()), true);
    assert!(r.is_ok(), "report fallito per un solo file illeggibile: {r:?}");
}
