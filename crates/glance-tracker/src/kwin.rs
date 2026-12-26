//! D-Bus di sessione: riceve la finestra attiva dallo script KWin e legge il blocco schermo.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zbus::blocking::{Connection, Proxy, connection};
use zbus::interface;

pub const BUS_NAME: &str = "org.glance.Tracker";
const OBJ_PATH: &str = "/org/glance/Tracker";
const PLUGIN: &str = "glance-tracker";
const SCRIPT: &str = include_str!("../kwin/glance-tracker.js");

pub type WindowCallback = Arc<dyn Fn(String, String) + Send + Sync>;

struct Service {
    on_window: WindowCallback,
}

#[interface(name = "org.glance.Tracker")]
impl Service {
    /// Chiamato dallo script KWin a ogni cambio di finestra attiva o di titolo.
    fn active_window(&self, app: String, title: String) {
        (self.on_window)(app, title);
    }
}

pub struct Session {
    conn: Connection,
    script_path: PathBuf,
}

impl Session {
    /// Prende il nome `org.glance.Tracker`: fallisce se un altro tracker è già attivo.
    pub fn connect(on_window: WindowCallback) -> Result<Self> {
        let conn = connection::Builder::session()?
            .name(BUS_NAME)?
            .serve_at(OBJ_PATH, Service { on_window })?
            .build()
            .context("D-Bus: impossibile prendere il nome org.glance.Tracker (tracker già avviato?)")?;
        let script_path = script_dir()?.join("kwin-tracker.js");
        Ok(Self { conn, script_path })
    }

    fn scripting(&self) -> Result<Proxy<'_>> {
        Ok(Proxy::new(&self.conn, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")?)
    }

    /// (Ri)carica lo script KWin. Appena parte invia la finestra attiva.
    pub fn load_script(&self) -> Result<()> {
        write_if_changed(&self.script_path, SCRIPT)?;
        let s = self.scripting()?;
        let loaded: bool = s.call("isScriptLoaded", &(PLUGIN,))?;
        if loaded {
            let _: bool = s.call("unloadScript", &(PLUGIN,))?;
        }
        let path = self.script_path.to_string_lossy().into_owned();
        let id: i32 = s.call("loadScript", &(path, PLUGIN)).context("KWin: loadScript")?;
        if id < 0 {
            anyhow::bail!("KWin ha rifiutato lo script ({id})");
        }
        let script = Proxy::new(&self.conn, "org.kde.KWin", format!("/Scripting/Script{id}"), "org.kde.kwin.Script")?;
        let _: () = script.call("run", &()).context("KWin: avvio dello script")?;
        Ok(())
    }

    pub fn script_loaded(&self) -> Result<bool> {
        Ok(self.scripting()?.call("isScriptLoaded", &(PLUGIN,))?)
    }

    pub fn unload_script(&self) {
        if let Ok(s) = self.scripting() {
            let _: Result<bool, _> = s.call("unloadScript", &(PLUGIN,));
        }
    }

    pub fn screen_locked(&self) -> Result<bool> {
        let p = Proxy::new(&self.conn, "org.freedesktop.ScreenSaver", "/ScreenSaver", "org.freedesktop.ScreenSaver")?;
        Ok(p.call("GetActive", &())?)
    }
}

fn script_dir() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(std::env::var_os("HOME").context("HOME non impostata")?).join(".local/share"),
    };
    let d = base.join("glance");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn write_if_changed(p: &Path, content: &str) -> Result<()> {
    if std::fs::read_to_string(p).ok().as_deref() != Some(content) {
        std::fs::write(p, content).with_context(|| format!("scrittura di {}", p.display()))?;
    }
    Ok(())
}
