//! MacroFalco: `log-*.jsonl` (un file per dispositivo, solo aggiunte).
//! Ogni riga: {"t": tipo, "id", "ts": ms, "dev", "d": dati} oppure {"del": true}.
//! Lettura come fa MacroFalco: per (tipo, id) vince il `ts` più recente; `del` elimina.

use crate::{Metric, parse_date};
use anyhow::{Context, Result};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Tipi che servono a Glance: gli altri si scartano subito (meno memoria).
const TYPES: [&str; 5] = ["food_entry", "weight", "gym_cell", "mf_reference", "checkin"];

/// Una riga del log: `d` resta grezzo (si decodifica solo la versione che vince).
#[derive(Deserialize)]
struct Line<'a> {
    #[serde(borrow)]
    t: Option<Cow<'a, str>>,
    #[serde(borrow)]
    id: Option<Cow<'a, str>>,
    ts: Option<i64>,
    #[serde(default)]
    del: bool,
    #[serde(borrow)]
    d: Option<&'a RawValue>,
}

/// I campi di `d` usati da Glance (gli altri si saltano senza costruirli).
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Data {
    date: Option<String>,
    name: Option<String>,
    quantity: Option<f64>,
    grams_per_unit: Option<f64>,
    nutrients: Option<Nutrients>,
    kg: Option<f64>,
    expenditure_kcal: Option<f64>,
    status: Option<String>,
    expenditure: Option<f64>,
    text: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Nutrients {
    kcal: Option<f64>,
    protein: Option<f64>,
    carbs: Option<f64>,
    fat: Option<f64>,
    caffeine: Option<f64>,
}

/// Prefisso degli id delle serie dei singoli cibi (`mf.food:<nome>`): non stanno fra le metriche,
/// [crate::load_all] le sposta in `Dataset::foods` per sceglierle nei grafici.
pub const FOOD_PREFIX: &str = "mf.food:";

/// Cibi da offrire nei grafici: quelli mangiati negli ultimi `FOOD_RECENT_DAYS` giorni (con tutta la storia).
const FOOD_RECENT_DAYS: i64 = 365;

type Latest = HashMap<(String, String), (i64, Option<String>)>;

pub fn load(dir: &Path, today: NaiveDate) -> Result<Vec<Metric>> {
    let mut latest: Latest = HashMap::new();
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("lettura di {}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            n.starts_with("log-") && n.ends_with(".jsonl")
        })
        .collect();
    files.sort();
    for f in files {
        let r = BufReader::new(std::fs::File::open(&f)?);
        for line in r.lines() {
            let Ok(line) = line else { continue };
            merge_line(&mut latest, &line);
        }
    }
    // Ordine fisso (per tipo e id): le somme in virgola mobile escono sempre uguali, e così il
    // JSON per l'app, che non ridisegna niente se i dati non sono cambiati.
    let mut entities: Vec<_> = latest.into_iter().filter_map(|(k, (_, d))| d.map(|d| (k, d))).collect();
    entities.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(build(entities.into_iter().map(|((t, _), d)| (t, d)), today))
}

fn merge_line(latest: &mut Latest, line: &str) {
    // Filtro veloce prima del parsing.
    if !TYPES.iter().any(|t| line.contains(t)) {
        return;
    }
    let Ok(v) = serde_json::from_str::<Line>(line) else { return };
    let (Some(t), Some(id), Some(ts)) = (v.t, v.id, v.ts) else { return };
    if !TYPES.contains(&t.as_ref()) {
        return;
    }
    let key = (t.into_owned(), id.into_owned());
    if latest.get(&key).is_some_and(|(old, _)| *old > ts) {
        return;
    }
    let data = if v.del { None } else { Some(v.d.map_or("null", |d| d.get()).to_string()) };
    latest.insert(key, (ts, data));
}

fn build(entities: impl Iterator<Item = (String, String)>, today: NaiveDate) -> Vec<Metric> {
    let mut kcal = Metric::new("mf.kcal", "Calorie", "kcal", "Alimentazione", 0);
    let mut protein = Metric::new("mf.protein", "Proteine", "g", "Alimentazione", 0);
    let mut carbs = Metric::new("mf.carbs", "Carboidrati", "g", "Alimentazione", 0);
    let mut fat = Metric::new("mf.fat", "Grassi", "g", "Alimentazione", 0);
    let mut caffeine = Metric::new("mf.caffeine", "Caffeina", "mg", "Alimentazione", 0);
    // Grammi al giorno per cibo (per nome); i giorni senza quel cibo mancano (l'app li mette a zero
    // nei giorni con almeno un alimento registrato, cioè quelli delle calorie).
    let mut foods: HashMap<String, Metric> = HashMap::new();
    let mut weight = Metric::new("mf.weight", "Peso", "kg", "Corpo", 1);
    let mut weight_n: HashMap<NaiveDate, f64> = HashMap::new();
    let mut gym = Metric::new("mf.gym", "Allenamento", "sì/no", "Allenamento", 0).with_better("higher");
    // Spesa energetica: giornaliera dall'export importato (`mf_reference`), poi i check-in
    // accettati di MacroFalco (uno a settimana). La serie giornaliera che MacroFalco calcola
    // per la sua dashboard non è nei log.
    let mut expenditure = Metric::new("mf.expenditure", "Spesa energetica", "kcal", "Alimentazione", 0);
    let mut checkins: Vec<(NaiveDate, f64)> = Vec::new();

    for (t, raw) in entities {
        let Ok(d) = serde_json::from_str::<Data>(&raw) else { continue };
        let Some(day) = d.date.as_deref().and_then(parse_date) else { continue };
        if day > today {
            continue;
        }
        match t.as_str() {
            "food_entry" => {
                let n = d.nutrients.unwrap_or_default();
                kcal.add(day, n.kcal.unwrap_or(0.0));
                protein.add(day, n.protein.unwrap_or(0.0));
                carbs.add(day, n.carbs.unwrap_or(0.0));
                fat.add(day, n.fat.unwrap_or(0.0));
                caffeine.add(day, n.caffeine.unwrap_or(0.0));
                if let Some(name) = d.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let grams = d.quantity.unwrap_or(0.0) * d.grams_per_unit.unwrap_or(1.0);
                    foods
                        .entry(name.to_string())
                        .or_insert_with(|| Metric::new(&format!("{FOOD_PREFIX}{name}"), name, "g", "Cibi", 0))
                        .add(day, grams.max(0.0));
                }
            }
            "weight" => {
                if let Some(kg) = d.kg {
                    weight.add(day, kg);
                    *weight_n.entry(day).or_insert(0.0) += 1.0;
                }
            }
            "mf_reference" => {
                if let Some(k) = d.expenditure_kcal {
                    expenditure.days.insert(day, k);
                }
            }
            "checkin" => {
                if d.status.as_deref() == Some("accepted") && let Some(k) = d.expenditure {
                    checkins.push((day, k));
                }
            }
            "gym_cell" if d.text.as_deref().is_some_and(|s| !s.trim().is_empty()) => {
                gym.days.insert(day, 1.0);
            }
            _ => {}
        }
    }
    // Più pesate nello stesso giorno: media.
    for (day, n) in weight_n {
        if let Some(v) = weight.days.get_mut(&day) {
            *v /= n;
        }
    }
    for (day, k) in checkins {
        expenditure.days.insert(day, k);
    }
    gym.zero_fill(today);
    // Senza nessuna caffeina registrata la metrica non serve (MacroFalco vecchi non la scrivono).
    if !caffeine.days.values().any(|v| *v > 0.0) {
        caffeine.days.clear();
    }
    let recent = today - chrono::Duration::days(FOOD_RECENT_DAYS);
    let mut foods: Vec<Metric> = foods.into_values().filter(|m| m.days.keys().next_back().is_some_and(|d| *d >= recent)).collect();
    foods.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    let mut out = vec![kcal, expenditure, protein, carbs, fat, caffeine, weight, gym];
    out.extend(foods);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_str(lines: &[&str]) -> Vec<Metric> {
        let mut latest = HashMap::new();
        for l in lines {
            merge_line(&mut latest, l);
        }
        build(latest.into_iter().filter_map(|((t, _), (_, d))| d.map(|d| (t, d))), "2026-11-13".parse().unwrap())
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn somma_ultima_versione_e_cancellazioni() {
        let ms = load_str(&[
            r#"{"t":"food_entry","id":"a","ts":1,"d":{"date":"2026-11-12","nutrients":{"kcal":100,"protein":10}}}"#,
            r#"{"t":"food_entry","id":"a","ts":3,"d":{"date":"2026-11-12","nutrients":{"kcal":300,"protein":30}}}"#,
            r#"{"t":"food_entry","id":"a","ts":2,"d":{"date":"2026-11-12","nutrients":{"kcal":999}}}"#,
            r#"{"t":"food_entry","id":"b","ts":1,"d":{"date":"2026-11-12","nutrients":{"kcal":50}}}"#,
            r#"{"t":"food_entry","id":"c","ts":1,"d":{"date":"2026-11-12","nutrients":{"kcal":70}}}"#,
            r#"{"t":"food_entry","id":"c","ts":2,"del":true}"#,
            r#"{"t":"weight","id":"w1","ts":1,"d":{"date":"2026-11-11","kg":97.0}}"#,
            r#"{"t":"weight","id":"w2","ts":1,"d":{"date":"2026-11-11","kg":98.0}}"#,
            r#"{"t":"gym_cell","id":"g","ts":1,"d":{"date":"2026-11-10","text":"60 - (100)"}}"#,
            r#"{"t":"mf_reference","id":"r1","ts":1,"d":{"date":"2026-10-20","trendKg":97.0,"expenditureKcal":2500.0}}"#,
            r#"{"t":"checkin","id":"c1","ts":1,"d":{"date":"2026-11-09","status":"accepted","expenditure":2383.4}}"#,
            r#"{"t":"checkin","id":"c2","ts":1,"d":{"date":"2026-11-10","status":"rejected","expenditure":9999.0}}"#,
            r#"non json"#,
        ]);
        let get = |id: &str| ms.iter().find(|m| m.id == id).unwrap();
        assert_eq!(get("mf.kcal").days[&day("2026-11-12")], 350.0);
        assert_eq!(get("mf.protein").days[&day("2026-11-12")], 30.0);
        assert_eq!(get("mf.weight").days[&day("2026-11-11")], 97.5);
        let exp = &get("mf.expenditure").days;
        assert_eq!(exp.len(), 2);
        assert_eq!(exp[&day("2026-11-09")], 2383.4);
        let gym = &get("mf.gym").days;
        assert_eq!(gym.len(), 4);
        assert_eq!(gym[&day("2026-11-10")], 1.0);
        assert_eq!(gym[&day("2026-11-11")], 0.0);
    }

    #[test]
    fn cibi_in_grammi_e_caffeina() {
        let ms = load_str(&[
            r#"{"t":"food_entry","id":"a","ts":1,"d":{"date":"2026-11-12","name":"Coffee, espresso","quantity":0.5,"gramsPerUnit":60,"nutrients":{"kcal":1,"caffeine":63.6}}}"#,
            r#"{"t":"food_entry","id":"b","ts":1,"d":{"date":"2026-11-12","name":"Coffee, espresso","quantity":1,"gramsPerUnit":60,"nutrients":{"kcal":2,"caffeine":127.2}}}"#,
            r#"{"t":"food_entry","id":"c","ts":1,"d":{"date":"2026-11-11","name":"Riso","quantity":80,"nutrients":{"kcal":280}}}"#,
            r#"{"t":"food_entry","id":"d","ts":1,"d":{"date":"2024-01-01","name":"Vecchio","quantity":10,"nutrients":{"kcal":10}}}"#,
        ]);
        let get = |id: &str| ms.iter().find(|m| m.id == id);
        let coffee = get("mf.food:Coffee, espresso").unwrap();
        assert_eq!(coffee.days[&day("2026-11-12")], 90.0);
        assert_eq!(coffee.days.len(), 1, "solo i giorni con il cibo");
        assert_eq!(get("mf.food:Riso").unwrap().days[&day("2026-11-11")], 80.0, "senza gramsPerUnit vale 1");
        assert!(get("mf.food:Vecchio").is_none(), "non mangiato nell'ultimo anno");
        let caf = &get("mf.caffeine").unwrap().days;
        assert!((caf[&day("2026-11-12")] - 190.8).abs() < 1e-9);
        assert_eq!(caf[&day("2026-11-11")], 0.0);
        // Senza caffeina da nessuna parte la metrica resta vuota (e load_all la scarta).
        let ms = load_str(&[r#"{"t":"food_entry","id":"c","ts":1,"d":{"date":"2026-11-11","name":"Riso","nutrients":{"kcal":280}}}"#]);
        assert!(ms.iter().find(|m| m.id == "mf.caffeine").unwrap().days.is_empty());
    }

    /// A parità di `ts` vince la riga che viene dopo (nell'ordine dei file), anche leggendo in parallelo.
    #[test]
    fn parita_di_ts_vince_l_ultima_riga() {
        let d = tempfile::tempdir().unwrap();
        let up = r#"{"t":"food_entry","id":"a","ts":5,"d":{"date":"2026-11-12","nutrients":{"kcal":100}}}"#;
        let del = r#"{"t":"food_entry","id":"a","ts":5,"del":true}"#;
        let other = r#"{"t":"food_entry","id":"b","ts":1,"d":{"date":"2026-11-12","nutrients":{"kcal":1}}}"#;
        let pad = std::iter::repeat_n(other, 200).collect::<Vec<_>>().join("\n");
        let today: NaiveDate = "2026-11-13".parse().unwrap();
        std::fs::write(d.path().join("log-a.jsonl"), format!("{pad}\n{up}\n")).unwrap();
        std::fs::write(d.path().join("log-b.jsonl"), format!("{del}\n{pad}\n")).unwrap();
        let kcal = |ms: Vec<Metric>| ms.into_iter().find(|m| m.id == "mf.kcal").unwrap().days[&day("2026-11-12")];
        assert_eq!(kcal(load(d.path(), today).unwrap()), 1.0, "cancellata dalla riga dopo");
        std::fs::write(d.path().join("log-a.jsonl"), format!("{pad}\n{del}\n")).unwrap();
        std::fs::write(d.path().join("log-b.jsonl"), format!("{up}\n{pad}\r\n")).unwrap();
        assert_eq!(kcal(load(d.path(), today).unwrap()), 101.0, "rimessa dalla riga dopo");
    }
}
