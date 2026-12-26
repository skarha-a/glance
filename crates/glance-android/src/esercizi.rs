//! Attention training nell'app: la sessione vive qui (una sola per volta), l'app chiede i campioni da suonare
//! ([`leggi`]) e lo stato da mostrare ([`stato`]).

use crate::esito;
use anyhow::{Result, bail};
use glance_att::att::{self, Category, Phase, Plan, Settings};
use glance_att::audio::{Mix, Shared};
use glance_att::calma::{self, Exercise};
use glance_att::cuore::{Guide, Heart};
use glance_att::nomi;
use glance_att::registro::{Log, Sink};
use glance_att::sessione;
use glance_att::spazio::Place;
use glance_core::{Vault, lang, t};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard};

struct Corso {
    shared: Arc<Shared>,
    seconds: f64,
    log: Option<Log>,
    cosa: Cosa,
}

enum Cosa {
    Att {
        plan: Plan,
        cats: Vec<Category>,
        places: Vec<Place>,
        english: bool,
        /// Solo l'ascolto di una categoria.
        prova: bool,
    },
    Calma(Exercise, Arc<Guide>),
}

impl Cosa {
    fn durata(&self) -> f64 {
        match self {
            Cosa::Att { plan, .. } => plan.seconds,
            Cosa::Calma(..) => 0.0,
        }
    }
}

/// Il mixer ha il suo lucchetto: chi suona non aspetta mai chi disegna.
static MIX: Mutex<Option<Mix>> = Mutex::new(None);
static CORSO: Mutex<Option<Corso>> = Mutex::new(None);

fn prendi<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ultimo elenco letto e la sua cartella: sono migliaia di file, all'avvio di una sessione non si rileggono.
static ELENCO: Mutex<Option<(PathBuf, Vec<Category>)>> = Mutex::new(None);

fn categorie(root: &str) -> Vec<Category> {
    let Some(d) = att::sounds_dir(Path::new(root)) else { return vec![] };
    let v = att::categories(&d);
    *prendi(&ELENCO) = Some((d, v.clone()));
    v
}

/// L'ultimo elenco letto, se è di questa cartella; se no si legge.
fn noto(root: &str, dir: &Path) -> Vec<Category> {
    let v = prendi(&ELENCO).as_ref().filter(|(d, v)| d == dir && !v.is_empty()).map(|x| x.1.clone());
    v.unwrap_or_else(|| categorie(root))
}

/// Categorie di suoni: `[{id, it, en, kinds, low, high}]` (`low`–`high` = altezze possibili, in gradi).
pub fn suoni(root: &str) -> String {
    let v: Vec<_> = categorie(root)
        .iter()
        .map(|c| {
            let h = c.heights();
            let nome = |en| lang::with(en, || nomi::category(&c.id));
            json!({ "id": c.id, "it": nome(false), "en": nome(true), "kinds": c.kinds.len(), "low": h.0, "high": h.1 })
        })
        .collect();
    json!(v).to_string()
}

/// Impostazioni dentro i limiti e complete; un JSON vuoto o rovinato dà quelle di partenza (in cuffia).
pub fn impostazioni(j: &str) -> String {
    let mut s = serde_json::from_str::<Settings>(j).unwrap_or_else(|_| Settings { listen: glance_att::spazio::Listen::Cuffie, sounds: 7, ..Default::default() });
    s.clamp();
    serde_json::to_string(&s).unwrap_or_default()
}

/// Prepara una sessione (o, con `solo`, l'ascolto di una categoria) e la mette al posto di quella di prima. Ci mette
/// un attimo. `lingua`: quella dell'app, "it" o "en".
pub fn avvia(root: &str, device: &str, settings: &str, solo: &str, lingua: &str) -> String {
    ferma();
    lang::with(lingua == "en", || {
        esito((|| -> Result<()> {
            let mut s: Settings = serde_json::from_str(settings)?;
            s.clamp();
            let Some(dir) = att::sounds_dir(Path::new(root)) else { bail!(t!("mancano i suoni", "the sounds are missing")) };
            let all = noto(root, &dir);
            let only = (!solo.is_empty()).then(|| all.iter().position(|c| c.id == solo));
            if only == Some(None) {
                bail!(t!("categoria inesistente", "no such category"));
            }
            let sink = Vault::new(root).public_key().ok().map(|pk| Sink { root: root.into(), device: device.into(), public_key: pk.to_hex() });
            let r = sessione::build(&dir, &all, &s, only.flatten(), sink)?;
            r.shared.set_volume(s.volume);
            let cosa = Cosa::Att { cats: r.cats, places: r.places, english: r.english, prova: only.is_some(), plan: r.plan };
            *prendi(&CORSO) = Some(Corso { shared: r.shared, seconds: cosa.durata(), log: r.log, cosa });
            *prendi(&MIX) = Some(r.mix);
            Ok(())
        })())
    })
}

/// Come [`impostazioni`], per respiro e meditazione (`quale`: "breath" o "meditation").
pub fn calma_impostazioni(quale: &str, j: &str) -> String {
    let e = if quale == Exercise::Meditation.id() { Exercise::Meditation } else { Exercise::Breath };
    let mut s = serde_json::from_str(j).unwrap_or_else(|_| calma::Settings::new(e));
    s.exercise = e;
    s.clamp();
    serde_json::to_string(&s).unwrap_or_default()
}

/// Come [`avvia`], per respiro e meditazione.
pub fn calma_avvia(root: &str, device: &str, settings: &str, lingua: &str) -> String {
    ferma();
    lang::with(lingua == "en", || {
        esito((|| -> Result<()> {
            let s: calma::Settings = serde_json::from_str(settings)?;
            let Some(dir) = att::sounds_dir(Path::new(root)) else { bail!(t!("mancano i suoni", "the sounds are missing")) };
            let sink = Vault::new(root).public_key().ok().map(|pk| Sink { root: root.into(), device: device.into(), public_key: pk.to_hex() });
            // L'elenco dei suoni serve solo per il sottofondo.
            let all = if s.background.is_empty() { vec![] } else { noto(root, &dir) };
            let r = calma::build(&dir, &all, &s, sink)?;
            *prendi(&CORSO) = Some(Corso { shared: r.shared, seconds: r.seconds, log: Some(r.log), cosa: Cosa::Calma(s.exercise, r.guide) });
            *prendi(&MIX) = Some(r.mix);
            Ok(())
        })())
    })
}

/// I respiri della sessione in corso, `[[inizio, inspirazione, espirazione], …]` in secondi: per il cerchio e la vibrazione.
pub fn respiri() -> String {
    let g = prendi(&CORSO);
    let v: Vec<[f64; 3]> = match g.as_ref().map(|c| &c.cosa) {
        Some(Cosa::Calma(_, g)) => g.breaths().iter().map(|b| [b.at, b.inhale, b.exhale]).collect(),
        _ => vec![],
    };
    json!(v).to_string()
}

fn guida() -> Option<Arc<Guide>> {
    match &prendi(&CORSO).as_ref()?.cosa {
        Cosa::Calma(_, g) => Some(g.clone()),
        _ => None,
    }
}

/// Un battito dal sensore: secondo della sessione, ms dal precedente, e se è un intervallo misurato o viene dai battiti al minuto.
pub fn battito(at: f64, rr: f64, exact: bool) {
    if let Some(g) = guida() {
        g.beat(at, rr, exact);
    }
}

/// Com'è andata con il battito: `{waves: [[ritmo, onda]], best}`; "" se non ne sono arrivati.
pub fn cuore_esito() -> String {
    guida().and_then(|g| g.log(secondi())).map_or(String::new(), |l| json!({ "waves": l.waves, "best": l.best }).to_string())
}

/// Indirizzo del bracciale Garmin, dal database esportato da Gadgetbridge; "" se non c'è.
pub fn cuore_indirizzo(base: &str) -> String {
    glance_data::gadgetbridge::garmin_address(&Path::new(base).join("gadgetbridge/Gadgetbridge.db")).unwrap_or_default()
}

/// Secondi di sessione già dati a chi suona.
pub fn secondi() -> f64 {
    prendi(&CORSO).as_ref().map_or(0.0, |c| c.shared.seconds())
}

/// Riempie `out` (sinistro e destro alternati, 48 kHz); torna quanti campioni ha scritto, 0 = finito o niente in corso.
pub fn leggi(out: &mut [f32]) -> usize {
    let mut g = prendi(&MIX);
    let Some(m) = g.as_mut() else { return 0 };
    let mut n = 0;
    for (o, v) in out.iter_mut().zip(m) {
        *o = v;
        n += 1;
    }
    n
}

/// Cosa si sente ora: `{on:false}` o `{on, preview, done, paused, seconds, total, phase, say, target, sounds:[{id, name,
/// kind, az, el}], error}`. Ogni tanto scrive anche il diario.
pub fn stato() -> String {
    let mut g = prendi(&CORSO);
    let Some(c) = g.as_mut() else { return r#"{"on":false}"#.into() };
    let error = c.log.as_mut().and_then(|l| l.tick().err()).map(|e| format!("{e:#}"));
    let now = c.shared.seconds();
    let (plan, cats, places, english, prova) = match &c.cosa {
        Cosa::Att { plan, cats, places, english, prova } => (plan, cats, places, *english, *prova),
        Cosa::Calma(e, g) => {
            let (bpm, wave) = g.now(now);
            let beats = if g.mode == Heart::Off { vec![] } else { g.recent(now, 60.0) };
            return json!({
                "on": true, "exercise": e.id(), "preview": false, "done": c.shared.done(), "paused": c.shared.paused.load(Relaxed),
                "seconds": now, "total": c.seconds, "phase": "", "target": null, "sounds": [], "error": error,
                "breaths": g.version(), "heart": (g.mode != Heart::Off).then(|| json!({ "bpm": bpm, "wave": wave.map(|w| w.bpm), "sync": wave.map(|w| w.sync), "beats": beats })),
            })
            .to_string();
        }
    };
    let step = plan.steps.iter().rev().find(|s| s.at <= now);
    let phase = match step.map(|s| s.phase) {
        Some(Phase::Switching) => "switching",
        Some(Phase::Divided) => "divided",
        _ => "selective",
    };
    let sounds: Vec<_> = lang::with(english, || {
        cats
            .iter()
            .zip(places)
            .enumerate()
            .map(|(i, (x, p))| json!({ "id": x.id, "name": nomi::category(&x.id), "kind": plan.kind(i, now).map_or("", |k| x.kinds[k].shown()), "az": p.az, "el": p.el }))
            .collect()
    });
    json!({
        "on": true, "exercise": "att", "preview": prova, "done": c.shared.done(), "paused": c.shared.paused.load(Relaxed), "seconds": now, "total": c.seconds,
        "phase": phase, "target": step.and_then(|s| s.target), "sounds": sounds, "error": error,
    })
    .to_string()
}

pub fn pausa(si: bool) {
    if let Some(c) = prendi(&CORSO).as_mut()
        && c.shared.paused.swap(si, Relaxed) != si
        && let Some(l) = &mut c.log
    {
        l.note(if si { "pause" } else { "resume" }, None);
    }
}

pub fn volume(v: u32) {
    if let Some(c) = prendi(&CORSO).as_mut() {
        c.shared.set_volume(v.min(100));
        if let Some(l) = &mut c.log {
            l.note("volume", Some(v.min(100)));
        }
    }
}

/// Fine (o interruzione): silenzio e ultima scrittura del diario; un messaggio se non è riuscita.
pub fn ferma() -> String {
    prendi(&MIX).take();
    let c = prendi(&CORSO).take();
    esito(c.and_then(|c| c.log).map_or(Ok(()), |mut l| l.close().map(|_| ())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un'onda in WAV a 16 bit, senza dipendenze.
    fn wav(p: &Path, hz: f32) {
        let n = 48_000u32 * 3;
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + n * 2).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        b.extend([48_000u32, 96_000].iter().flat_map(|v| v.to_le_bytes()));
        b.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        b.extend(b"data");
        b.extend((n * 2).to_le_bytes());
        b.extend((0..n).flat_map(|i| (((i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * 9000.0) as i16).to_le_bytes()));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    /// Le prove usano la stessa sessione globale: una alla volta.
    static UNA: Mutex<()> = Mutex::new(());

    #[test]
    fn respiro_e_meditazione_dall_app() {
        let _g = prendi(&UNA);
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("glance");
        let r = root.to_str().unwrap();
        for f in ["respiro-inizio-1", "respiro-fine-1"] {
            wav(&root.join(format!("suoni/_voce/_calma/{f}.wav")), 300.0);
        }
        let v = Vault::new(&root);
        v.create("password1").unwrap();
        let s = calma_impostazioni("breath", "");
        assert!(calma_impostazioni("meditation", &s).contains("\"meditation\""));
        assert_eq!(calma_avvia(r, "tel-a", &s, "it"), "");
        let b: Vec<[f64; 3]> = serde_json::from_str(&respiri()).unwrap();
        assert!(b.len() > 55 && b[20][1] == 4.0);
        let mut buf = vec![0.0; 96_000];
        (0..15).for_each(|_| assert_eq!(leggi(&mut buf), 96_000));
        assert!((secondi() - 15.0).abs() < 0.1 && buf.iter().any(|v| v.abs() > 0.01));
        assert!(stato().contains("\"exercise\":\"breath\""));
        assert_eq!(cuore_esito(), "");
        battito(14.0, 900.0, true);
        assert!(cuore_esito().contains("waves"));
        assert_eq!(ferma(), "");
        assert_eq!((respiri().as_str(), secondi()), ("[]", 0.0));
        let all = glance_data::calm::load(&v, &v.unlock("password1").unwrap()).unwrap();
        assert_eq!((all.len(), all[0].exercise.as_str(), all[0].said.len()), (1, "breath", 1));
        assert_eq!(all[0].heart.as_ref().unwrap().beats, [(14.0, 900)]);
    }

    #[test]
    fn sessione_intera_dall_app() {
        let _g = prendi(&UNA);
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("glance");
        let r = root.to_str().unwrap();
        for (f, hz) in [("cani/Beagle/1.wav", 400.0), ("treno/1.wav", 900.0), ("_voce/treno.wav", 300.0), ("_voce/cani/Beagle.wav", 350.0), ("_voce/_alternanza.wav", 310.0), ("_voce/_divisa.wav", 320.0), ("_voce/_fine.wav", 330.0)] {
            wav(&root.join("suoni").join(f), hz);
        }
        let v = Vault::new(&root);
        let pk = v.create("password1").unwrap();
        let c: serde_json::Value = serde_json::from_str(&suoni(r)).unwrap();
        assert_eq!((c[0]["id"].as_str(), c[0]["en"].as_str(), c[0]["kinds"].as_u64()), (Some("cani"), Some("Dogs"), Some(1)));
        let s: serde_json::Value = serde_json::from_str(&impostazioni("")).unwrap();
        assert_eq!((s["listen"].as_str(), s["sounds"].as_u64()), (Some("cuffie"), Some(7)));
        assert_eq!(stato(), r#"{"on":false}"#);
        assert!(!avvia(r, "tel-a", &s.to_string(), "boh", "it").is_empty());
        assert_eq!(avvia(r, "tel-a", &s.to_string(), "", "it"), "");
        let mut buf = vec![0.0; 9600];
        for _ in 0..150 {
            assert_eq!(leggi(&mut buf), 9600);
        }
        assert!(buf.iter().any(|v| v.abs() > 0.01));
        let x: serde_json::Value = serde_json::from_str(&stato()).unwrap();
        assert_eq!((x["on"].as_bool(), x["seconds"].as_f64().map(f64::round), x["sounds"].as_array().map(Vec::len)), (Some(true), Some(15.0), Some(2)));
        assert!(x["target"].is_u64() && x["error"].is_null(), "{x}");
        pausa(true);
        pausa(true);
        pausa(false);
        assert_eq!(ferma(), "");
        assert_eq!((leggi(&mut buf), stato().as_str()), (0, r#"{"on":false}"#));
        let all = glance_data::att::load(&v, &v.unlock("password1").unwrap()).unwrap();
        assert_eq!((all.len(), all[0].end.as_str(), all[0].events.len()), (1, "stopped", 2));
        assert_eq!(all[0].settings["listen"], "cuffie");
        let _ = pk;
    }
}
