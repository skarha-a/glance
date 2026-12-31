//! Main Quest: l'obiettivo principale di una persona, come elenco di tappe (esami, livelli, traguardi…). Ogni dispositivo
//! scrive la sua copia intera, `data/<dispositivo>/quest/quest.glc`; vale la più recente, come per i grafici.

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "quest";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Quest {
    pub format: u32,
    /// Ultima modifica, millisecondi Unix.
    pub updated: i64,
    pub name: String,
    /// Unità del peso delle tappe (es. "CFU"); vuota = si contano le tappe.
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Step {
    /// Unico nella quest; in un file scritto a mano può mancare.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    /// Colonna in cui sta (es. "1° anno").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default)]
    pub done: bool,
    /// Fatta: il giorno in cui. Da fare: il giorno previsto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
    /// Voto o altro risultato, testo libero.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result: String,
}

fn one() -> f64 {
    1.0
}

impl Quest {
    pub fn new() -> Self {
        Self { format: 1, ..Default::default() }
    }

    /// Mai toccata: né nome né tappe.
    pub fn is_empty(&self) -> bool {
        self.name.is_empty() && self.steps.is_empty()
    }

    pub fn check(&self) -> Result<()> {
        if self.format != 1 {
            bail!("formato non supportato: {}", self.format);
        }
        let ok = |s: &str, max: usize| s.chars().count() <= max && !s.chars().any(char::is_control);
        if !ok(&self.name, 100) || !ok(&self.unit, 12) {
            bail!("nome o unità non validi");
        }
        for s in &self.steps {
            if s.name.trim().is_empty() || !ok(&s.name, 100) || !ok(&s.group, 40) || !ok(&s.result, 20) || !ok(&s.id, 40) {
                bail!("tappa non valida: {}", s.name);
            }
            if !(0.0..=1e6).contains(&s.weight) {
                bail!("peso non valido: {}", s.name);
            }
        }
        Ok(())
    }

    /// Id libero per una tappa nuova.
    pub fn free_id(&self) -> String {
        let max = self.steps.iter().filter_map(|s| s.id.strip_prefix('t')?.parse::<u32>().ok()).max().unwrap_or(0);
        format!("t{}", max.saturating_add(1))
    }

    /// Dà un id alle tappe che non ce l'hanno o che ne hanno uno ripetuto.
    pub fn fill_ids(&mut self) {
        for i in 0..self.steps.len() {
            let id = &self.steps[i].id;
            if id.is_empty() || self.steps[..i].iter().any(|s| s.id == *id) {
                self.steps[i].id = self.free_id();
            }
        }
    }

    /// Le colonne, nell'ordine in cui compaiono, con i posti delle loro tappe.
    pub fn groups(&self) -> Vec<(&str, Vec<usize>)> {
        let mut out: Vec<(&str, Vec<usize>)> = vec![];
        for (i, s) in self.steps.iter().enumerate() {
            match out.iter_mut().find(|g| g.0 == s.group) {
                Some(g) => g.1.push(i),
                None => out.push((&s.group, vec![i])),
            }
        }
        out
    }

    /// Media dei risultati numerici delle tappe fatte, pesata; `None` se non ce ne sono.
    pub fn average(&self) -> Option<f64> {
        let (sum, w) = self.steps.iter().filter(|s| s.done).filter_map(|s| Some((s.grade()?, s.weight))).fold((0.0, 0.0), |a, (g, w)| (a.0 + g * w, a.1 + w));
        (w > 0.0).then(|| sum / w)
    }
}

impl Step {
    /// Il risultato come numero: "28", "7,5", "30L", "30 e lode". Altro testo: `None`.
    pub fn grade(&self) -> Option<f64> {
        let s = self.result.trim().to_lowercase();
        let s = ["cum laude", "e lode", "l"].iter().find_map(|x| s.strip_suffix(x)).unwrap_or(&s);
        s.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
    }
}

/// (fatto, totale) in peso.
pub fn progress<'a>(steps: impl IntoIterator<Item = &'a Step>) -> (f64, f64) {
    steps.into_iter().fold((0.0, 0.0), |a, s| (a.0 + if s.done { s.weight } else { 0.0 }, a.1 + s.weight))
}

pub fn save(vault: &Vault, pk: &PublicKey, device: &str, q: &Quest) -> Result<()> {
    q.check()?;
    vault.write_sealed(pk, &Vault::rel_path(device, SOURCE, SOURCE)?, &serde_json::to_vec(q)?)
}

/// Impronta dei file della quest: se cambia, un altro dispositivo ha scritto.
pub fn stamp(vault: &Vault) -> Result<Vec<(String, u64, std::time::SystemTime)>> {
    let mut out: Vec<_> = vault.list()?.into_iter().filter(|r| crate::device_of(r, SOURCE).is_some())
        .filter_map(|r| crate::file_stamp(&vault.root.join(&r)).map(|(len, at)| (r, len, at))).collect();
    out.sort();
    Ok(out)
}

/// La versione più recente fra tutti i dispositivi; `None` se non c'è. Un file illeggibile è un errore: ignorarlo
/// farebbe ricomparire una versione vecchia, e la prima modifica cancellerebbe quella buona.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<Option<Quest>> {
    let mut rels: Vec<String> = vault.list()?.into_iter().filter(|r| crate::device_of(r, SOURCE).is_some()).collect();
    rels.sort();
    let mut best: Option<Quest> = None;
    for rel in rels {
        let q: Quest = serde_json::from_slice(&crate::read_cached(vault, sk, &rel)?).with_context(|| rel.clone())?;
        q.check().with_context(|| rel.clone())?;
        if best.as_ref().is_none_or(|b| q.updated >= b.updated) {
            best = Some(q);
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(group: &str, weight: f64, done: bool, result: &str) -> Step {
        Step { id: String::new(), name: "x".into(), group: group.into(), weight, done, date: None, result: result.into() }
    }

    #[test]
    fn vince_la_piu_recente() {
        let (_d, v, pk, sk) = crate::test_vault();
        assert_eq!(load(&v, &sk).unwrap(), None);
        let q = |updated, name: &str| Quest { updated, name: name.into(), steps: vec![step("a", 2.0, true, "28")], ..Quest::new() };
        save(&v, &pk, "tel-a", &q(9, "nuova")).unwrap();
        save(&v, &pk, "pc-a", &q(5, "vecchia")).unwrap();
        assert_eq!(load(&v, &sk).unwrap(), Some(q(9, "nuova")));
        assert!(save(&v, &pk, "pc-a", &Quest { format: 2, ..q(10, "x") }).is_err());
        // Un formato futuro si dichiara, non si ignora.
        v.write_sealed(&pk, &Vault::rel_path("pc-a", SOURCE, SOURCE).unwrap(), br#"{"format":2,"updated":10,"name":"x"}"#).unwrap();
        assert!(load(&v, &sk).is_err());
    }

    #[test]
    fn conti() {
        let mut q = Quest { steps: vec![step("a", 10.0, true, "28"), step("b", 5.0, true, "30L"), step("a", 3.0, true, "ok"), step("b", 2.0, false, "18")], ..Quest::new() };
        assert_eq!(progress(&q.steps), (18.0, 20.0));
        assert!((q.average().unwrap() - 430.0 / 15.0).abs() < 1e-9);
        assert_eq!(q.groups(), vec![("a", vec![0, 2]), ("b", vec![1, 3])]);
        q.steps[2].id = "t7".into();
        q.fill_ids();
        let ids: std::collections::BTreeSet<_> = q.steps.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), 4);
        for (r, g) in [("30 e lode", Some(30.0)), ("7,5", Some(7.5)), ("", None), ("idoneo", None), ("inf", None)] {
            assert_eq!(step("", 1.0, true, r).grade(), g, "{r}");
        }
    }
}
