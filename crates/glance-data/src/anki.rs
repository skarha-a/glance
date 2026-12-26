//! AnkiStats: `ankidata/stats.json` (version 2), scritto dall'add-on di Anki.
//! `days`: {"AAAA-MM-GG": [ripetute, imparate, ms, punti]} con il rollover di Anki già applicato.

use crate::{Metric, parse_date};
use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize)]
struct Stats {
    version: u32,
    days: BTreeMap<String, Vec<f64>>,
}

pub fn load(path: &Path, today: NaiveDate) -> Result<Vec<Metric>> {
    let s = std::fs::read_to_string(path).with_context(|| format!("lettura di {}", path.display()))?;
    parse(&s, today)
}

pub fn parse(s: &str, today: NaiveDate) -> Result<Vec<Metric>> {
    let st: Stats = serde_json::from_str(s).context("stats.json non valido")?;
    if st.version != 2 {
        bail!("versione di stats.json non supportata: {}", st.version);
    }
    let mut reps = Metric::new("anki.reviews", "Ripetizioni Anki", "carte", "Studio", 0).with_better("higher");
    let mut new = Metric::new("anki.learned", "Carte nuove", "carte", "Studio", 0).with_better("higher");
    let mut mins = Metric::new("anki.minutes", "Tempo di studio", "min", "Studio", 0).with_better("higher");
    for (d, v) in &st.days {
        let Some(day) = parse_date(d) else { continue };
        if day > today {
            continue;
        }
        reps.add(day, v.first().copied().unwrap_or(0.0));
        new.add(day, v.get(1).copied().unwrap_or(0.0));
        mins.add(day, v.get(2).copied().unwrap_or(0.0) / 60_000.0);
    }
    let mut out = vec![reps, mins, new];
    for m in &mut out {
        m.zero_fill(today);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn giorni_e_zeri() {
        let s = r#"{"version":2,"days":{"2026-11-10":[100,5,600000,1],"2026-11-12":[50,0,120000,1]}}"#;
        let ms = parse(s, "2026-11-13".parse().unwrap()).unwrap();
        let reps = &ms[0];
        assert_eq!(reps.days.len(), 4);
        assert_eq!(reps.days[&"2026-11-11".parse().unwrap()], 0.0);
        assert_eq!(ms[1].days[&"2026-11-10".parse().unwrap()], 10.0);
    }
}
