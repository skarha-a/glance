//! Fills a folder with invented data, to try Glance (or take screenshots) without real data.
//! `cargo run --release -p glance-data --example demo -- FOLDER` (it must not exist yet; password: "demodemo")
//! Then: `cargo run --release -p glance-tui -- FOLDER`.
use anyhow::{Result, ensure};
use chrono::{Days, Local, NaiveDate, TimeZone};
use glance_core::Vault;
use glance_data::{att, calm, charts, custom, events, pc, pvt, quest, unlocks};
use serde_json::json;
use std::path::PathBuf;

const PASSWORD: &str = "demodemo";
const DAYS: u64 = 200;

/// Always the same numbers.
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
    /// Roughly normal, -1.5..1.5.
    fn noise(&mut self) -> f64 {
        self.f() + self.f() + self.f() - 1.5
    }
}

fn at(d: NaiveDate, hours: f64) -> i64 {
    Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).earliest().unwrap().timestamp() + (hours * 3600.0) as i64
}

fn main() -> Result<()> {
    let base = PathBuf::from(std::env::args().nth(1).expect("folder"));
    ensure!(!base.exists(), "{} already exists", base.display());
    for d in ["glance", "ankidata", "macrofalco", "gadgetbridge"] {
        std::fs::create_dir_all(base.join(d))?;
    }
    let vault = Vault::new(base.join("glance"));
    let pk = vault.create(PASSWORD)?;
    let sk = vault.unlock(PASSWORD)?;
    let (phone, desk) = ("phone-demo", "pc-demo");
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let today = Local::now().date_naive();
    let offset = Local::now().offset().local_minus_utc() / 60;

    let def = |id: &str, name: &str, en: &str, kind: &str, better: &str, created| custom::Def {
        id: id.into(), name: name.into(), kind: kind.into(), unit: String::new(), decimals: 0, better: better.into(), lag: 0,
        hint: String::new(), group: String::new(), levels: vec![], description: String::new(), name_en: en.into(), hint_en: String::new(),
        description_en: String::new(), levels_en: vec![], created,
    };
    let clarity = def("clarity", "Chiarezza mentale", "Mental clarity", "scale", "higher", 1);
    let mood = def("mood", "Umore", "Mood", "scale", "higher", 2);
    let walk = def("walk", "Passeggiata", "Walk outside", "yesno", "higher", 3);
    for d in [&clarity, &mood, &walk] {
        custom::save_def(&vault, &pk, phone, d)?;
    }

    let db = rusqlite::Connection::open(base.join("gadgetbridge/Gadgetbridge.db"))?;
    db.execute_batch(
        "CREATE TABLE GARMIN_ACTIVITY_SAMPLE (TIMESTAMP INTEGER, DEVICE_ID INTEGER, STEPS INTEGER);
         CREATE TABLE GARMIN_HEART_RATE_RESTING_SAMPLE (TIMESTAMP INTEGER, HEART_RATE INTEGER);
         CREATE TABLE GARMIN_HRV_SUMMARY_SAMPLE (TIMESTAMP INTEGER, LAST_NIGHT_AVERAGE INTEGER);
         CREATE TABLE GARMIN_EVENT_SAMPLE (TIMESTAMP INTEGER, EVENT INTEGER, EVENT_TYPE INTEGER, DATA INTEGER);
         CREATE TABLE GARMIN_SLEEP_STAGE_SAMPLE (TIMESTAMP INTEGER, STAGE INTEGER);
         BEGIN;",
    )?;
    let (mut anki, mut food, mut seq) = (serde_json::Map::new(), String::new(), 0i64);
    let mut form: f64 = 0.0;
    for k in (0..DAYS).rev() {
        let d = today - Days::new(k);
        let progress = 1.0 - k as f64 / DAYS as f64;
        form = 0.85 * form + 0.35 * r.noise();
        let sleep = (7.3 + 0.5 * form + 0.6 * r.noise()).clamp(5.0, 9.2);

        // Sleep, heart, steps.
        let (s, e) = (at(d, 7.4 + 0.3 * r.noise() - sleep - 0.3), at(d, 7.4));
        db.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 0, 0)", [s * 1000])?;
        db.execute("INSERT INTO GARMIN_EVENT_SAMPLE VALUES (?1, 74, 1, 0)", [e * 1000])?;
        let (mut t, mut stage) = (s, 0);
        while t < e {
            t = (t + r.between(20.0, 45.0) as i64 * 60).min(e);
            db.execute("INSERT INTO GARMIN_SLEEP_STAGE_SAMPLE VALUES (?1, ?2)", (t * 1000, [2, 3, 2, 4, 2, 4, 1][stage % 7]))?;
            stage += 1;
        }
        let hrv = 48.0 + 10.0 * progress + 5.0 * form + 4.0 * r.noise();
        db.execute("INSERT INTO GARMIN_HRV_SUMMARY_SAMPLE VALUES (?1, ?2)", (e * 1000, hrv as i64))?;
        db.execute("INSERT INTO GARMIN_HEART_RATE_RESTING_SAMPLE VALUES (?1, ?2)", (e * 1000, (60.0 - 4.0 * progress - 2.0 * form + r.noise()) as i64))?;
        let steps = r.between(3500.0, 11000.0);
        for h in 0..12 {
            db.execute("INSERT INTO GARMIN_ACTIVITY_SAMPLE VALUES (?1, 1, ?2)", (at(d, 8.0 + f64::from(h)), (steps * f64::from(h + 1) / 12.0) as i64))?;
        }

        // Study, food.
        let study = (55.0 + 40.0 * progress + 14.0 * form + 18.0 * r.noise()).max(0.0);
        anki.insert(d.to_string(), json!([(study * 4.2) as i64, (study / 5.0) as i64, (study * 60_000.0) as i64, 1]));
        for (name, kcal, protein, caffeine, grams) in
            [("Oatmeal", 380.0, 13.0, 0.0, 90.0), ("Coffee", 4.0, 0.0, 80.0, 40.0), ("Pasta with lentils", 640.0, 27.0, 0.0, 320.0), ("Yogurt", 130.0, 11.0, 0.0, 170.0), ("Salmon and rice", 690.0, 41.0, 0.0, 380.0)]
        {
            seq += 1;
            let q = r.between(0.7, 1.4);
            food += &json!({"t": "food_entry", "id": format!("f{seq}"), "ts": seq, "d": {"date": d, "name": name, "quantity": q, "gramsPerUnit": grams,
                "nutrients": {"kcal": kcal * q, "protein": protein * q, "carbs": kcal * q / 9.0, "fat": kcal * q / 40.0, "caffeine": caffeine * q}}}).to_string();
            food.push('\n');
        }

        // Personal values.
        let feel = |x: f64| x.round().clamp(1.0, 10.0);
        for (def, v) in [
            (&clarity, feel(5.6 + 1.2 * progress + 0.9 * form + 0.7 * (sleep - 7.0) + 0.8 * r.noise())),
            (&mood, feel(6.0 + 1.1 * form + 0.9 * r.noise())),
            (&walk, f64::from(u8::from(r.f() < 0.45 + 0.3 * progress))),
        ] {
            custom::save_value(&vault, &pk, phone, def, &custom::Value { metric: def.id.clone(), date: d, value: v, updated: 1 })?;
        }

        // PC and phone use.
        let (mut t, mut spans) = (at(d, 9.0), vec![]);
        for (app, title, mean) in [("anki", "", study / 60.0), ("firefox", "The Rust Programming Language — Mozilla Firefox", 1.1), ("org.kde.kate", "", 1.6),
            ("firefox", "Video - YouTube — Mozilla Firefox", 1.3 - 0.6 * progress), ("org.kde.konsole", "", 0.9), ("vlc", "", 0.5)]
        {
            let len = (3600.0 * (mean + 0.25 * r.noise())).max(300.0) as i64;
            spans.push(json!({"s": t, "e": t + len, "k": "app", "app": app, "title": title}));
            t += len + 600;
        }
        let doc = json!({"format": 1, "source": pc::SOURCE, "device": desk, "run": "demo", "date": d, "utc_offset_min": offset, "idle_seconds": 180, "spans": spans});
        vault.write_sealed(&pk, &Vault::rel_path(desk, pc::SOURCE, &format!("{d}_demo"))?, &serde_json::to_vec(&doc)?)?;
        unlocks::save(&vault, &pk, phone, &unlocks::Day { format: 1, date: d, count: (74.0 - 30.0 * progress + 9.0 * r.noise()).max(5.0) as u32, updated: 1 })?;

        // Exercises and tests.
        if k < 80 && r.f() < 0.75 {
            for (exercise, hour, minutes) in [("breath", 21.5, 10.0), ("meditation", 8.2, 13.0)] {
                if r.f() < 0.8 {
                    let start = at(d, hour);
                    calm::save(&vault, &pk, phone, &serde_json::from_value(json!({
                        "format": 1, "id": format!("{exercise}-{d}"), "exercise": exercise, "start": start, "utc_offset_min": offset,
                        "stop": start + (minutes * 60.0) as i64, "seconds": minutes * 60.0, "planned_s": minutes * 60.0, "end": "finished",
                        "settings": {}, "english": true, "said": [], "events": []}))?)?;
                }
            }
        }
        if k < 120 && r.f() < 0.6 {
            let start = at(d, 18.0);
            att::save(&vault, &pk, desk, &serde_json::from_value(json!({
                "format": 1, "id": format!("att-{d}"), "start": start, "utc_offset_min": offset, "stop": start + 720, "seconds": 720.0, "planned_s": 720.0,
                "end": "finished", "settings": {}, "english": true, "sounds": [], "steps": [], "events": []}))?)?;
        }
        if k < 90 && r.f() < 0.5 {
            let mut t = 0.0;
            let trials: Vec<pvt::Trial> = (1..=38).map(|n| {
                let (isi, rt) = (r.between(1000.0, 4000.0), 262.0 - 12.0 * form + 32.0 * r.noise() + if r.f() < 0.05 { 130.0 } else { 0.0 });
                t += isi + rt;
                pvt::Trial { n, kind: "valid".into(), rt_ms: Some(rt), isi_ms: isi, t_ms: t }
            }).collect();
            pvt::save(&vault, &pk, phone, &pvt::Session {
                format: 1, id: format!("pvt-{d}"), battery: String::new(), start: at(d, 10.0), utc_offset_min: offset, duration_s: 180.0, kss: 4, fog: 3,
                context: vec![], summary: pvt::summarize(&trials).unwrap(), trials,
            })?;
        }
    }
    db.execute_batch("COMMIT")?;
    std::fs::write(base.join("ankidata/stats.json"), json!({"version": 2, "days": anki}).to_string())?;
    std::fs::write(base.join("macrofalco/log-demo.jsonl"), food)?;

    for (i, (days, time, text, note, path, intensity)) in [
        (0, "09:40", "Finished the chapter on tides", "Explained it out loud without looking at the notes.", "happy/proud/confident", 7),
        (1, "18:15", "Long walk by the river", "", "happy/peaceful/thankful", 6),
        (2, "15:30", "Library closed early", "Went home and studied there.", "angry/frustrated/annoyed", 4),
        (4, "21:00", "Board games with friends", "", "happy/playful/cheeky", 8),
        (6, "11:20", "Practice exam", "Better than the last one; still slow on geometry.", "happy/optimistic/hopeful", 6),
        (9, "22:10", "Could not fall asleep", "Coffee after five.", "bad/tired/unfocussed", 5),
    ].into_iter().enumerate() {
        events::save(&vault, &pk, phone, &events::Event {
            id: format!("demo{i}"), date: today - Days::new(days), time: Some(time.into()), text: text.into(), note: note.into(),
            emotions: vec![events::EmotionEntry { path: path.into(), intensity: Some(intensity) }], emotion: None, intensity: None, created: i as i64,
        })?;
    }
    for (app, cat) in [("anki", "good"), ("org.kde.kate", "good"), ("web:YouTube", "bad"), ("vlc", "bad")] {
        pc::set_category(&vault, &sk, &pk, phone, app, cat, 1)?;
    }
    let chart = |id: &str, name: &str, metrics: &[&str]| charts::Chart { id: id.into(), name: name.into(), metrics: metrics.iter().map(|m| m.to_string()).collect() };
    charts::save(&vault, &pk, phone, &charts::Doc { format: 1, updated: 1, on: true, charts: vec![
        chart("c1", "Study and clarity", &["anki.minutes", "custom.clarity"]),
        chart("c2", "Sleep and HRV", &["gb.sleep", "gb.hrv"]),
        chart("c3", "Screens", &["pc.good", "pc.bad", "phone.unlocks"]),
    ] })?;
    let mut main = quest::Quest { updated: 1, name: "Become an astronomer".into(), unit: "credits".into(), ..quest::Quest::new() };
    for (i, (group, name, weight, days, result)) in [
        ("Year 1", "Calculus", 9.0, 820, "27"), ("Year 1", "Mechanics", 9.0, 760, "25"), ("Year 1", "Programming", 6.0, 700, "30"), ("Year 1", "Chemistry", 6.0, 655, "24"),
        ("Year 2", "Linear algebra", 6.0, 500, "28"), ("Year 2", "Electromagnetism", 9.0, 410, "26"), ("Year 2", "Optics", 6.0, 330, "29"), ("Year 2", "Statistics", 6.0, 0, ""),
        ("Year 3", "Observatory lab", 12.0, 140, "30L"), ("Year 3", "Stellar physics", 9.0, -24, ""), ("Year 3", "Cosmology", 9.0, -75, ""), ("Year 3", "Thesis", 15.0, 0, ""),
    ].into_iter().enumerate() {
        let date = if days >= 0 { today - Days::new(days as u64) } else { today + Days::new(-days as u64) };
        main.steps.push(quest::Step { id: format!("t{i}"), name: name.into(), group: group.into(), weight, done: days > 0, date: (days != 0).then_some(date), result: result.into() });
    }
    quest::save(&vault, &pk, desk, &main)?;
    println!("{}: password \"{PASSWORD}\"", base.display());
    Ok(())
}
