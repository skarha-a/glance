//! Diario delle sessioni di attention training: impostazioni, suoni, cronologia e durata, cifrati nel vault
//! (`glance_data::att`). Si scrive dopo 10 secondi, poi ogni minuto e alla fine: anche a vault chiuso, perché per
//! scrivere basta la chiave pubblica. `glance sessions` lo rilegge.

use crate::att::{Category, Phase, Plan, Say, Settings};
use crate::audio::Shared;
use crate::cuore::Guide;
use crate::spazio::Place;
use anyhow::{Context, Result, bail};
use glance_core::{PublicKey, SecretKey, Vault, t, tf};
use glance_data::att::{self, Change, Session, Sound, Step};
use glance_data::calm;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Sotto questa durata una sessione è un avvio per sbaglio.
const LEAST: f64 = 10.0;
const EVERY: Duration = Duration::from_secs(60);

/// Dove si scrive: come i valori personali, la cartella del tracker.
#[derive(Clone)]
pub struct Sink {
    pub root: PathBuf,
    pub device: String,
    pub public_key: String,
}

impl Sink {
    fn save(&self, s: &Entry) -> Result<()> {
        let vault = Vault::new(&self.root);
        let pk: PublicKey = vault.public_key()?;
        if pk.to_hex() != self.public_key {
            bail!(t!("la chiave del vault non è quella configurata sul PC: non scrivo", "the vault key is not the one configured on this PC: not writing"));
        }
        match s {
            Entry::Att(s) => att::save(&vault, &pk, &self.device, s),
            Entry::Calm(s) => calm::save(&vault, &pk, &self.device, s),
        }
    }
}

/// Una sessione di uno dei due tipi, come si scrive.
#[derive(Clone)]
enum Entry {
    Att(Box<Session>),
    Calm(Box<calm::Session>),
}

pub struct Log {
    /// Quello che non cambia; il resto si aggiunge al momento di scrivere.
    base: Entry,
    plan: Vec<Step>,
    shared: Arc<Shared>,
    /// Battiti e respiri, per il respiro lento.
    guide: Option<Arc<Guide>>,
    sink: Option<Sink>,
    saved: Option<Instant>,
    job: Option<JoinHandle<Result<()>>>,
    closed: bool,
}

impl Log {
    pub fn new(plan: &Plan, cats: &[Category], places: &[Place], settings: &Settings, english: bool, shared: Arc<Shared>, sink: Option<Sink>) -> Self {
        let now = chrono::Local::now();
        let round = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
        let sounds = cats
            .iter()
            .zip(places)
            .enumerate()
            .map(|(i, (c, p))| Sound {
                category: c.id.clone(),
                az: round(p.az),
                el: round(p.el),
                level_db: shared.levels.get(i).copied().map_or(0.0, round),
                kinds: plan.turns.get(i).into_iter().flatten().map(|(at, k)| (*at, c.kinds[*k].name.clone())).collect(),
                ..Default::default()
            })
            .collect();
        let steps = plan
            .steps
            .iter()
            .map(|s| Step {
                at: (s.at * 10.0).round() / 10.0,
                phase: match s.phase { Phase::Selective => "selective", Phase::Switching => "switching", Phase::Divided => "divided" }.into(),
                sound: s.target,
                say: match s.say { Say::Name(_) => "name", Say::Intro => "intro", Say::Faster => "faster", Say::All => "all", Say::End => "end" }.into(),
            })
            .collect();
        let base = Session {
            format: 1,
            id: new_id(&now),
            start: now.timestamp(),
            utc_offset_min: now.offset().local_minus_utc() / 60,
            stop: 0,
            seconds: 0.0,
            planned_s: (plan.seconds * 10.0).round() / 10.0,
            end: "running".into(),
            settings: serde_json::to_value(settings).unwrap_or_default(),
            english,
            sounds,
            steps: vec![],
            events: vec![],
        };
        Self { base: Entry::Att(Box::new(base)), plan: steps, shared, guide: None, sink, saved: None, job: None, closed: false }
    }

    /// Respiro o meditazione; `said` = frasi e campane previste, in ordine.
    #[allow(clippy::too_many_arguments)]
    pub fn calm(exercise: &str, settings: serde_json::Value, planned: f64, said: Vec<(f64, String)>, english: bool, shared: Arc<Shared>, guide: Arc<Guide>, sink: Option<Sink>) -> Self {
        let now = chrono::Local::now();
        let base = calm::Session {
            format: 1,
            id: new_id(&now),
            exercise: exercise.into(),
            start: now.timestamp(),
            utc_offset_min: now.offset().local_minus_utc() / 60,
            stop: 0,
            seconds: 0.0,
            planned_s: (planned * 10.0).round() / 10.0,
            end: "running".into(),
            settings,
            english,
            said,
            events: vec![],
            heart: None,
        };
        Self { base: Entry::Calm(Box::new(base)), plan: vec![], shared, guide: Some(guide), sink, saved: None, job: None, closed: false }
    }

    pub fn note(&mut self, what: &str, value: Option<u32>) {
        let events = match &mut self.base {
            Entry::Att(s) => &mut s.events,
            Entry::Calm(s) => &mut s.events,
        };
        events.push(Change { at: (self.shared.seconds() * 10.0).round() / 10.0, time: chrono::Local::now().timestamp(), what: what.into(), value: value.map(f64::from) });
    }

    /// Com'è adesso.
    fn session(&self, end: &str) -> Entry {
        let t = self.shared.seconds();
        let mut s = match &self.base {
            Entry::Att(s) => s.clone(),
            Entry::Calm(s) => {
                let mut s = s.clone();
                s.stop = chrono::Local::now().timestamp();
                s.seconds = (t * 10.0).round() / 10.0;
                s.end = end.into();
                s.said.retain(|x| x.0 <= t);
                s.heart = self.guide.as_ref().and_then(|g| g.log(t));
                return Entry::Calm(s);
            }
        };
        s.stop = chrono::Local::now().timestamp();
        s.seconds = (t * 10.0).round() / 10.0;
        s.end = end.into();
        s.steps = self.plan.iter().filter(|x| x.at <= t).cloned().collect();
        for x in &mut s.sounds {
            x.kinds.retain(|k| k.0 <= t);
        }
        for (at, i, file) in self.shared.played() {
            let x = &mut s.sounds[i];
            let k = x.files.iter().position(|f| **f == *file).unwrap_or_else(|| {
                x.files.push(file.to_string());
                x.files.len() - 1
            });
            if x.played.last().is_none_or(|p| p.1 != k) {
                x.played.push(((at * 10.0).round() / 10.0, k));
            }
        }
        Entry::Att(s)
    }

    fn wait(&mut self) -> Result<()> {
        self.job.take().map_or(Ok(()), |j| j.join().unwrap_or_else(|_| bail!("scrittura interrotta")))
    }

    /// Da chiamare spesso: ogni tanto scrive, senza fermare lo schermo.
    pub fn tick(&mut self) -> Result<()> {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.wait()?;
        }
        if self.job.is_none() && self.shared.seconds() >= LEAST && self.saved.is_none_or(|t| t.elapsed() > EVERY)
            && let Some(sink) = self.sink.clone()
        {
            self.saved = Some(Instant::now());
            let s = self.session("running");
            self.job = Some(std::thread::spawn(move || sink.save(&s)));
        }
        Ok(())
    }

    /// Ultima scrittura. Vero se la sessione è stata registrata.
    pub fn close(&mut self) -> Result<bool> {
        if std::mem::replace(&mut self.closed, true) || self.shared.seconds() < LEAST {
            return Ok(false);
        }
        let _ = self.wait();
        let end = if self.shared.done() { "finished" } else { "stopped" };
        match &self.sink {
            Some(k) => k.save(&self.session(end)).map(|_| true),
            None => bail!(t!("manca il dispositivo: esegui `glance-tracker init`", "no device: run `glance-tracker init`")),
        }
    }
}

fn new_id(now: &chrono::DateTime<chrono::Local>) -> String {
    format!("{}-{:04x}", now.format("%Y%m%d-%H%M%S"), crate::att::Rng::random().next() & 0xffff)
}

/// Uscendo da glance a metà esercizio.
impl Drop for Log {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

// ---------------------------------------------------------------- `glance sessions`

/// Elenco delle sessioni, o tutto di una sola (1 = l'ultima).
pub fn print(vault: &Vault, sk: &SecretKey, which: Option<usize>) -> Result<()> {
    let all = att::load(vault, sk)?;
    let when = |s: &Session| s.local_start().map_or(String::new(), |d| d.format("%Y-%m-%d %H:%M").to_string());
    let Some(n) = which else {
        if all.is_empty() {
            println!("{}", t!("nessuna sessione registrata", "no sessions recorded"));
        }
        for (i, s) in all.iter().enumerate().skip(all.len().saturating_sub(20)) {
            println!("{:>4}  {}  {:>5.1}/{:.0} min  {:>2} {}  {}", all.len() - i, when(s), s.seconds / 60.0, s.planned_s / 60.0, s.sounds.len(), t!("suoni", "sounds"), ending(&s.end));
        }
        let calm = calm::load(vault, sk)?;
        if !calm.is_empty() {
            println!("\n{}", t!("RESPIRO E MEDITAZIONE", "BREATHING AND MEDITATION"));
        }
        for s in &calm[calm.len().saturating_sub(20)..] {
            let what = if s.exercise == "breath" { t!("respiro lento", "slow breathing") } else { t!("meditazione", "meditation") };
            println!("      {}  {:>5.1}/{:.0} min  {what}  {}", s.local_start().map_or(String::new(), |d| d.format("%Y-%m-%d %H:%M").to_string()), s.seconds / 60.0, s.planned_s / 60.0, ending(&s.end));
        }
        return Ok(());
    };
    let s = n.checked_sub(1).and_then(|n| all.iter().rev().nth(n)).context(t!("sessione inesistente", "no such session"))?;
    println!("{}  {}", when(s), ending(&s.end));
    println!("{}", tf!("fatti {:.1} minuti su {:.1}, in {:.1} con le pause", "{:.1} minutes out of {:.1}, in {:.1} with pauses", s.seconds / 60.0, s.planned_s / 60.0, (s.stop - s.start) as f64 / 60.0));
    println!("\n{}", t!("IMPOSTAZIONI", "SETTINGS"));
    for (k, v) in s.settings.as_object().into_iter().flatten() {
        println!("  {k} = {v}");
    }
    let name = |x: &Sound, at: f64| match x.kinds.iter().rev().find(|k| k.0 <= at + 0.1).or(x.kinds.first()) {
        Some(k) => format!("{} · {}", x.category, k.1),
        None => x.category.clone(),
    };
    println!("\n{}", t!("SUONI (lato°, altezza°, volume dato)", "SOUNDS (side°, height°, level given)"));
    for x in &s.sounds {
        println!("  {:<46} {:>5.0}° {:>4.0}° {:>+6.1} dB", name(x, 0.0), x.az, x.el, x.level_db);
        for (at, k) in &x.kinds[x.kinds.len().min(1)..] {
            println!("      {} {k}", clock(*at));
        }
        let list: Vec<String> = x.played.iter().take(12).map(|(at, i)| format!("{} {}", clock(*at), x.files[*i])).collect();
        println!("      {}{}", list.join(", "), if x.played.len() > 12 { format!(" … (+{})", x.played.len() - 12) } else { String::new() });
    }
    println!("\n{}", t!("CRONOLOGIA", "TIMELINE"));
    let mut lines: Vec<(f64, String)> = s.steps.iter().map(|p| (p.at, format!("{:<10} {}", p.phase, p.sound.and_then(|i| s.sounds.get(i)).map_or(format!("({})", p.say), |x| name(x, p.at))))).collect();
    lines.extend(s.events.iter().map(|e| (e.at, format!("{:<10} {}", e.what, e.value.map_or(String::new(), |v| v.to_string())))));
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (at, l) in lines {
        println!("  {} {}", clock(at), l.trim_end());
    }
    Ok(())
}

fn ending(e: &str) -> &str {
    match e {
        "finished" => t!("finita", "finished"),
        "stopped" => t!("interrotta", "stopped"),
        _ => t!("chiusa di colpo (o in corso)", "cut off (or still running)"),
    }
}

fn clock(t: f64) -> String {
    format!("{:>2}:{:02}", t as u64 / 60, t as u64 % 60)
}
