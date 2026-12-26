//! Respiro lento e meditazione: un file cifrato per sessione, `data/<dispositivo>/calm/<id>.glc`, riscritto mentre va
//! avanti come quelli dell'attention training (`att.rs`).

use crate::{Metric, onda};
use crate::att::Change;
use anyhow::{Result, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SOURCE: &str = "calm";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Session {
    pub format: u32,
    pub id: String,
    /// "breath" o "meditation".
    pub exercise: String,
    /// Inizio e fine (o ultimo salvataggio), secondi Unix.
    pub start: i64,
    pub utc_offset_min: i32,
    pub stop: i64,
    /// Secondi fatti (senza le pause) e previsti.
    pub seconds: f64,
    pub planned_s: f64,
    /// "finished", "stopped" o "running" (chiusa di colpo).
    pub end: String,
    pub settings: serde_json::Value,
    pub english: bool,
    /// Frasi e campane sentite: secondo e nome.
    pub said: Vec<(f64, String)>,
    #[serde(default)]
    pub events: Vec<Change>,
    /// Il battito, se è arrivato (respiro lento sul telefono).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart: Option<HeartLog>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct HeartLog {
    /// "rr" = intervalli misurati, "bpm" = ricavati dai battiti al minuto.
    pub source: String,
    /// Secondo e intervallo dal battito prima, in ms, come arrivati (anche quelli che saltano).
    pub beats: Vec<(f64, u32)>,
    /// Respiri guidati davvero: inizio, inspirazione, espirazione, in secondi.
    pub breaths: Vec<(f64, f64, f64)>,
    /// Ritmi provati (decimi di respiri al minuto) e ampiezza dell'onda del cuore, in battiti al minuto.
    #[serde(default)]
    pub waves: Vec<(u32, f64)>,
    /// Il migliore, se la ricerca è finita.
    #[serde(default)]
    pub best: Option<u32>,
}

impl Session {
    pub fn local_start(&self) -> Option<NaiveDateTime> {
        DateTime::from_timestamp(self.start + i64::from(self.utc_offset_min) * 60, 0).map(|d| d.naive_utc())
    }
}

pub fn save(vault: &Vault, pk: &PublicKey, device: &str, s: &Session) -> Result<()> {
    if s.format != 1 || !s.seconds.is_finite() || s.seconds < 0.0 {
        bail!("sessione non valida");
    }
    vault.write_sealed(pk, &Vault::rel_path(device, SOURCE, &s.id)?, &serde_json::to_vec(s)?)
}

/// Tutte le sessioni di tutti i dispositivi, dalla più vecchia.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<Vec<Session>> {
    let rels: Vec<String> = vault.list()?.into_iter().filter(|r| crate::device_of(r, SOURCE).is_some()).collect();
    let read = crate::par_map(&rels, |rel| crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<Session>(&p).ok()));
    let mut out: Vec<Session> = read.into_iter().flatten().filter(|s| s.format == 1).collect();
    out.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    Ok(out)
}

/// Respiri per arrivare al ritmo, e respiri per ogni misura dell'onda.
const SETTLE: usize = 8;
const PART: usize = 5;

/// Respiri al minuto fatti, onda del cuore (battiti al minuto) e accordo con il respiro (%), tolto l'avvio. `None` sotto i
/// 15 respiri buoni, e nella ricerca del ritmo, dove i ritmi sono tanti.
fn heart_of(s: &Session) -> Option<[f64; 3]> {
    let h = s.heart.as_ref().filter(|_| s.settings["heart"] != "search")?;
    let done: Vec<onda::Breath> = h.breaths.iter().copied().filter(|b| b.0 + b.1 + b.2 <= s.seconds).collect();
    let rrs = || h.beats.iter().map(|b| f64::from(b.1));
    let good: Vec<(f64, f64)> =
        h.beats.iter().enumerate().filter(|(i, b)| onda::plausible(rrs().take(*i), f64::from(b.1))).map(|(_, b)| (b.0, f64::from(b.1))).collect();
    let waves: Vec<onda::Wave> = done
        .get(SETTLE..)?
        .as_chunks::<PART>()
        .0
        .iter()
        .filter_map(|c| onda::wave(good.iter().copied(), &done, c[0].0, c[PART - 1].0 + c[PART - 1].1 + c[PART - 1].2))
        .collect();
    if waves.len() < 3 {
        return None;
    }
    let mean = |f: fn(&onda::Wave) -> f64| waves.iter().map(f).sum::<f64>() / waves.len() as f64;
    let steady = &done[SETTLE..];
    let pace = 60.0 * steady.len() as f64 / steady.iter().map(|b| b.1 + b.2).sum::<f64>();
    Some([pace, mean(|w| w.bpm), 100.0 * mean(|w| w.sync)])
}

/// `breath.minutes` e `meditation.minutes`: minuti al giorno, zero nei giorni senza dalla prima volta in poi. Dal battito:
/// `breath.wave`, `breath.sync` e `breath.pace`, medie delle sessioni del giorno. Ci sono anche senza giorni, per poterle
/// già mettere in un grafico.
pub fn metrics(sessions: &[Session], today: NaiveDate) -> Vec<Metric> {
    let day = |s: &Session| s.local_start().map(|t| t.date()).filter(|d| *d <= today);
    let mut out: Vec<Metric> = [("breath", "breath.minutes", "Respiro lento"), ("meditation", "meditation.minutes", "Meditazione")]
        .into_iter()
        .map(|(kind, id, label)| {
            let mut m = Metric::new(id, label, "min", "Esercizi", 0).with_better("higher");
            for s in sessions.iter().filter(|s| s.exercise == kind) {
                if let Some(d) = day(s) {
                    m.add(d, s.seconds / 60.0);
                }
            }
            m.zero_fill(today);
            m
        })
        .collect();
    let mut days: BTreeMap<NaiveDate, Vec<[f64; 3]>> = BTreeMap::new();
    for s in sessions.iter().filter(|s| s.exercise == "breath") {
        if let (Some(d), Some(v)) = (day(s), heart_of(s)) {
            days.entry(d).or_default().push(v);
        }
    }
    let heart = [
        Metric::new("breath.wave", "Respiro: onda del cuore", "bpm", "Esercizi", 1).with_better("higher"),
        Metric::new("breath.sync", "Respiro: cuore in accordo", "%", "Esercizi", 0).with_better("higher"),
        Metric::new("breath.pace", "Respiro: ritmo", "resp/min", "Esercizi", 1),
    ];
    for (mut m, k) in heart.into_iter().zip([1, 2, 0]) {
        m.days = days.iter().map(|(d, v)| (*d, v.iter().map(|x| x[k]).sum::<f64>() / v.len() as f64)).collect();
        out.push(m);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_rilegge_e_divide_i_minuti() {
        let (_d, v, pk, sk) = crate::test_vault();
        let s = |id: &str, exercise: &str, seconds: f64| Session {
            format: 1,
            id: id.into(),
            exercise: exercise.into(),
            start: "2026-12-25T10:00:00".parse::<NaiveDateTime>().unwrap().and_utc().timestamp(),
            utc_offset_min: 60,
            stop: 0,
            seconds,
            planned_s: 600.0,
            end: "finished".into(),
            settings: serde_json::json!({"minutes": 10}),
            english: false,
            said: vec![(5.0, "comodo-1".into())],
            events: vec![],
            heart: (id == "a").then(|| HeartLog { source: "rr".into(), beats: vec![(1.2, 910)], breaths: vec![(1.0, 4.0, 6.0)], waves: vec![(60, 7.5)], best: None }),
        };
        // I file scritti prima del battito si leggono ancora.
        let old = serde_json::to_string(&s("b", "meditation", 900.0)).unwrap();
        assert!(!old.contains("heart") && serde_json::from_str::<Session>(&old).unwrap().heart.is_none());
        save(&v, &pk, "tel-a", &s("a", "breath", 600.0)).unwrap();
        save(&v, &pk, "pc-a", &s("b", "meditation", 900.0)).unwrap();
        let all = load(&v, &sk).unwrap();
        assert_eq!(all, [s("a", "breath", 600.0), s("b", "meditation", 900.0)]);
        let m = metrics(&all, "2026-12-26".parse().unwrap());
        assert_eq!(m.iter().map(|m| m.days.values().copied().collect::<Vec<_>>()).collect::<Vec<_>>(), [vec![10.0, 0.0], vec![15.0, 0.0], vec![], vec![], vec![]]);
        assert!(save(&v, &pk, "pc-a", &Session { seconds: -1.0, ..s("c", "breath", 0.0) }).is_err());
    }

    #[test]
    fn metriche_dal_battito() {
        // 5 minuti a 6 al minuto, cuore a 65 con un'onda di 10 battiti; un battito perso ogni tanto.
        let breaths: Vec<onda::Breath> = (0..30).map(|i| (f64::from(i) * 10.0, 4.0, 6.0)).collect();
        let (mut t, mut beats) = (0.0, vec![]);
        while t < 300.0 {
            let hr = 65.0 + 5.0 * onda::phase(&breaths, t).map_or(0.0, f64::sin);
            t += 60.0 / hr;
            beats.push((t, (60_000.0 / hr) as u32 * if beats.len() % 50 == 49 { 2 } else { 1 }));
        }
        let mut s = Session {
            format: 1,
            id: "a".into(),
            exercise: "breath".into(),
            start: "2026-12-26T10:00:00".parse::<NaiveDateTime>().unwrap().and_utc().timestamp(),
            utc_offset_min: 60,
            stop: 0,
            seconds: 300.0,
            planned_s: 600.0,
            end: "stopped".into(),
            settings: serde_json::json!({"heart": "follow"}),
            english: false,
            said: vec![],
            events: vec![],
            heart: Some(HeartLog { source: "rr".into(), beats, breaths, waves: vec![], best: None }),
        };
        let today = "2026-12-26".parse().unwrap();
        let get = |s: &Session, id: &str| metrics(std::slice::from_ref(s), today).iter().find(|m| m.id == id).unwrap().days.values().next().copied();
        assert!((get(&s, "breath.wave").unwrap() - 10.0).abs() < 1.0);
        assert!(get(&s, "breath.sync").unwrap() > 80.0);
        assert!((get(&s, "breath.pace").unwrap() - 6.0).abs() < 1e-9);
        // Troppo corta: solo i minuti.
        s.seconds = 120.0;
        assert_eq!((get(&s, "breath.wave"), get(&s, "breath.minutes")), (None, Some(2.0)));
        s.seconds = 300.0;
        s.settings["heart"] = "search".into();
        assert_eq!(get(&s, "breath.pace"), None);
    }
}
