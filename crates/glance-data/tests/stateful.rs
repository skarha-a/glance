//! Fase 3 del bug hunt: sequenze casuali di azioni sul vault (metriche personali, valori,
//! eventi, categorie del PC, giorni del tracker) confrontate con un modello in memoria.
//! Generatore SplitMix64 con seed fisso (nessuna libreria property-based disponibile offline).
//!
//! `cargo test -p glance-data --test stateful -- --nocapture` (breve) o `-- --ignored` (1000 sequenze).
//! Seed, numero di sequenze e lunghezza sono costanti in `sequenze_casuali_vault`.

use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use glance_data::custom::{self, Def, Value};
use glance_data::{events, pc};
use std::collections::{BTreeMap, HashMap};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.next() % 100 < pct
    }
}

const DEVICES: [&str; 3] = ["tel-a", "tel-b", "pc-c"];
const KINDS: [&str; 5] = ["number", "percent", "yesno", "scale", "boh"];
const BETTER: [&str; 4] = ["higher", "lower", "none", "x"];
const APPS: [&str; 6] = ["anki", "firefox", "", "Ünïcødé app", "a/b", "  spazi  "];
const CATS: [&str; 4] = ["good", "neutral", "bad", "pessima"];
const EMOS: [&str; 7] = ["happy", "sad/despair", "angry/let_down/betrayed", "../x", "a/b/c/d", "", "fearful"];

fn names() -> Vec<String> {
    vec![
        "".into(), " ".into(), "a".into(), "x".repeat(10_000), "🙂 umore".into(), "Città è più".into(),
        "/".into(), "\\".into(), "  fisico  ".into(), "1,5".into(),
    ]
}

fn today() -> NaiveDate {
    "2026-11-17".parse().unwrap()
}

fn day(r: &mut Rng) -> NaiveDate {
    today() - chrono::Days::new(r.below(5) as u64)
}

#[derive(Clone, Debug)]
enum Act {
    SaveDef { dev: usize, id: Option<usize>, name: usize, kind: usize, better: usize, lag: u8 },
    SaveValue { dev: usize, def: usize, date: NaiveDate, value: f64 },
    DeleteValue { def: usize, date: NaiveDate },
    DeleteDef { def: usize },
    SaveEvent { dev: usize, id: Option<usize>, text: usize, emos: Vec<(usize, u8)>, date: NaiveDate },
    DeleteEvent { which: usize },
    SetCategory { dev: usize, app: usize, cat: usize },
    Activity { dev: usize, date: NaiveDate, spans: Vec<(usize, i64)> },
    Repeat,
}

#[derive(Default, Clone)]
struct Model {
    /// (dispositivo, id) → definizione salvata in quel file.
    defs: BTreeMap<(String, String), Def>,
    /// (dispositivo, id, giorno) → valore.
    values: BTreeMap<(String, String, NaiveDate), Value>,
    /// rel → evento.
    events: BTreeMap<String, events::Event>,
    /// dispositivo → app → (categoria, t).
    cats: BTreeMap<String, BTreeMap<String, (String, i64)>>,
    /// (dispositivo, giorno) → secondi per app.
    activity: BTreeMap<(String, NaiveDate), Vec<(String, i64)>>,
    /// id delle metriche create (anche cancellate), per sceglierle.
    ids: Vec<String>,
    event_ids: Vec<String>,
}

struct World {
    _dir: tempfile::TempDir,
    base: std::path::PathBuf,
    v: Vault,
    pk: PublicKey,
    sk: SecretKey,
    clock: i64,
    m: Model,
    last: Option<Act>,
}

fn new_world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().to_path_buf();
    let v = Vault::new(base.join("glance"));
    std::fs::create_dir_all(base.join("glance")).unwrap();
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 64;
    kdf.t = 1;
    kdf.p = 1;
    let pk = v.create_with("pw", kdf).unwrap();
    let sk = v.unlock("pw").unwrap();
    World { _dir: dir, base, v, pk, sk, clock: 1_000, m: Model::default(), last: None }
}

fn genera(r: &mut Rng, m: &Model) -> Act {
    let dev = r.below(DEVICES.len());
    match r.below(100) {
        0..=14 => Act::SaveDef {
            dev,
            id: if !m.ids.is_empty() && r.chance(50) { Some(r.below(m.ids.len())) } else { None },
            name: r.below(names().len()),
            kind: r.below(KINDS.len()),
            better: r.below(BETTER.len()),
            lag: *r.pick(&[0u8, 1, 8]),
        },
        15..=39 if !m.ids.is_empty() => {
            let value = *r.pick(&[0.0, 1.0, 5.0, 10.0, 100.0, 101.0, -3.0, 0.5, 1e300, f64::NAN, f64::INFINITY]);
            Act::SaveValue { dev, def: r.below(m.ids.len()), date: day(r), value }
        }
        40..=47 if !m.ids.is_empty() => Act::DeleteValue { def: r.below(m.ids.len()), date: day(r) },
        48..=50 if !m.ids.is_empty() => Act::DeleteDef { def: r.below(m.ids.len()) },
        51..=65 => {
            let n = r.below(3);
            let emos = (0..n).map(|_| (r.below(EMOS.len()), r.below(12) as u8)).collect();
            Act::SaveEvent {
                dev,
                id: if !m.event_ids.is_empty() && r.chance(30) { Some(r.below(m.event_ids.len())) } else { None },
                text: r.below(names().len()),
                emos,
                date: day(r),
            }
        }
        66..=72 => Act::DeleteEvent { which: r.below(m.events.len() + 1) },
        73..=85 => Act::SetCategory { dev, app: r.below(APPS.len()), cat: r.below(CATS.len()) },
        86..=93 => {
            let n = 1 + r.below(4);
            Act::Activity { dev, date: day(r), spans: (0..n).map(|_| (r.below(APPS.len()), 1 + r.below(7200) as i64)).collect() }
        }
        _ => Act::Repeat,
    }
}

fn valid_name(s: &str) -> bool {
    glance_core::vault::valid_name(s)
}

fn emo_valid(path: &str, i: u8) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    !path.is_empty() && parts.len() <= 3 && parts.iter().all(|p| valid_name(p)) && (1..=10).contains(&i)
}

/// Esegue sul vault vero e sul modello. Restituisce il commento per il registro.
fn apply(w: &mut World, act: &Act) -> String {
    w.clock += 1;
    let now = w.clock;
    let names = names();
    match act {
        Act::Repeat => match w.last.clone() {
            Some(a) => {
                let s = apply(w, &a);
                format!("ripeti: {s}")
            }
            None => "ripeti: niente".into(),
        },
        Act::SaveDef { dev, id, name, kind, better, lag } => {
            let id = match id {
                Some(i) => w.m.ids[*i].clone(),
                None => format!("c{:04x}", w.m.ids.len()),
            };
            let def = Def {
                id: id.clone(),
                name: names[*name].clone(),
                kind: KINDS[*kind].into(),
                unit: String::new(),
                decimals: 0,
                better: BETTER[*better].into(),
                lag: *lag,
                hint: String::new(),
                group: String::new(),
                levels: vec![],
                description: String::new(),
                name_en: String::new(),
                hint_en: String::new(),
                description_en: String::new(),
                levels_en: vec![],
                created: now,
            };
            let r = custom::save_def(&w.v, &w.pk, DEVICES[*dev], &def);
            let ok = !def.name.trim().is_empty() && KINDS[..4].contains(&def.kind.as_str()) && BETTER[..3].contains(&def.better.as_str()) && def.lag <= 7;
            assert_eq!(r.is_ok(), ok, "save_def {def:?}: {r:?}");
            if ok {
                if !w.m.ids.contains(&id) {
                    w.m.ids.push(id.clone());
                }
                w.m.defs.insert((DEVICES[*dev].into(), id.clone()), def);
            }
            format!("save_def {} {id} ok={ok}", DEVICES[*dev])
        }
        Act::SaveValue { dev, def, date, value } => {
            let id = w.m.ids[*def].clone();
            // Definizione corrente (come la passa l'app): la più recente, se esiste.
            let Some(d) = current_def(&w.m, &id) else { return format!("save_value {id}: definizione cancellata") };
            let v = Value { metric: id.clone(), date: *date, value: *value, updated: now };
            let r = custom::save_value(&w.v, &w.pk, DEVICES[*dev], &d, &v);
            let ok = value.is_finite()
                && match d.kind.as_str() {
                    "percent" => (0.0..=100.0).contains(value),
                    "yesno" => *value == 0.0 || *value == 1.0,
                    "scale" => (1.0..=10.0).contains(value),
                    _ => true,
                };
            assert_eq!(r.is_ok(), ok, "I-14 save_value {v:?} kind {}: {r:?}", d.kind);
            if ok {
                w.m.values.insert((DEVICES[*dev].into(), id.clone(), *date), v);
            }
            format!("save_value {} {id} {date} {value} ok={ok}", DEVICES[*dev])
        }
        Act::DeleteValue { def, date } => {
            let id = w.m.ids[*def].clone();
            custom::delete_value(&w.v, &id, *date).unwrap();
            w.m.values.retain(|(_, i, d), _| !(i == &id && d == date));
            format!("delete_value {id} {date}")
        }
        Act::DeleteDef { def } => {
            let id = w.m.ids[*def].clone();
            custom::delete_def(&w.v, &id).unwrap();
            w.m.defs.retain(|(_, i), _| i != &id);
            format!("delete_def {id}")
        }
        Act::SaveEvent { dev, id, text, emos, date } => {
            let id = match id {
                Some(i) => w.m.event_ids[*i].clone(),
                None => format!("e{:04x}", w.m.event_ids.len()),
            };
            let ev = events::Event {
                id: id.clone(),
                date: *date,
                time: None,
                text: names[*text].clone(),
                note: "nota 🙂".into(),
                emotions: emos.iter().map(|(e, i)| events::EmotionEntry { path: EMOS[*e].into(), intensity: Some(*i) }).collect(),
                emotion: None,
                intensity: None,
                created: now,
            };
            let r = events::save(&w.v, &w.pk, DEVICES[*dev], &ev);
            let ok = !ev.text.trim().is_empty() && emos.iter().all(|(e, i)| emo_valid(EMOS[*e], *i));
            assert_eq!(r.is_ok(), ok, "save evento {ev:?}: {r:?}");
            if ok {
                if !w.m.event_ids.contains(&id) {
                    w.m.event_ids.push(id.clone());
                }
                w.m.events.insert(r.unwrap(), ev);
            }
            format!("save_event {} {id} ok={ok}", DEVICES[*dev])
        }
        Act::DeleteEvent { which } => {
            let rels: Vec<String> = w.m.events.keys().cloned().collect();
            match rels.get(*which) {
                Some(rel) => {
                    events::delete(&w.v, rel).unwrap();
                    w.m.events.remove(rel);
                    format!("delete_event {rel}")
                }
                None => {
                    assert!(events::delete(&w.v, "glance-vault.json").is_err());
                    "delete_event non valido".into()
                }
            }
        }
        Act::SetCategory { dev, app, cat } => {
            let r = pc::set_category(&w.v, &w.sk, &w.pk, DEVICES[*dev], APPS[*app], CATS[*cat], now);
            let ok = !APPS[*app].is_empty() && CATS[..3].contains(&CATS[*cat]);
            assert_eq!(r.is_ok(), ok, "set_category {:?} {:?}: {r:?}", APPS[*app], CATS[*cat]);
            if ok {
                w.m.cats.entry(DEVICES[*dev].into()).or_default().insert(APPS[*app].into(), (CATS[*cat].into(), now));
            }
            format!("set_category {} {:?} {} ok={ok}", DEVICES[*dev], APPS[*app], CATS[*cat])
        }
        Act::Activity { dev, date, spans } => {
            // Un file del tracker per (dispositivo, giorno): intervalli consecutivi dalle 9:00 locali (UTC+1).
            let midnight = date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() - 3600;
            let mut t = midnight + 9 * 3600;
            let mut js = Vec::new();
            let mut model = Vec::new();
            for (a, d) in spans {
                let d = (*d).min(midnight + 86_400 - t - 1).max(1);
                js.push(serde_json::json!({"s": t, "e": t + d, "k": "app", "app": APPS[*a], "title": ""}));
                model.push((APPS[*a].to_string(), d));
                t += d;
                if t >= midnight + 86_399 {
                    break;
                }
            }
            let doc = serde_json::json!({"format":1,"source":"pc-activity","device":DEVICES[*dev],"run":"r1","date":date,"utc_offset_min":60,"idle_seconds":180,"spans":js});
            let rel = Vault::rel_path(DEVICES[*dev], "pc-activity", &format!("{date}_r1")).unwrap();
            w.v.write_sealed(&w.pk, &rel, &serde_json::to_vec(&doc).unwrap()).unwrap();
            w.m.activity.insert((DEVICES[*dev].into(), *date), model);
            format!("activity {} {date} {} intervalli", DEVICES[*dev], spans.len())
        }
    }
}

fn current_def(m: &Model, id: &str) -> Option<Def> {
    m.defs.iter().filter(|((_, i), _)| i == id).map(|(_, d)| d.clone()).max_by_key(|d| d.created)
}

/// Confronta il vault con il modello e controlla le invarianti.
fn check(w: &World, ctx: &str) {
    // I-10, I-12, I-16: personali.
    let (defs, metrics) = custom::load(&w.v, &w.sk).unwrap();
    let mut ids: Vec<String> = w.m.defs.keys().map(|(_, i)| i.clone()).collect();
    ids.sort();
    ids.dedup();
    let mut expected: Vec<Def> = ids.iter().filter_map(|i| current_def(&w.m, i)).collect();
    expected.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
    assert_eq!(defs, expected, "I-12 definizioni ({ctx})");
    let mut seen = std::collections::HashSet::new();
    assert!(defs.iter().all(|d| seen.insert(d.id.clone())), "I-16 id duplicati ({ctx})");
    assert_eq!(metrics.len(), defs.len(), "I-16 ({ctx})");
    for (d, m) in defs.iter().zip(&metrics) {
        assert_eq!(m.id, format!("custom.{}", d.id), "I-16 ({ctx})");
        let mut want: BTreeMap<NaiveDate, (i64, f64)> = BTreeMap::new();
        for ((_, i, date), v) in &w.m.values {
            if i == &d.id && want.get(date).is_none_or(|(u, _)| *u < v.updated) {
                want.insert(*date, (v.updated, v.value));
            }
        }
        let want: BTreeMap<NaiveDate, f64> = want.into_iter().map(|(d, (_, v))| (d, v)).collect();
        assert_eq!(m.days, want, "I-10/I-12 valori di {} ({ctx})", d.id);
    }
    // I-20, I-22: eventi.
    let evs = events::load(&w.v, &w.sk).unwrap();
    assert_eq!(evs.len(), w.m.events.len(), "I-20 numero di eventi ({ctx})");
    for e in &evs {
        let m = w.m.events.get(&e.rel).unwrap_or_else(|| panic!("I-20 evento in più {} ({ctx})", e.rel));
        assert_eq!(&e.event, &m.clone().normalized(), "I-20 ({ctx})");
    }
    for p in evs.windows(2) {
        let k = |s: &events::Stored| (s.event.date, s.event.time.clone(), s.event.created);
        assert!(k(&p[0]) >= k(&p[1]), "I-22 ordine ({ctx})");
    }
    // I-34, I-35, I-40, I-41: dataset completo.
    let ds = glance_data::load_all(&w.base, Some(&w.sk), today());
    let ds2 = glance_data::load_all(&w.base, Some(&w.sk), today());
    let j = |d: &glance_data::Dataset| {
        let mut v = serde_json::to_value(d).unwrap();
        v.as_object_mut().unwrap().remove("timings");
        v.to_string()
    };
    assert_eq!(j(&ds), j(&ds2), "I-40 non deterministico ({ctx})");
    assert!(ds.errors.is_empty(), "errori {:?} ({ctx})", ds.errors);
    for m in &ds.metrics {
        assert!(m.days.keys().all(|d| *d <= today()), "I-41 {} ({ctx})", m.id);
    }
    let get = |id: &str| ds.metrics.iter().find(|m| m.id == id);
    if let Some(a) = get("pc.active") {
        let (g, b, n) = (get("pc.good").unwrap(), get("pc.bad").unwrap(), get("pc.neutral").unwrap());
        for (d, v) in &a.days {
            let s = g.days[d] + b.days[d] + n.days[d];
            assert!((v - s).abs() < 1e-9, "I-34 {d}: {v} != {s} ({ctx})");
        }
    }
    // Categorie: per app vince il `t` più recente fra i dispositivi.
    let mut merged: HashMap<String, (String, i64)> = HashMap::new();
    for m in w.m.cats.values() {
        for (app, (c, t)) in m {
            if merged.get(app).is_none_or(|(_, ot)| ot < t) {
                merged.insert(app.clone(), (c.clone(), *t));
            }
        }
    }
    let mut hours: HashMap<String, i64> = HashMap::new();
    for spans in w.m.activity.values() {
        for (a, d) in spans {
            let key = if a.is_empty() { "(nessuna finestra)".to_string() } else { a.clone() };
            *hours.entry(key).or_default() += d;
        }
    }
    let apps: Vec<&pc::PcApp> = ds.pc_apps.iter().filter(|a| !a.app.starts_with("web:")).collect();
    assert_eq!(apps.len(), hours.len(), "app del PC ({ctx}): {apps:?}");
    for a in apps {
        let want_c = merged.get(&a.app).map_or("neutral".to_string(), |(c, _)| c.clone());
        assert_eq!(a.category, want_c, "I-35 categoria di {:?} ({ctx})", a.app);
        assert!((a.hours - hours[&a.app] as f64 / 3600.0).abs() < 1e-9, "ore di {:?} ({ctx})", a.app);
    }
}

fn run_seq(seed: u64, len: usize) -> Result<(), String> {
    let mut r = Rng(seed);
    let mut w = new_world();
    let mut log = Vec::new();
    let n = 1 + r.below(len);
    for i in 0..n {
        let act = genera(&mut r, &w.m);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let s = apply(&mut w, &act);
            check(&w, &format!("passo {i}"));
            s
        }));
        match res {
            Ok(s) => log.push(s),
            Err(e) => {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                log.push(format!("{act:?}"));
                return Err(format!("seed {seed}: {msg}\nsequenza:\n  {}", log.join("\n  ")));
            }
        }
        if !matches!(act, Act::Repeat) {
            w.last = Some(act);
        }
    }
    Ok(())
}

fn sequenze(seed0: u64, seqs: u64, len: usize) {
    println!("seed iniziale {seed0}, {seqs} sequenze, fino a {len} azioni");
    std::panic::set_hook(Box::new(|_| {}));
    let mut fails = Vec::new();
    for k in 0..seqs {
        if let Err(e) = run_seq(seed0 + k, len) {
            fails.push(e);
            if fails.len() >= 5 {
                break;
            }
        }
    }
    let _ = std::panic::take_hook();
    assert!(fails.is_empty(), "{} fallimenti:\n{}", fails.len(), fails.join("\n\n"));
}

/// Versione breve per la suite normale.
#[test]
fn sequenze_casuali_vault() {
    sequenze(20261117, 15, 50);
}

/// Versione completa (circa 7 minuti): `cargo test -p glance-data --test stateful -- --ignored`.
#[test]
#[ignore = "lungo (7 min): si lancia con --ignored"]
fn sequenze_casuali_vault_complete() {
    sequenze(20261117, 1000, 50);
}

/// Giri extra del bug hunt: 5 seed nuovi, sequenze fino a 100 azioni.
#[test]
#[ignore = "lungo: si lancia con --ignored"]
fn sequenze_giro_extra() {
    for seed in [31_337u64, 2_718_281, 1_414_213, 161_803, 9_999_991, 4_242, 1_729, 65_537, 271_828, 577_215, 8_675_309, 1_123_581, 3_141_592] {
        sequenze(seed * 1000, 100, 100);
    }
}
