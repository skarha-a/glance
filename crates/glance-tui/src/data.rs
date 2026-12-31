//! Lettura dei dati in un thread a parte: l'interfaccia non aspetta mai il disco né Argon2.

use glance_core::tf;
use crate::keys;
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use glance_data::{Metric, charts, custom::Def, events, quest};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct Snap {
    pub today: NaiveDate,
    /// Metriche con dati (le personali anche vuote), cibi in fondo.
    pub metrics: Vec<Metric>,
    pub defs: Vec<Def>,
    pub events: Vec<events::Stored>,
    /// Grafici condivisi con il telefono, se l'opzione è accesa nell'app.
    pub charts: Option<charts::Doc>,
    /// Main Quest (vuota se non c'è ancora); `None` a vault chiuso o se non si è potuta leggere: allora non si scrive.
    pub quest: Option<quest::Quest>,
    /// Impronta dei suoi file, presa prima di leggerli.
    pub quest_stamp: Vec<(String, u64, std::time::SystemTime)>,
    pub errors: Vec<String>,
}

pub enum Req {
    /// Apre il vault con la password; se riesce rilegge anche i dati.
    Unlock(String, u64),
    Load(u64),
    /// Chiude il vault (e dimentica la chiave nel portachiavi), poi rilegge le sorgenti non cifrate.
    Lock(u64),
}

pub enum Msg {
    /// Vault aperto; con un avviso se la chiave non si è potuta ricordare.
    Unlocked(PublicKey, Option<String>),
    LockFailed(String),
    WrongPassword(String),
    /// Dati letti, con il numero della richiesta: l'interfaccia scarta quelli superati.
    Data(u64, Box<Snap>),
}

pub fn load(base: &Path, sk: Option<&SecretKey>, today: NaiveDate) -> Snap {
    let ds = glance_data::load_all(base, sk, today);
    let mut errors = ds.errors;
    let mut metrics = ds.metrics;
    // Un cibo assente in un giorno con pasti registrati vuol dire zero grammi.
    let logged: Vec<NaiveDate> = metrics.iter().find(|m| m.id == "mf.kcal").map(|m| m.days.keys().copied().collect()).unwrap_or_default();
    for mut f in ds.foods {
        if let Some(first) = f.days.keys().next().copied() {
            for d in logged.iter().filter(|d| **d >= first) {
                f.days.entry(*d).or_insert(0.0);
            }
        }
        metrics.push(f);
    }
    let events = sk
        .map(|sk| events::load(&Vault::new(base.join("glance")), sk))
        .transpose()
        .unwrap_or_else(|e| {
            errors.push(tf!("Diario: {e:#}", "Diary: {e:#}"));
            None
        })
        .unwrap_or_default();
    let charts = sk.and_then(|sk| charts::load(&Vault::new(base.join("glance")), sk).unwrap_or_else(|e| {
        errors.push(tf!("Grafici: {e:#}", "Graphs: {e:#}"));
        None
    }));
    let quest_stamp = quest::stamp(&Vault::new(base.join("glance"))).unwrap_or_default();
    let quest = sk.and_then(|sk| match quest::load(&Vault::new(base.join("glance")), sk) {
        Ok(q) => Some(q.unwrap_or_else(quest::Quest::new)),
        Err(e) => {
            errors.push(format!("Main Quest: {e:#}"));
            None
        }
    });
    Snap { quest, quest_stamp, today, metrics, defs: ds.custom, events, charts: charts.filter(|c| c.on && !c.charts.is_empty()), errors }
}

/// `sk`: chiave già nota (vault aperto prima). `remember`: tiene la chiave nel portachiavi del kernel.
pub fn spawn(base: PathBuf, mut sk: Option<SecretKey>, remember: bool) -> (Sender<Req>, Receiver<Msg>) {
    let (tx, rx) = channel::<Req>();
    let (out, msgs) = channel();
    std::thread::spawn(move || {
        while let Ok(req) = rx.recv() {
            let n = match req {
                Req::Load(n) => n,
                Req::Lock(n) => {
                    if remember && let Some(Err(e)) = sk.as_ref().map(|k| keys::forget(&k.public())) {
                        let _ = out.send(Msg::LockFailed(format!("{e:#}")));
                    }
                    sk = None;
                    n
                }
                Req::Unlock(pw, n) => match Vault::new(base.join("glance")).unlock(&pw) {
                    Ok(k) => {
                        let warn = remember.then(|| keys::remember(&k).err()).flatten().map(|e| format!("{e:#}"));
                        let _ = out.send(Msg::Unlocked(k.public(), warn));
                        sk = Some(k);
                        n
                    }
                    Err(e) => {
                        let _ = out.send(Msg::WrongPassword(format!("{e:#}")));
                        continue;
                    }
                },
            };
            let snap = load(&base, sk.as_ref(), glance_data::today());
            if out.send(Msg::Data(n, Box::new(snap))).is_err() {
                return;
            }
        }
    });
    (tx, msgs)
}
