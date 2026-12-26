//! `~/.config/glance/tracker.toml`: locale, mai sincronizzato.

use anyhow::{Context, Result, bail};
use glance_core::PublicKey;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Config {
    /// Cartella sincronizzata con Syncthing.
    pub root: PathBuf,
    /// Nome di questo dispositivo nella cartella `data/` (casuale, creato da `init`).
    pub device: String,
    /// Chiave pubblica del vault, fissata qui: se il file nella cartella sincronizzata
    /// cambiasse, il tracker continua a usare questa e lo segnala.
    pub public_key: String,
    /// Secondi senza input dopo cui si considera inattivo.
    #[serde(default = "default_idle")]
    pub idle_seconds: u32,
    /// Salva il titolo delle finestre (cifrato). Utile per distinguere, nel browser,
    /// YouTube da studio. I titoli delle finestre anonime non si salvano mai.
    #[serde(default = "yes")]
    pub record_titles: bool,
    /// App di cui non salvare mai il titolo (desktop file o classe), es. il gestore password.
    #[serde(default)]
    pub hide_titles_for: Vec<String>,
}

fn default_idle() -> u32 {
    180
}
fn yes() -> bool {
    true
}

pub fn path() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(std::env::var_os("HOME").context("HOME non impostata")?).join(".config"),
    };
    Ok(base.join("glance").join("tracker.toml"))
}

/// Lingua scelta nella dashboard (`dashboard.toml`); vuota = quella del sistema.
pub fn language() -> String {
    #[derive(Deserialize)]
    struct Dashboard {
        #[serde(default)]
        language: String,
    }
    let read = || toml::from_str::<Dashboard>(&std::fs::read_to_string(path().ok()?.with_file_name("dashboard.toml")).ok()?).ok();
    read().map_or(String::new(), |d| d.language)
}

impl Config {
    pub fn load() -> Result<Self> {
        let p = path()?;
        let s = std::fs::read_to_string(&p)
            .with_context(|| glance_core::tf!("{} non trovato: esegui prima `glance-tracker init`", "{} not found: run `glance-tracker init` first", p.display()))?;
        let c: Config = toml::from_str(&s).with_context(|| format!("{} non valido", p.display()))?;
        if !glance_core::vault::valid_name(&c.device) {
            bail!("nome dispositivo non valido: {}", c.device);
        }
        c.public_key()?;
        Ok(c)
    }

    pub fn save(&self) -> Result<()> {
        let p = path()?;
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(&p, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn public_key(&self) -> Result<PublicKey> {
        PublicKey::from_hex(&self.public_key)
    }

    /// Titolo da salvare (vuoto se non va salvato).
    pub fn filter_title(&self, app: &str, title: &str) -> String {
        if !self.record_titles || self.hide_titles_for.iter().any(|a| a.eq_ignore_ascii_case(app)) {
            return String::new();
        }
        let low = title.to_lowercase();
        const PRIVATE: [&str; 4] = ["navigazione anonima", "private browsing", "incognito", "navigazione privata"];
        if PRIVATE.iter().any(|p| low.contains(p)) {
            return String::new();
        }
        title.chars().take(300).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config {
            root: "/x".into(),
            device: "pc-1".into(),
            public_key: "00".repeat(32),
            idle_seconds: 180,
            record_titles: true,
            hide_titles_for: vec!["org.keepassxc.KeePassXC".into()],
        }
    }

    #[test]
    fn titoli() {
        let c = cfg();
        assert_eq!(c.filter_title("firefox", "YouTube — Mozilla Firefox"), "YouTube — Mozilla Firefox");
        assert_eq!(c.filter_title("firefox", "Pagina — Navigazione anonima di Mozilla Firefox"), "");
        assert_eq!(c.filter_title("org.keepassxc.keepassxc", "banca"), "");
        assert_eq!(c.filter_title("x", &"a".repeat(1000)).len(), 300);
        let mut c = cfg();
        c.record_titles = false;
        assert_eq!(c.filter_title("firefox", "x"), "");
    }

    #[test]
    fn valori_predefiniti() {
        let c: Config = toml::from_str("root='/r'\ndevice='pc-a'\npublic_key='ab'").unwrap();
        assert_eq!(c.idle_seconds, 180);
        assert!(c.record_titles);
    }
}
