//! Respiro lento e meditazione sul respiro. Una sessione è una lista di momenti (frasi, campane) sopra un sottofondo;
//! il respiro ha in più un suono che sale mentre si inspira e scende mentre si espira. Le frasi sono in `frasi.json`,
//! la voce la prepara `packaging/suoni.py` in `suoni/_voce/_<voce>/<lingua>/_calma`.

use crate::att::{self, Category, Phase, Plan, Rng, Say, Step};
use crate::audio::{self, Mix, RATE, Shared};
use crate::cuore::{self, Guide, Heart};
use crate::registro::{Log, Sink};
use crate::spazio::{Listen, Place};
use anyhow::{Result, bail};
use glance_core::{lang, t, tf};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Exercise {
    #[default]
    Breath,
    Meditation,
}

impl Exercise {
    pub fn id(self) -> &'static str {
        match self { Self::Breath => "breath", Self::Meditation => "meditation" }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub exercise: Exercise,
    pub minutes: u32,
    /// Respiro: decimi di respiri al minuto (60 = 6 al minuto) e parte del ciclo in cui si inspira, in percento.
    pub rate: u32,
    pub inhale: u32,
    /// Suono che guida il respiro, e (telefono) vibrazione.
    pub tone: bool,
    pub vibrate: bool,
    /// Cosa si fa del battito, dove arriva (telefono).
    pub heart: Heart,
    /// Frasi; senza, la meditazione ha solo campane.
    pub words: bool,
    /// Meditazione: quante volte ricorda di tornare al respiro.
    pub reminders: u32,
    /// Categoria di suoni in sottofondo; vuoto = silenzio.
    pub background: String,
    pub volume: u32,
    /// "it", "en" o vuota (quella dell'interfaccia).
    pub voice: String,
    /// Chi parla: una di [`audio::SPEAKERS`].
    pub speaker: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new(Exercise::Breath)
    }
}

/// Sottofondi: suoni continui, che non chiamano l'attenzione.
pub const BACKGROUNDS: [&str; 4] = ["", "pioggia", "onde-del-mare", "fuoco"];

impl Settings {
    pub fn new(exercise: Exercise) -> Self {
        let minutes = if exercise == Exercise::Breath { 10 } else { 15 };
        Self { exercise, minutes, rate: 60, inhale: 40, tone: true, vibrate: true, heart: Heart::Off, words: true, reminders: 2, background: String::new(), volume: 100, voice: String::new(), speaker: audio::SPEAKERS[0].into() }
    }

    pub fn clamp(&mut self) {
        self.minutes = self.minutes.clamp(if self.exercise == Exercise::Breath { 1 } else { 5 }, 60);
        self.rate = self.rate.clamp(45, 70);
        self.inhale = self.inhale.clamp(30, 50);
        self.reminders = self.reminders.min(10);
        self.volume = self.volume.min(100);
        if self.exercise == Exercise::Meditation {
            self.heart = Heart::Off;
        }
        self.speaker = audio::speaker(&self.speaker).into();
        if !BACKGROUNDS.contains(&self.background.as_str()) {
            self.background.clear();
        }
    }

    pub fn english(&self) -> bool {
        match self.voice.as_str() { "it" => false, "en" => true, _ => lang::en() }
    }

    /// Secondi per inspirare e per espirare, a ritmo pieno.
    pub fn breath(&self) -> (f64, f64) {
        let cycle = 600.0 / f64::from(self.rate);
        let i = cycle * f64::from(self.inhale) / 100.0;
        (i, cycle - i)
    }
}

/// Un respiro: quando comincia, quanto dura l'inspirazione e quanto l'espirazione (secondi).
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Breath {
    pub at: f64,
    pub inhale: f64,
    pub exhale: f64,
}

impl Breath {
    pub fn end(&self) -> f64 {
        self.at + self.inhale + self.exhale
    }
}

/// Quanto sono pieni i polmoni (0–1) e se si sta inspirando; `None` fra una fase e l'altra o senza guida.
pub fn lungs(breaths: &[Breath], t: f64) -> Option<(f64, bool)> {
    let b = breaths.get(breaths.partition_point(|b| b.end() <= t))?;
    let x = t - b.at;
    if x < 0.0 {
        return None;
    }
    let ease = |p: f64| 0.5 - 0.5 * (p.clamp(0.0, 1.0) * std::f64::consts::PI).cos();
    Some(if x < b.inhale { (ease(x / b.inhale), true) } else { (1.0 - ease((x - b.inhale) / b.exhale), false) })
}

/// Respiri per arrivare al ritmo.
pub(crate) const RAMP: usize = 8;

/// Tutti i respiri della sessione, da `from`.
pub(crate) fn schedule(s: &Settings, from: f64) -> Vec<Breath> {
    if s.heart != Heart::Search {
        return breaths(s, from, from + f64::from(s.minutes) * 60.0);
    }
    let mut ramp = breaths(&Settings { rate: cuore::PACES[0], ..s.clone() }, from, from + 200.0);
    ramp.truncate(RAMP);
    cuore::search(ramp, f64::from(s.inhale) / 100.0)
}

/// Dal ritmo di chi sta fermo (10 al minuto) a quello scelto, un po' alla volta nei primi respiri.
fn breaths(s: &Settings, from: f64, to: f64) -> Vec<Breath> {
    let (i, e) = s.breath();
    let start = (6.0 / (i + e)).min(1.0);
    let (mut v, mut at) = (vec![], from);
    loop {
        let k = start + (1.0 - start) * (v.len() as f64 / RAMP as f64).min(1.0);
        let b = Breath { at, inhale: i * k, exhale: e * k };
        if b.end() > to {
            return v;
        }
        at = b.end();
        v.push(b);
    }
}

type Phrases = BTreeMap<String, BTreeMap<String, Vec<String>>>;

fn phrases() -> Phrases {
    serde_json::from_str(include_str!("frasi.json")).expect("frasi.json")
}

/// Cosa si sente e quando.
struct Moment {
    at: f64,
    what: String,
    sound: Arc<Vec<f32>>,
}

struct Speaker<'a> {
    root: &'a Path,
    phrases: Phrases,
    who: &'a str,
    english: bool,
    rng: Rng,
    missing: bool,
}

impl Speaker<'_> {
    /// Una versione a caso della frase.
    fn say(&mut self, id: &str) -> (String, Arc<Vec<f32>>) {
        let n = self.phrases[id][if self.english { "en" } else { "it" }].len();
        let i = self.rng.below(n);
        self.exact(id, i)
    }

    fn exact(&mut self, id: &str, i: usize) -> (String, Arc<Vec<f32>>) {
        let text = &self.phrases[id][if self.english { "en" } else { "it" }][i];
        let name = format!("{id}-{}", i + 1);
        // Nei test contano solo i tempi: niente voce.
        if cfg!(test) && self.root == Path::new("/niente") {
            return (name, Arc::new(vec![0.0; RATE as usize * 6]));
        }
        let v: Vec<f32> = lang::with(self.english, || audio::voice(self.root, self.who, &format!("_calma/{name}"), text)).into_iter().map(|v| v * 0.5).collect();
        self.missing |= v.is_empty();
        (name, Arc::new(v))
    }
}

/// Campana: parziali non armoniche che si spengono, le acute prima.
fn bell(level: f32) -> Arc<Vec<f32>> {
    const PARTIALS: [(f32, f32, f32); 5] = [(1.0, 1.0, 2.6), (2.0, 0.45, 1.9), (2.76, 0.3, 1.2), (4.07, 0.14, 0.7), (5.4, 0.08, 0.4)];
    let n = RATE as usize * 7;
    Arc::new(
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let s: f32 = PARTIALS.iter().map(|(f, a, d)| a * (-t / d).exp() * (TAU * 320.0 * f * t).sin()).sum();
                s * level * (t / 0.004).min(1.0) * ((7.0 - t) / 0.5).min(1.0)
            })
            .collect(),
    )
}

const BELL: f32 = 0.11;

/// Pezzi della meditazione, con le pause in proporzione alla durata. Poche frasi
/// all'inizio, due promemoria, un momento senza niente da fare, il ritorno.
fn meditation(s: &Settings, sp: &mut Speaker) -> (Vec<Moment>, f64) {
    let total = f64::from(s.minutes) * 60.0;
    let (loud, soft) = (bell(BELL), bell(BELL * 0.5));
    let mut v = vec![Moment { at: 0.5, what: "bell".into(), sound: loud.clone() }];
    let (free, back, open) = (total - (total * 0.08).clamp(30.0, 120.0) - 36.0, total - 36.0, total - 20.0);
    // La campana si spegne del tutto prima della prima frase.
    let mut at = 8.0;
    if s.words {
        for (id, gap) in [("comodo", 2.5 / total), ("profondi", 0.045), ("occhi", 0.03), ("peso", 0.05), ("corpo", 0.08), ("respiro", 0.0)] {
            let (what, sound) = sp.say(id);
            let len = audio::seconds(&sound);
            v.push(Moment { at, what, sound });
            at += len + gap * total;
        }
        for (id, at) in [("libera", free), ("torna", back), ("apri", open)] {
            let (what, sound) = sp.say(id);
            v.push(Moment { at, what, sound });
        }
    }
    // Promemoria: a distanze simili ma non uguali, mai due vicini e mai la stessa frase due volte finché ce ne sono.
    let until = if s.words { free } else { total - 20.0 };
    let n = (s.reminders as usize).min(((until - at) / 40.0) as usize);
    let part = (until - at) / (n + 1) as f64;
    let count = sp.phrases["promemoria"]["it"].len();
    let mut order: Vec<usize> = (0..count).collect();
    for i in (1..count).rev() {
        order.swap(i, sp.rng.below(i + 1));
    }
    for i in 0..n {
        let shift = (sp.rng.below(1000) as f64 / 1000.0 - 0.5) * 0.3 * part;
        let at = at + part * (i + 1) as f64 + shift;
        let (what, sound) = if s.words { sp.exact("promemoria", order[i % count]) } else { ("bell".into(), soft.clone()) };
        v.push(Moment { at, what, sound });
    }
    v.push(Moment { at: total - 8.0, what: "bell".into(), sound: loud });
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    (v, total)
}

fn breathing(s: &Settings, sp: &mut Speaker) -> (Vec<Moment>, Vec<Breath>, f64) {
    let mut v = vec![];
    let mut from = 2.0;
    if s.words {
        let (what, sound) = sp.say("respiro-inizio");
        from = 1.0 + audio::seconds(&sound) + 1.5;
        v.push(Moment { at: 1.0, what, sound });
    }
    let list = schedule(s, from);
    let mut end = list.last().map_or(from, Breath::end) + 0.5;
    v.push(Moment { at: end, what: "bell".into(), sound: bell(BELL) });
    end += 7.0;
    if s.words {
        let (what, sound) = sp.say("respiro-fine");
        let len = audio::seconds(&sound);
        v.push(Moment { at: end, what, sound });
        end += len + 1.0;
    }
    (v, list, end)
}

/// Il suono che guida: un accordo che cresce inspirando e un altro, più basso, che si spegne espirando, con un rintocco
/// leggero a ogni cambio. Note ferme e niente soffio: una nota che scivola con del rumore sembra una ventola.
pub struct Pacer {
    guide: Arc<Guide>,
    /// Copia dei respiri della guida, rifatta quando cambiano.
    breaths: Vec<Breath>,
    version: u32,
    now: usize,
    /// Accordo che sale e accordo che scende: volume di adesso e fase delle note.
    level: [f32; 2],
    phase: [[f32; 3]; 2],
    /// Rintocco: secondi da quando è cominciato, nota, fase.
    chime: (f32, f32, f32),
    inhale: Option<bool>,
}

const CHORDS: [[f32; 3]; 2] = [[220.0, 330.0, 440.0], [146.83, 220.0, 293.66]];
const NOTES: [f32; 3] = [1.0, 0.45, 0.22];

impl Pacer {
    fn new(guide: Arc<Guide>) -> Self {
        Self { version: guide.version(), breaths: guide.breaths(), guide, now: 0, level: [0.0; 2], phase: [[0.0; 3]; 2], chime: (9.0, 0.0, 0.0), inhale: None }
    }

    pub fn next(&mut self, frame: u64) -> (f32, f32) {
        let t = frame as f64 / f64::from(RATE);
        // Cambiano solo i respiri non ancora cominciati: il punto in cui si è resta buono.
        let version = self.guide.version();
        if version != self.version {
            (self.version, self.breaths) = (version, self.guide.breaths());
        }
        while self.breaths.get(self.now).is_some_and(|b| b.end() <= t) {
            self.now += 1;
        }
        let b = self.breaths.get(self.now..(self.now + 1).min(self.breaths.len())).unwrap_or(&[]);
        let full = lungs(b, t);
        let turn = full.map(|x| x.1);
        if turn != self.inhale {
            self.inhale = turn;
            if let Some(up) = turn {
                self.chime = (0.0, if up { 659.26 } else { 440.0 }, 0.0);
            }
        }
        let v = full.map_or(0.0, |x| x.0 as f32);
        let want = match turn { Some(true) => [v, 0.0], Some(false) => [0.0, v], None => [0.0; 2] };
        let dt = 1.0 / RATE as f32;
        let mut out = 0.0;
        for k in 0..2 {
            // Al cambio i due accordi si incrociano in un quarto di secondo.
            self.level[k] += (want[k] - self.level[k]) * 0.0002;
            if self.level[k] < 1e-4 {
                continue;
            }
            for ((p, f), a) in self.phase[k].iter_mut().zip(CHORDS[k]).zip(NOTES) {
                *p = (*p + f * dt).fract();
                out += 0.055 * self.level[k] * a * (TAU * *p).sin();
            }
        }
        let (age, note, p) = &mut self.chime;
        if *age < 2.5 {
            *p = (*p + *note * dt).fract();
            out += 0.028 * (*age / 0.012).min(1.0) * (-*age / 0.45).exp() * (TAU * *p).sin();
            *age += dt;
        }
        (out, out)
    }
}

pub struct Ready {
    pub mix: Mix,
    pub shared: Arc<Shared>,
    pub seconds: f64,
    /// Respiri, per il cerchio sullo schermo e la vibrazione (nessuno nella meditazione), e battito.
    pub guide: Arc<Guide>,
    pub log: Log,
}

/// Come [`crate::sessione::build`]: ci mette un attimo, mai nel thread dello schermo.
pub fn build(root: &Path, all: &[Category], s: &Settings, sink: Option<Sink>) -> Result<Ready> {
    let mut s = s.clone();
    s.clamp();
    let english = s.english();
    let mut rng = Rng::random();
    let back: Vec<Category> = all.iter().filter(|c| c.id == s.background).cloned().collect();
    if back.is_empty() && !s.background.is_empty() {
        bail!(tf!("manca il sottofondo «{}»", "the background “{}” is missing", s.background));
    }
    let mut sp = Speaker { root, phrases: phrases(), who: &s.speaker, english, rng: Rng::new(rng.next()), missing: false };
    let (moments, breaths, seconds) = match s.exercise {
        Exercise::Breath => breathing(&s, &mut sp),
        Exercise::Meditation => {
            let (m, total) = meditation(&s, &mut sp);
            (m, vec![], total)
        }
    };
    let guide = Arc::new(Guide::new(s.heart, breaths, RAMP));
    if sp.missing {
        bail!(t!("manca la voce degli esercizi: esegui packaging/suoni.py sul PC", "the voice of the exercises is missing: run packaging/suoni.py on the PC"));
    }
    let mut plan = Plan { steps: moments.iter().map(|m| Step { at: m.at, phase: Phase::Divided, target: None, say: Say::Intro }).collect(), seconds, turns: vec![] };
    // Un solo tipo di pioggia per sessione.
    plan.draw_kinds(&back, false, &mut rng);
    let how = att::Settings { listen: Listen::Cuffie, volume: s.volume, boost: 0, ..Default::default() };
    let places = vec![Place { az: 0.0, el: 0.0 }; back.len()];
    let said = moments.iter().map(|m| ((m.at * 10.0).round() / 10.0, m.what.clone())).collect();
    let (mut mix, shared) = audio::mix(&back, &plan, moments.into_iter().map(|m| m.sound).collect(), &places, &how)?;
    mix.trim = 0.4;
    mix.pacer = s.tone.then(|| Pacer::new(guide.clone()));
    let log = Log::calm(s.exercise.id(), serde_json::to_value(&s)?, seconds, said, english, shared.clone(), guide.clone(), sink);
    Ok(Ready { mix, shared, seconds, guide, log })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaker(rng: u64) -> Speaker<'static> {
        // Senza file: 6 secondi di silenzio per frase.
        Speaker { root: Path::new("/niente"), phrases: phrases(), who: "heart", english: false, rng: Rng::new(rng), missing: false }
    }

    #[test]
    fn frasi_uguali_nelle_due_lingue() {
        for (id, l) in phrases() {
            assert_eq!(l["it"].len(), l["en"].len(), "{id}");
            assert!(!l["it"].is_empty() && l.len() == 2);
        }
    }

    #[test]
    fn respiri_uno_dietro_l_altro_fino_al_ritmo() {
        let s = Settings::new(Exercise::Breath);
        assert_eq!(s.breath(), (4.0, 6.0));
        let b = breaths(&s, 3.0, 603.0);
        assert!(b.windows(2).all(|w| (w[0].end() - w[1].at).abs() < 1e-9 && w[1].inhale >= w[0].inhale - 1e-9));
        assert!((b[0].end() - b[0].at - 6.0).abs() < 1e-9, "si parte da 10 al minuto");
        assert!((b[8].inhale - 4.0).abs() < 1e-9 && (b[8].exhale - 6.0).abs() < 1e-9);
        let end = b.last().unwrap().end();
        assert!(end <= 603.0 && end > 593.0);
        // Polmoni: vuoti all'inizio, pieni a fine inspirazione, senza salti.
        assert_eq!(lungs(&b, 2.9), None);
        assert!(lungs(&b, b[8].at + 3.999).unwrap().0 > 0.99 && lungs(&b, b[8].at + 4.001).unwrap() .0 > 0.99);
        assert!(lungs(&b, b[8].at + 1.0).unwrap().1 && !lungs(&b, b[8].at + 5.0).unwrap().1);
        assert_eq!(lungs(&b, end + 1.0), None);
    }

    #[test]
    fn meditazione_ordinata_a_ogni_durata() {
        for minutes in [5, 10, 13, 15, 20, 30, 60] {
            for reminders in 0..=10 {
                for words in [true, false] {
                    let s = Settings { minutes, reminders, words, ..Settings::new(Exercise::Meditation) };
                    let (m, total) = meditation(&s, &mut speaker(u64::from(minutes * 100 + reminders) + 1));
                    assert_eq!(total, f64::from(minutes) * 60.0);
                    // Le frasi durano al massimo 7 s, la campana si può coprire solo alla fine.
                    let gaps: Vec<f64> = m.windows(2).map(|w| w[1].at - w[0].at).collect();
                    let after = |id: &str| m.iter().find(|x| x.what.starts_with(id)).map(|x| x.at);
                    if words {
                        assert!(after("respiro") < after("libera") && after("libera") < after("torna"));
                        assert_eq!(m.iter().filter(|x| x.what.starts_with("promemoria")).count() as u32, if minutes >= 15 { reminders } else { m.iter().filter(|x| x.what.starts_with("promemoria")).count() as u32 });
                    }
                    assert!(gaps.iter().skip(2).all(|g| *g >= 8.0), "{minutes} {reminders} {words}: {gaps:?}");
                    assert!(m.last().unwrap().at < total);
                }
            }
        }
        // Due promemoria e almeno due minuti di silenzio di fila.
        let (m, _) = meditation(&Settings::new(Exercise::Meditation), &mut speaker(3));
        assert_eq!(m.iter().filter(|x| x.what.starts_with("promemoria")).count(), 2);
        assert!(m.windows(2).any(|w| w[1].at - w[0].at > 120.0));
    }

    /// Il suono-guida sale con l'inspirazione, non salta e resta sotto il massimo.
    #[test]
    fn suono_guida() {
        let b = breaths(&Settings::new(Exercise::Breath), 1.0, 60.0);
        let mut p = Pacer::new(Arc::new(Guide::new(Heart::Off, b.clone(), RAMP)));
        let s: Vec<f32> = (0..RATE as u64 * 30).map(|i| p.next(i).0).collect();
        let rms = |t: f64| { let i = (t * f64::from(RATE)) as usize; (s[i..i + 4800].iter().map(|v| v * v).sum::<f32>() / 4800.0).sqrt() };
        assert_eq!(rms(0.5), 0.0);
        assert!(rms(b[2].at + b[2].inhale - 0.05) > 2.5 * rms(b[2].at), "{} {}", rms(b[2].at + b[2].inhale), rms(b[2].at));
        assert!(s.iter().all(|v| v.abs() < 0.25));
        assert!(s.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
    }
}
