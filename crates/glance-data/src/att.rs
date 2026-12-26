//! Sessioni di attention training fatte al PC (dashboard da terminale). Un file cifrato per sessione,
//! `data/<dispositivo>/att/<id>.glc`, riscritto mentre va avanti: se il terminale si chiude di colpo non si perde.

use crate::Metric;
use anyhow::{Result, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "att";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Session {
    pub format: u32,
    pub id: String,
    /// Inizio, secondi Unix.
    pub start: i64,
    pub utc_offset_min: i32,
    /// Fine (o ultimo salvataggio, se `end` è "running"), secondi Unix: conta anche le pause.
    pub stop: i64,
    /// Secondi di esercizio fatti (senza le pause) e previsti.
    pub seconds: f64,
    pub planned_s: f64,
    /// "finished" = fino in fondo, "stopped" = interrotta, "running" = chiusa di colpo mentre andava.
    pub end: String,
    /// Tutte le impostazioni di quel momento, come in `dashboard.toml` (tabella `att`).
    pub settings: serde_json::Value,
    /// La voce parlava inglese.
    pub english: bool,
    pub sounds: Vec<Sound>,
    /// Quello che ha detto la voce, fin dove si è arrivati.
    pub steps: Vec<Step>,
    /// Pause e cambi di volume.
    #[serde(default)]
    pub events: Vec<Change>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Sound {
    pub category: String,
    /// Direzione in gradi: di lato (0 davanti, 90 a destra) e in altezza (0 alle orecchie).
    pub az: f64,
    pub el: f64,
    /// Volume dato dal bilanciamento, in dB rispetto agli altri.
    pub level_db: f64,
    /// Tipi (razza, specie, brano) sentiti: da quale secondo e quale. Vuoto se la categoria non ne ha.
    #[serde(default)]
    pub kinds: Vec<(f64, String)>,
    /// File suonati, e quando: secondo e posizione in `files` (lo stesso di seguito conta una volta).
    pub files: Vec<String>,
    pub played: Vec<(f64, usize)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Step {
    pub at: f64,
    /// "selective", "switching", "divided".
    pub phase: String,
    /// Suono da seguire, posizione in `sounds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<usize>,
    /// "name", "intro", "faster", "all", "end".
    pub say: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Change {
    pub at: f64,
    /// Secondi Unix.
    pub time: i64,
    /// "pause", "resume", "volume".
    pub what: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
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

/// `att.minutes`: minuti di esercizio al giorno, zero nei giorni senza dalla prima sessione in poi.
pub fn metrics(sessions: &[Session], today: NaiveDate) -> Vec<Metric> {
    let mut m = Metric::new("att.minutes", "Attention training", "min", "Esercizi", 0).with_better("higher");
    for s in sessions {
        if let Some(d) = s.local_start().map(|t| t.date()).filter(|d| *d <= today) {
            m.add(d, s.seconds / 60.0);
        }
    }
    m.zero_fill(today);
    vec![m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_rilegge_e_conta_i_minuti() {
        let (_d, v, pk, sk) = crate::test_vault();
        let s = |id: &str, start: &str, seconds: f64| Session {
            format: 1,
            id: id.into(),
            start: start.parse::<NaiveDateTime>().unwrap().and_utc().timestamp() - 3600,
            utc_offset_min: 60,
            stop: 0,
            seconds,
            planned_s: 720.0,
            end: "stopped".into(),
            settings: serde_json::json!({"sounds": 14, "future": true}),
            english: false,
            sounds: vec![Sound { category: "cani".into(), kinds: vec![(0.0, "Beagle".into())], files: vec!["1.ogg".into()], played: vec![(0.0, 0)], ..Default::default() }],
            steps: vec![Step { at: 2.0, phase: "selective".into(), sound: Some(0), say: "name".into() }],
            events: vec![Change { at: 5.0, time: 9, what: "volume".into(), value: Some(80.0) }],
        };
        let a = s("a", "2026-12-24T00:30:00", 300.0);
        save(&v, &pk, "pc-a", &a).unwrap();
        save(&v, &pk, "pc-a", &Session { seconds: 600.0, ..a.clone() }).unwrap();
        save(&v, &pk, "pc-a", &s("b", "2026-12-24T21:00:00", 120.0)).unwrap();
        save(&v, &pk, "pc-b", &s("c", "2026-12-26T10:00:00", 60.0)).unwrap();
        let all = load(&v, &sk).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], Session { seconds: 600.0, ..a.clone() }, "si riscrive, e si rilegge uguale");
        let m = metrics(&all, "2026-12-27".parse().unwrap());
        assert_eq!(m[0].days.iter().map(|(d, v)| (d.to_string(), *v)).collect::<Vec<_>>(), [("2026-12-24".to_string(), 12.0), ("2026-12-25".into(), 0.0), ("2026-12-26".into(), 1.0), ("2026-12-27".into(), 0.0)]);
        assert!(save(&v, &pk, "pc-a", &Session { format: 2, ..a }).is_err());
    }
}
