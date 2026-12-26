//! Eventi annotati a mano ("bannato da Vinted sull'account principale"), con l'emozione
//! dalla ruota delle emozioni a tre anelli. Un file cifrato per evento:
//! `data/<dispositivo>/events/<id>.glc`, così modifica e cancellazione toccano un solo file.

use anyhow::{Result, bail};
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault, vault::valid_name};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "events";

/// Un'emozione dell'evento: percorso nella ruota e intensità di quel livello
/// ("sad" → intensità di Triste, "sad/despair" → intensità di Disperato).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EmotionEntry {
    pub path: String,
    /// 1–10; assente = non indicata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<u8>,
}

impl EmotionEntry {
    fn validate(&self) -> Result<()> {
        let parts: Vec<&str> = self.path.split('/').collect();
        if self.path.is_empty() || parts.len() > 3 || !parts.iter().all(|p| valid_name(p)) {
            bail!("emozione non valida: {}", self.path);
        }
        if self.intensity.is_some_and(|i| !(1..=10).contains(&i)) {
            bail!("intensità fuori scala (1–10)");
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Event {
    pub id: String,
    pub date: NaiveDate,
    /// "HH:MM" se si conosce l'ora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    pub text: String,
    /// Commento libero: le cose dette a parole (diario).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Emozioni dell'evento (una o più).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emotions: Vec<EmotionEntry>,
    /// Formato precedente (una sola emozione): letto e convertito in `emotions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emotion: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<u8>,
    /// Momento della registrazione (secondi Unix).
    pub created: i64,
}

#[derive(Serialize, Debug)]
pub struct Stored {
    /// Percorso relativo nel vault (serve per eliminarlo).
    pub rel: String,
    pub device: String,
    #[serde(flatten)]
    pub event: Event,
}

impl Event {
    /// Porta il formato precedente (`emotion` + `intensity`) in `emotions`.
    pub fn normalized(mut self) -> Self {
        if let Some(path) = self.emotion.take() && self.emotions.is_empty() {
            self.emotions.push(EmotionEntry { path, intensity: self.intensity });
        }
        self.intensity = None;
        self
    }
}

pub fn save(vault: &Vault, pk: &PublicKey, device: &str, ev: &Event) -> Result<String> {
    if ev.text.trim().is_empty() {
        bail!("testo vuoto");
    }
    let ev = ev.clone().normalized();
    for e in &ev.emotions {
        e.validate()?;
    }
    let rel = Vault::rel_path(device, SOURCE, &ev.id)?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(&ev)?)?;
    Ok(rel)
}

/// Tutti gli eventi di tutti i dispositivi, dal più recente.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<Vec<Stored>> {
    let rels: Vec<(String, String)> = vault.list()?.into_iter().filter_map(|r| crate::device_of(&r, SOURCE).map(|d| (r, d))).collect();
    let events = crate::par_map(&rels, |(rel, _)| crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<Event>(&p).ok()));
    let mut out = Vec::new();
    for ((rel, device), event) in rels.into_iter().zip(events) {
        let Some(event) = event else { continue };
        out.push(Stored { rel, device, event: event.normalized() });
    }
    out.sort_by(|a, b| (b.event.date, &b.event.time, b.event.created).cmp(&(a.event.date, &a.event.time, a.event.created)));
    Ok(out)
}

/// Elimina un evento. Accetta solo percorsi di eventi (`data/<dev>/events/<id>.glc`).
pub fn delete(vault: &Vault, rel: &str) -> Result<()> {
    if crate::device_of(rel, SOURCE).is_none() {
        bail!("non è un evento: {rel}");
    }
    std::fs::remove_file(vault.root.join(rel))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_leggi_elimina() {
        let (_d, v, pk, sk) = crate::test_vault();
        let ev = |id: &str, date: &str, emo: Option<&str>| Event {
            id: id.into(),
            date: date.parse().unwrap(),
            time: None,
            text: "bannato da Vinted".into(),
            note: "mi sono sentito preso in giro".into(),
            emotions: emo.map(|p| vec![EmotionEntry { path: p.into(), intensity: Some(7) }]).unwrap_or_default(),
            emotion: None,
            intensity: None,
            created: 1,
        };
        let r1 = save(&v, &pk, "tel-abc", &ev("a1", "2026-11-12", Some("angry/let_down/betrayed"))).unwrap();
        save(&v, &pk, "tel-abc", &ev("a2", "2026-11-13", Some("sad"))).unwrap();
        assert!(save(&v, &pk, "tel-abc", &ev("a3", "2026-11-13", Some("../x"))).is_err());
        assert!(save(&v, &pk, "tel-abc", &Event { text: " ".into(), ..ev("a4", "2026-11-13", None) }).is_err());
        let bad = |i| Event { emotions: vec![EmotionEntry { path: "sad".into(), intensity: Some(i) }], ..ev("a5", "2026-11-13", None) };
        assert!(save(&v, &pk, "tel-abc", &bad(11)).is_err());
        assert!(save(&v, &pk, "tel-abc", &bad(0)).is_err());
        // Più emozioni, ognuna con la sua intensità.
        let multi = Event {
            emotions: vec![
                EmotionEntry { path: "sad/despair".into(), intensity: Some(8) },
                EmotionEntry { path: "angry".into(), intensity: None },
            ],
            ..ev("a7", "2026-11-01", None)
        };
        save(&v, &pk, "tel-abc", &multi).unwrap();
        let all = load(&v, &sk).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].event.id, "a2", "più recente prima");
        assert_eq!(all[1].device, "tel-abc");
        assert_eq!(all[1].event.emotions[0].intensity, Some(7));
        assert_eq!(all[2].event.emotions.len(), 2);
        assert_eq!(all[0].event.note, "mi sono sentito preso in giro");
        assert!(delete(&v, "glance-vault.json").is_err());
        assert!(delete(&v, "data/tel-abc/pc-activity/x.glc").is_err());
        delete(&v, &r1).unwrap();
        assert_eq!(load(&v, &sk).unwrap().len(), 2);
    }

    #[test]
    fn formato_precedente_convertito() {
        let old: Event = serde_json::from_str(r#"{"id":"x","date":"2026-11-13","text":"t","emotion":"happy/proud","intensity":6,"created":1}"#).unwrap();
        let n = old.normalized();
        assert_eq!(n.emotions, vec![EmotionEntry { path: "happy/proud".into(), intensity: Some(6) }]);
        assert!(n.emotion.is_none() && n.intensity.is_none());
    }
}
