//! Preferenze della dashboard (`~/.config/glance/dashboard.toml`, solo locali) e collegamento al
//! vault, letto dalla configurazione del tracker (`tracker.toml`). Nessun valore dell'utente qui dentro:
//! solo id di metriche e scelte dell'interfaccia.

use crate::esercizi::Pick;
use glance_att::calma;
use glance_data::charts::Chart;
use glance_core::{t, tf};
use crate::series::Period;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// Lingua: "it", "en" o vuota (quella del sistema).
    pub language: String,
    pub period: Period,
    /// Riquadri della scheda Oggi (id delle metriche, in ordine).
    pub favorites: Vec<String>,
    /// Metriche nel grafico quando non c'è nessun riquadro.
    pub chart: Vec<String>,
    /// Categorie chiuse nell'elenco dei grafici.
    pub closed: Vec<String>,
    /// Attention training.
    pub att: crate::att::Settings,
    /// Respiro lento e meditazione.
    pub breath: calma::Settings,
    pub meditation: calma::Settings,
    /// Grafici fatti qui quando non sono condivisi col telefono.
    pub charts: Vec<Chart>,
    /// Nomi dati ai riquadri delle metriche preferite.
    pub names: BTreeMap<String, String>,
    /// Riquadri a cui si sono aggiunte altre metriche: preferita → tutte le sue.
    pub tiles: BTreeMap<String, Vec<String>>,
}

impl Prefs {
    /// Impostazioni di questo esercizio; `None` per l'attention training, che ha le sue.
    pub fn calm(&self, p: Pick) -> Option<&calma::Settings> {
        match p { Pick::Att => None, Pick::Breath => Some(&self.breath), Pick::Meditation => Some(&self.meditation) }
    }

    pub fn calm_mut(&mut self, p: Pick) -> Option<&mut calma::Settings> {
        match p { Pick::Att => None, Pick::Breath => Some(&mut self.breath), Pick::Meditation => Some(&mut self.meditation) }
    }
}

impl Default for Prefs {
    fn default() -> Self {
        let v = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
        Self {
            language: String::new(),
            period: Period::M,
            favorites: v(&["anki.minutes", "anki.reviews", "custom.clarity", "gb.sleep", "gb.hrv", "mf.caffeine", "pc.good", "pc.bad", "phone.unlocks"]),
            chart: v(&["anki.minutes"]),
            closed: v(&["Cibi"]),
            att: Default::default(),
            breath: calma::Settings::new(calma::Exercise::Breath),
            meditation: calma::Settings::new(calma::Exercise::Meditation),
            charts: vec![],
            names: BTreeMap::new(),
            tiles: BTreeMap::new(),
        }
    }
}

/// Quello che serve della configurazione del tracker.
#[derive(Deserialize, Debug, Clone)]
pub struct Tracker {
    pub root: PathBuf,
    pub device: String,
    pub public_key: String,
}

fn dir() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(std::env::var_os("HOME").context(t!("HOME non impostata", "HOME is not set"))?).join(".config"),
    };
    Ok(base.join("glance"))
}

/// `Ok(None)` se il tracker non è configurato.
pub fn tracker() -> Result<Option<Tracker>> {
    let p = dir()?.join("tracker.toml");
    match std::fs::read_to_string(&p) {
        Ok(s) => Ok(Some(toml::from_str(&s).with_context(|| tf!("{} non valido", "{} is not valid", p.display()))?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| p.display().to_string()),
    }
}

impl Prefs {
    pub fn load() -> Result<Self> {
        let p = dir()?.join("dashboard.toml");
        match std::fs::read_to_string(&p) {
            Ok(s) => {
                let mut c: Self = toml::from_str(&s).with_context(|| tf!("{} non valido", "{} is not valid", p.display()))?;
                c.att.clamp();
                Ok(c)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| p.display().to_string()),
        }
    }

    pub fn save(&self) -> Result<()> {
        let d = dir()?;
        std::fs::create_dir_all(&d)?;
        glance_core::vault::write_atomic(&d.join("dashboard.toml"), toml::to_string_pretty(self)?.as_bytes())
    }
}
