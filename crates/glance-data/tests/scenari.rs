//! Fase 4 del bug hunt: scenari mirati sul nucleo dati.
//! `cargo test -p glance-data --test scenari`

use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use glance_data::custom::{self, Def};
use glance_data::pc;

fn vault() -> (tempfile::TempDir, Vault, PublicKey, SecretKey) {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("glance")).unwrap();
    let v = Vault::new(d.path().join("glance"));
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 64;
    kdf.t = 1;
    kdf.p = 1;
    let pk = v.create_with("pw", kdf).unwrap();
    let sk = v.unlock("pw").unwrap();
    (d, v, pk, sk)
}

fn def(id: &str, name: &str, created: i64) -> Def {
    Def { id: id.into(), name: name.into(), kind: "scale".into(), unit: String::new(), decimals: 0, better: "higher".into(), lag: 0, hint: String::new(), group: String::new(), levels: vec![], description: String::new(), name_en: String::new(), hint_en: String::new(), description_en: String::new(), levels_en: vec![], created }
}

fn order(v: &Vault, sk: &SecretKey) -> Vec<String> {
    custom::load(v, sk).unwrap().0.into_iter().map(|d| d.id).collect()
}

// ---- S1: modifica di una metrica (created = versione e ordine) ----

/// Base: l'app salva la modifica con `created = adesso` (ui/Custom.kt:244). L'ordine delle
/// metriche (scheda Valori, domande del widget) deve restare quello di creazione (I-15).
#[test]
#[ignore = "B-02 da confermare"]
fn s1_modifica_non_cambia_ordine() {
    let (_d, v, pk, sk) = vault();
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Fisico", 100)).unwrap();
    custom::save_def(&v, &pk, "tel-a", &def("c2", "Mente", 200)).unwrap();
    custom::save_def(&v, &pk, "tel-a", &def("c3", "Sonno", 300)).unwrap();
    assert_eq!(order(&v, &sk), ["c1", "c2", "c3"]);
    // Rinomina di "Fisico" come fa l'app.
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Fisico (corpo)", 400)).unwrap();
    assert_eq!(order(&v, &sk), ["c1", "c2", "c3"], "I-15: la metrica modificata è saltata in fondo");
}

/// Ripetizione: modificare due volte = una volta (stesso stato).
#[test]
fn s1_modifica_ripetuta_idempotente() {
    let (_d, v, pk, sk) = vault();
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Fisico", 100)).unwrap();
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Corpo", 400)).unwrap();
    let a = custom::load(&v, &sk).unwrap().0;
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Corpo", 400)).unwrap();
    assert_eq!(custom::load(&v, &sk).unwrap().0, a);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].name, "Corpo");
}

/// Collisione: la stessa metrica modificata su due dispositivi; vince la più recente, e i
/// valori di entrambi i dispositivi restano della stessa metrica.
#[test]
fn s1_modifica_su_due_dispositivi() {
    let (_d, v, pk, sk) = vault();
    let d = def("c1", "Fisico", 100);
    custom::save_def(&v, &pk, "import-aim", &d).unwrap();
    custom::save_def(&v, &pk, "tel-a", &def("c1", "Corpo", 400)).unwrap();
    custom::save_def(&v, &pk, "pc-b", &def("c1", "Vecchio", 300)).unwrap();
    let val = |date: &str, x: f64, u: i64| custom::Value { metric: "c1".into(), date: date.parse().unwrap(), value: x, updated: u };
    custom::save_value(&v, &pk, "import-aim", &d, &val("2026-11-10", 7.0, 1)).unwrap();
    custom::save_value(&v, &pk, "tel-a", &d, &val("2026-11-11", 6.0, 500)).unwrap();
    let (defs, ms) = custom::load(&v, &sk).unwrap();
    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].name, "Corpo");
    assert_eq!(ms[0].days.len(), 2);
    // Eliminare la metrica la toglie da tutti i dispositivi (anche dal file importato).
    custom::delete_def(&v, "c1").unwrap();
    assert!(custom::load(&v, &sk).unwrap().0.is_empty());
}

/// Prefisso: c1 e c10 / c1_ nei nomi dei file: cancellare un giorno di c1 non tocca c10.
#[test]
fn s1_id_prefisso() {
    let (_d, v, pk, sk) = vault();
    let a = def("c1", "A", 1);
    let b = def("c10", "B", 2);
    custom::save_def(&v, &pk, "tel-a", &a).unwrap();
    custom::save_def(&v, &pk, "tel-a", &b).unwrap();
    let date: NaiveDate = "2026-11-10".parse().unwrap();
    custom::save_value(&v, &pk, "tel-a", &a, &custom::Value { metric: "c1".into(), date, value: 5.0, updated: 1 }).unwrap();
    custom::save_value(&v, &pk, "tel-a", &b, &custom::Value { metric: "c10".into(), date, value: 6.0, updated: 1 }).unwrap();
    custom::delete_value(&v, "c1", date).unwrap();
    let (_, ms) = custom::load(&v, &sk).unwrap();
    assert!(ms[0].days.is_empty());
    assert_eq!(ms[1].days[&date], 6.0);
    custom::delete_def(&v, "c1").unwrap();
    assert_eq!(order(&v, &sk), ["c10"]);
}

/// Caratteri speciali nel nome: si salvano e si rileggono identici (il nome non è un percorso).
#[test]
fn s1_nomi_speciali() {
    let (_d, v, pk, sk) = vault();
    for (i, n) in ["Fisico & mente", "Caffè, tè", "L'umore", "Ore: sonno", "a/b\\c", "🙂"].iter().enumerate() {
        custom::save_def(&v, &pk, "tel-a", &def(&format!("c{i}"), n, i as i64)).unwrap();
    }
    let names: Vec<String> = custom::load(&v, &sk).unwrap().0.into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["Fisico & mente", "Caffè, tè", "L'umore", "Ore: sonno", "a/b\\c", "🙂"]);
}

// ---- S3: categorie del PC scelte in rapida successione ----

/// Due tocchi veloci su due app diverse: l'app lancia due coroutine su Dispatchers.IO che
/// fanno read-modify-write dello stesso file `map.glc`. Entrambe le scelte devono restare (I-36).
#[test]
fn s3_categorie_concorrenti_non_si_perdono() {
    let (_d, v, pk, sk) = vault();
    let v = std::sync::Arc::new(v);
    let mut lost = 0;
    for round in 0..40 {
        let apps = [format!("a{round}"), format!("b{round}")];
        let hs: Vec<_> = apps
            .iter()
            .map(|app| {
                let (v, sk, app) = (v.clone(), sk.clone(), app.clone());
                std::thread::spawn(move || pc::set_category(&v, &sk, &pk, "tel-a", &app, "good", round).unwrap())
            })
            .collect();
        hs.into_iter().for_each(|h| h.join().unwrap());
        let rel = Vault::rel_path("tel-a", pc::CATEGORIES, "map").unwrap();
        let f: serde_json::Value = serde_json::from_slice(&v.read_sealed(&sk, &rel).unwrap()).unwrap();
        lost += apps.iter().filter(|a| f["apps"].get(a.as_str()).is_none()).count();
    }
    assert_eq!(lost, 0, "scelte perse su 80");
}

/// B-11: il file della mappa delle categorie esiste ma non si decifra (copia parziale di
/// Syncthing, formato più nuovo). Scegliere un'altra categoria non deve sostituirlo in silenzio
/// con una mappa che contiene solo la scelta nuova: le scelte di prima andrebbero perse.
#[test]
fn b11_mappa_illeggibile_non_si_azzera() {
    let (d, v, pk, sk) = vault();
    pc::set_category(&v, &sk, &pk, "tel-a", "firefox", "good", 1).unwrap();
    let rel = Vault::rel_path("tel-a", pc::CATEGORIES, "map").unwrap();
    let path = d.path().join("glance").join(&rel);
    let full = std::fs::read(&path).unwrap();
    // File troncato a metà, come una copia di Syncthing non finita.
    std::fs::write(&path, &full[..full.len() / 2]).unwrap();
    let r = pc::set_category(&v, &sk, &pk, "tel-a", "code", "bad", 2);
    assert!(r.is_err(), "la scelta nuova non deve sovrascrivere una mappa illeggibile");
    assert_eq!(std::fs::read(&path).unwrap(), full[..full.len() / 2], "il file illeggibile resta com'è");
}

// ---- Cambio d'ora (H-10) ----

/// 2026-03-29: in Italia alle 02:00 si passa da UTC+1 a UTC+2. Il tracker scrive nel file
/// l'offset delle 12:00 (+120) e, dal fix di B-05, l'offset proprio `o` degli intervalli che ne hanno
/// un altro; un'attività alle 01:30 (ancora UTC+1) deve risultare alle 1,5.
#[test]
fn cambio_ora_prima_attivita() {
    let (d, v, pk, sk) = vault();
    let date: NaiveDate = "2026-03-29".parse().unwrap();
    // 01:30 CET = 00:30 UTC.
    let s = date.and_hms_opt(0, 30, 0).unwrap().and_utc().timestamp();
    let doc = serde_json::json!({"format":1,"source":"pc-activity","device":"pc-a","run":"r","date":date,"utc_offset_min":120,"idle_seconds":180,
        "spans":[{"s":s,"e":s+1800,"k":"app","app":"anki","o":60}]});
    let rel = Vault::rel_path("pc-a", "pc-activity", "2026-03-29_r").unwrap();
    v.write_sealed(&pk, &rel, &serde_json::to_vec(&doc).unwrap()).unwrap();
    let ds = glance_data::load_all(d.path(), Some(&sk), "2026-03-30".parse().unwrap());
    let first = ds.metrics.iter().find(|m| m.id == "pc.first").unwrap().days[&date];
    assert_eq!(first, 1.5, "prima attività alle {first} invece che alle 1,5");
}

// ---- Giro extra 2: H-16, due scritture concorrenti dello stesso file ----

/// Doppio tocco su ✓ di un valore (due coroutine su Dispatchers.IO) o app + widget sullo stesso
/// giorno: due `save_value` dello stesso file in parallelo. Entrambe devono riuscire (nessun
/// errore mostrato) e il file finale deve essere sempre leggibile (I-05).
#[test]
fn h16_scritture_concorrenti_stesso_file() {
    let (_d, v, pk, sk) = vault();
    let v = std::sync::Arc::new(v);
    let d = def("c1", "Fisico", 1);
    custom::save_def(&v, &pk, "tel-a", &d).unwrap();
    let date: NaiveDate = "2026-11-10".parse().unwrap();
    let mut errors = 0;
    for round in 0..200 {
        let hs: Vec<_> = (0..2)
            .map(|k| {
                let (v, d) = (v.clone(), d.clone());
                std::thread::spawn(move || {
                    let val = custom::Value { metric: "c1".into(), date, value: (1 + k) as f64, updated: round };
                    custom::save_value(&v, &pk, "tel-a", &d, &val).is_err()
                })
            })
            .collect();
        errors += hs.into_iter().map(|h| h.join().unwrap() as usize).sum::<usize>();
        let rel = Vault::rel_path("tel-a", custom::VALUES, "c1_2026-11-10").unwrap();
        assert!(v.read_sealed(&sk, &rel).is_ok(), "giro {round}: file illeggibile dopo due scritture");
    }
    assert_eq!(errors, 0, "salvataggi falliti su 400");
}
