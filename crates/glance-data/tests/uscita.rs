//! Non-regressione dell'output del nucleo (programma perf): `load_all` su una cartella sintetica
//! deterministica (PC, personali, eventi, MacroFalco, Anki, Gadgetbridge) deve dare sempre lo stesso
//! JSON (senza i tempi). Un'ottimizzazione che cambia l'output è un bug.
//!
//! Il riferimento è tests/data/uscita.json: se manca, il test lo crea (e va committato).
//! I giorni di Gadgetbridge dipendono dal fuso: il riferimento è fatto con Europe/Rome
//! (`TZ=Europe/Rome cargo test -p glance-data --test uscita` se il PC è in un altro fuso).

use chrono::{Days, NaiveDate};
use glance_core::Vault;
use std::path::Path;

fn today() -> NaiveDate {
    "2026-11-17".parse().unwrap()
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// Cartella condivisa sintetica: ~120 giorni di ogni sorgente, valori pseudo-casuali con seed fisso.
fn build(base: &Path) -> glance_core::SecretKey {
    let mut r = Lcg(20261117);
    let root = base.join("glance");
    std::fs::create_dir_all(&root).unwrap();
    let v = Vault::new(&root);
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 64;
    kdf.t = 1;
    kdf.p = 1;
    let pk = v.create_with("pw", kdf).unwrap();
    let sk = v.unlock("pw").unwrap();
    let apps = ["firefox", "anki", "code", "steam", ""];
    let titles = ["Video - YouTube — Original profile — Mozilla Firefox", "r/rust | Reddit — Original profile — Mozilla Firefox", "Lezione - Coursera — Original profile — Mozilla Firefox"];
    for k in 0..120u64 {
        let date = today() - Days::new(k);
        let midnight = date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() - 3600;
        let mut t = midnight + 8 * 3600 + r.next(3600) as i64;
        let mut spans = Vec::new();
        for _ in 0..40 {
            let d = 30 + r.next(900) as i64;
            let app = apps[r.next(apps.len() as u64) as usize];
            let title = if app == "firefox" { titles[r.next(3) as usize] } else { "" };
            let kind = ["app", "app", "app", "idle", "locked"][r.next(5) as usize];
            spans.push(serde_json::json!({"s": t, "e": t + d, "k": kind, "app": app, "title": title}));
            t += d;
        }
        let doc = serde_json::json!({"format":1,"source":"pc-activity","device":"pc-a","run":"r1","date":date,"utc_offset_min":60,"idle_seconds":180,"spans":spans});
        let rel = Vault::rel_path("pc-a", "pc-activity", &format!("{date}_r1")).unwrap();
        v.write_sealed(&pk, &rel, &serde_json::to_vec(&doc).unwrap()).unwrap();
    }
    glance_data::pc::set_category(&v, &sk, &pk, "tel-a", "anki", "good", 1).unwrap();
    glance_data::pc::set_category(&v, &sk, &pk, "tel-a", "web:YouTube", "bad", 2).unwrap();
    for (m, kind) in ["scale", "yesno", "number"].iter().enumerate() {
        let def = glance_data::custom::Def {
            id: format!("c{m}"), name: format!("Metrica {m}"), kind: kind.to_string(), unit: "min".into(), decimals: 0,
            better: ["higher", "lower", "none"][m].into(), lag: (m % 2) as u8, hint: String::new(), group: String::new(), levels: vec![], description: String::new(), name_en: String::new(), hint_en: String::new(), description_en: String::new(), levels_en: vec![], created: m as i64,
        };
        glance_data::custom::save_def(&v, &pk, "tel-a", &def).unwrap();
        for k in 0..120u64 {
            let value = match *kind {
                "scale" => 1.0 + r.next(10) as f64,
                "yesno" => r.next(2) as f64,
                _ => r.next(300) as f64,
            };
            let val = glance_data::custom::Value { metric: def.id.clone(), date: today() - Days::new(k), value, updated: 1 };
            glance_data::custom::save_value(&v, &pk, "tel-a", &def, &val).unwrap();
        }
    }
    for e in 0..40u64 {
        let ev = glance_data::events::Event {
            id: format!("e{e}"), date: today() - Days::new(r.next(120)), time: Some("12:00".into()), text: "evento".into(), note: String::new(),
            emotions: vec![glance_data::events::EmotionEntry { path: ["happy", "sad/despair", "angry"][r.next(3) as usize].into(), intensity: Some(1 + r.next(10) as u8) }],
            emotion: None, intensity: None, created: e as i64,
        };
        glance_data::events::save(&v, &pk, "tel-a", &ev).unwrap();
    }
    // MacroFalco: pasti, pesate, palestra, una cancellazione e una versione più nuova.
    let mf = base.join("macrofalco");
    std::fs::create_dir_all(&mf).unwrap();
    let mut log = String::new();
    for k in 0..120u64 {
        let date = today() - Days::new(k);
        for meal in 0..3 {
            log += &format!(
                "{{\"t\":\"food_entry\",\"id\":\"f{k}_{meal}\",\"ts\":{},\"d\":{{\"date\":\"{date}\",\"nutrients\":{{\"kcal\":{},\"protein\":{},\"carbs\":{},\"fat\":{}}}}}}}\n",
                k * 10 + meal, 300 + r.next(500), 10 + r.next(40), 20 + r.next(80), 5 + r.next(30)
            );
        }
        log += &format!("{{\"t\":\"weight\",\"id\":\"w{k}\",\"ts\":1,\"d\":{{\"date\":\"{date}\",\"kg\":{}}}}}\n", 90.0 + r.next(50) as f64 / 10.0);
        if r.next(3) == 0 {
            log += &format!("{{\"t\":\"gym_cell\",\"id\":\"g{k}\",\"ts\":1,\"d\":{{\"date\":\"{date}\",\"text\":\"60 - (100)\"}}}}\n");
        }
    }
    log += "{\"t\":\"food_entry\",\"id\":\"f0_0\",\"ts\":999999,\"del\":true}\n";
    log += "{\"t\":\"food_entry\",\"id\":\"f1_1\",\"ts\":999999,\"d\":{\"date\":\"2026-11-16\",\"nutrients\":{\"kcal\":1}}}\n";
    std::fs::write(mf.join("log-tel.jsonl"), log).unwrap();
    // Anki.
    let anki = base.join("ankidata");
    std::fs::create_dir_all(&anki).unwrap();
    let mut days: Vec<String> = Vec::new();
    for k in 0..120u64 {
        if r.next(4) != 0 {
            days.push(format!("\"{}\":[{},{},{},1]", today() - Days::new(k), r.next(300), r.next(20), r.next(3_600_000)));
        }
    }
    std::fs::write(anki.join("stats.json"), format!("{{\"version\":2,\"days\":{{{}}}}}", days.join(","))).unwrap();
    // Gadgetbridge: passi, FC a riposo, stress al minuto, una sessione di sonno al giorno con stadi.
    let gb = base.join("gadgetbridge");
    std::fs::create_dir_all(&gb).unwrap();
    let c = rusqlite::Connection::open(gb.join("Gadgetbridge.db")).unwrap();
    c.execute_batch(
        "CREATE TABLE GARMIN_ACTIVITY_SAMPLE (TIMESTAMP INTEGER, STEPS INTEGER);
         CREATE TABLE GARMIN_HEART_RATE_RESTING_SAMPLE (TIMESTAMP INTEGER, HEART_RATE INTEGER);
         CREATE TABLE GARMIN_STRESS_SAMPLE (TIMESTAMP INTEGER, STRESS INTEGER);
         CREATE TABLE GARMIN_EVENT_SAMPLE (TIMESTAMP INTEGER, EVENT INTEGER, EVENT_TYPE INTEGER, DATA INTEGER);
         CREATE TABLE GARMIN_SLEEP_STAGE_SAMPLE (TIMESTAMP INTEGER, STAGE INTEGER);",
    )
    .unwrap();
    for k in 0..120u64 {
        let date = today() - Days::new(k);
        let midnight = date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() - 3600;
        let mut steps = 0;
        for h in 8..22 {
            steps += r.next(1500) as i64;
            c.execute("INSERT INTO GARMIN_ACTIVITY_SAMPLE VALUES (?1, ?2)", (midnight + h * 3600, steps)).unwrap();
        }
        c.execute("INSERT INTO GARMIN_HEART_RATE_RESTING_SAMPLE VALUES (?1, ?2)", ((midnight + 6 * 3600) * 1000, 50 + r.next(15) as i64)).unwrap();
        for m in 0..90 {
            c.execute("INSERT INTO GARMIN_STRESS_SAMPLE VALUES (?1, ?2)", ((midnight + 9 * 3600 + m * 60) * 1000, r.next(100) as i64)).unwrap();
        }
        let s = (midnight - 3600 + r.next(3600) as i64) * 1000;
        let e = s + (6 * 3600 + r.next(7200) as i64) * 1000;
        c.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 0, 0)", (s,)).unwrap();
        c.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 1, 0)", (e,)).unwrap();
        let mut t = s;
        while t < e {
            t = (t + (20 + r.next(60) as i64) * 60_000).min(e);
            c.execute("INSERT INTO GARMIN_SLEEP_STAGE_SAMPLE VALUES (?1, ?2)", (t, 1 + r.next(4) as i64)).unwrap();
        }
    }
    sk
}

#[test]
fn uscita_del_nucleo_invariata() {
    let d = tempfile::tempdir().unwrap();
    let sk = build(d.path());
    let ds = glance_data::load_all(d.path(), Some(&sk), today());
    assert!(ds.errors.is_empty(), "{:?}", ds.errors);
    let mut v = serde_json::to_value(&ds).unwrap();
    v.as_object_mut().unwrap().remove("timings");
    let got = serde_json::to_string_pretty(&v).unwrap();
    // Seconda lettura (dalle cache): stesso risultato.
    let mut v2 = serde_json::to_value(glance_data::load_all(d.path(), Some(&sk), today())).unwrap();
    v2.as_object_mut().unwrap().remove("timings");
    assert_eq!(got, serde_json::to_string_pretty(&v2).unwrap(), "lettura dalle cache diversa dalla prima");
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/uscita.json");
    match std::fs::read_to_string(&file) {
        Ok(want) => assert!(want == got, "output del nucleo cambiato rispetto a tests/data/uscita.json"),
        Err(_) => {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, &got).unwrap();
        }
    }
}
