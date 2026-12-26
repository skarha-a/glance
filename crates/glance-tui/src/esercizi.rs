//! Scheda Esercizi: impostazioni dell'attention training, avvio e schermata della sessione.

use glance_core::{lang, t, tf};
use crate::app::{Act, App};
use crate::calma;
use glance_att::calma as calm;
use crate::att::{self, Category, LEVELS, MAX_SOUNDS, Phase, Plan, Say, Settings};
use crate::audio::{self, Output, Shared};
use crate::registro::{Log, Sink};
use crate::sessione::{self, Ready};
use crate::spazio::{HIGH, LOW, Listen, Place};
use crate::ui::{ACCENT, at, chosen, cut, dim, put};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Alignment, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Pick {
    #[default]
    Att,
    Breath,
    Meditation,
}

impl Pick {
    pub const ALL: [(Pick, char); 3] = [(Pick::Att, '1'), (Pick::Breath, '2'), (Pick::Meditation, '3')];

    fn name(self) -> &'static str {
        match self { Pick::Att => "Attention training", Pick::Breath => t!("Respiro lento", "Slow breathing"), Pick::Meditation => t!("Meditazione", "Meditation") }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ExAct {
    /// Quale esercizio.
    Pick(Pick),
    /// Volume dell'esercizio scelto, di tanti passi.
    Volume(i32),
    /// Riga (impostazioni, poi categorie).
    Select(usize),
    /// Cambia l'impostazione della riga di tanti passi.
    Change(usize, i32),
    /// Categoria: a caso → sempre → mai.
    Cycle(usize),
    Listen(usize),
    /// Apre/chiude la mappa (durante la sessione: la mostra).
    Map,
    /// Punto toccato sulla mappa: ci va la categoria scelta.
    Put(Rect),
    /// La categoria torna a caso.
    Free(usize),
    FreeAll,
    Start,
    Pause,
    Stop,
}

/// Impostazioni prima delle categorie.
pub const ROWS: usize = 13;

pub struct Session {
    _out: Output,
    pub shared: Arc<Shared>,
    plan: Plan,
    cats: Vec<Category>,
    places: Vec<Place>,
    /// Lingua dei nomi, quella della voce.
    english: bool,
    /// Solo per una sessione vera.
    log: Option<Log>,
}

impl Session {
    /// Tipo (razza, specie) che si sente adesso.
    fn kind(&self, sound: usize) -> Option<String> {
        self.plan.kind(sound, self.shared.seconds()).map(|k| lang::with(self.english, || self.cats[sound].kinds[k].shown().to_string()))
    }

    /// Categoria e tipo, nella lingua della voce.
    fn name(&self, sound: usize) -> String {
        lang::with(self.english, || with_kind(&self.cats[sound].id, self.kind(sound)))
    }
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// In preparazione; vero = solo l'ascolto di una categoria.
    Preparing(Receiver<Result<Ready, String>>, bool),
    Running(Session),
    Preview(Session),
    PreparingCalm(Receiver<Result<calm::Ready, String>>),
    Calm(calma::Run),
}

#[derive(Default)]
pub struct Exercises {
    pub pick: Pick,
    /// Riga scelta in respiro e meditazione.
    pub crow: usize,
    pub cats: Vec<Category>,
    pub row: usize,
    pub map: bool,
    /// Sulla mappa le frecce spostano la categoria scelta.
    pub grab: bool,
    /// Cartella del vault: accanto ci sono i suoni.
    pub vault: std::path::PathBuf,
    /// Dove si registrano le sessioni.
    pub sink: Option<Sink>,
    state: State,
}

impl Exercises {
    /// Sessione vera (non un ascolto) in corso o in preparazione: la scheda mostra solo quella.
    pub fn busy(&self) -> bool {
        matches!(self.state, State::Running(_) | State::Preparing(_, false) | State::Calm(_) | State::PreparingCalm(_))
    }

    pub fn active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    pub fn rows(&self) -> usize {
        ROWS + self.cats.len()
    }

    /// Su e giù nelle impostazioni dell'esercizio scelto.
    pub fn cursor(&mut self) -> (&mut usize, usize) {
        let n = self.rows();
        match self.pick {
            Pick::Att => (&mut self.row, n),
            p => (&mut self.crow, calma::rows(p).len()),
        }
    }

    pub fn calm(&self) -> Option<&calma::Run> {
        match &self.state { State::Calm(r) => Some(r), _ => None }
    }

    pub fn scan(&mut self) {
        self.cats = att::sounds_dir(&self.vault).map(|d| att::categories(&d)).unwrap_or_default();
        self.row = self.row.min(self.rows() - 1);
    }

    /// Da chiamare a ogni giro; torna un messaggio (testo, è un errore) quando c'è qualcosa da dire.
    pub fn tick(&mut self, volume: u32) -> Option<(String, bool)> {
        match &mut self.state {
            State::Preparing(rx, preview) => {
                let r = match rx.try_recv() {
                    Err(TryRecvError::Empty) => return None,
                    Err(TryRecvError::Disconnected) => Err(t!("preparazione interrotta", "preparation interrupted").into()),
                    Ok(r) => r,
                };
                let preview = *preview;
                self.state = State::Idle;
                match r.and_then(|r| {
                    r.shared.set_volume(volume);
                    let out = audio::play(r.mix).map_err(|e| format!("{e:#}"))?;
                    Ok(Session { _out: out, shared: r.shared, plan: r.plan, cats: r.cats, places: r.places, english: r.english, log: r.log })
                }) {
                    Ok(s) => self.state = if preview { State::Preview(s) } else { State::Running(s) },
                    Err(e) => return Some((tf!("esercizio non partito: {e}", "exercise not started: {e}"), true)),
                }
            }
            State::PreparingCalm(rx) => {
                let r = match rx.try_recv() {
                    Err(TryRecvError::Empty) => return None,
                    Err(TryRecvError::Disconnected) => Err(t!("preparazione interrotta", "preparation interrupted").into()),
                    Ok(r) => r,
                };
                self.state = State::Idle;
                match r.and_then(|r| {
                    let out = audio::play(r.mix).map_err(|e| format!("{e:#}"))?;
                    Ok(calma::Run { _out: out, shared: r.shared, seconds: r.seconds, breaths: r.guide.breaths(), log: r.log })
                }) {
                    Ok(r) => self.state = State::Calm(r),
                    Err(e) => return Some((tf!("esercizio non partito: {e}", "exercise not started: {e}"), true)),
                }
            }
            State::Calm(r) if r.shared.done() => {
                let saved = r.log.close();
                self.state = State::Idle;
                return Some(match saved {
                    Err(e) => (not_saved(&e), true),
                    _ => (t!("esercizio finito", "exercise finished").into(), false),
                });
            }
            State::Calm(r) => {
                if let Err(e) = r.log.tick() {
                    return Some((not_saved(&e), true));
                }
            }
            State::Running(s) if s.shared.done() => {
                let saved = s.log.as_mut().map(|l| l.close());
                self.state = State::Idle;
                return Some(match saved {
                    Some(Err(e)) => (not_saved(&e), true),
                    _ => (t!("esercizio finito: ben fatto", "exercise finished: well done").into(), false),
                });
            }
            State::Running(s) => {
                if let Some(Err(e)) = s.log.as_mut().map(|l| l.tick()) {
                    return Some((not_saved(&e), true));
                }
            }
            State::Preview(s) if s.shared.done() => self.state = State::Idle,
            _ => {}
        }
        None
    }

    /// Tipo che si sente ora nell'ascolto di prova di questa categoria.
    fn preview_kind(&self, id: &str) -> Option<String> {
        match &self.state {
            State::Preview(s) if s.cats[0].id == id => s.kind(0),
            _ => None,
        }
    }

    /// Segna nel diario della sessione in corso.
    fn note(&mut self, what: &str, value: Option<u32>) {
        match &mut self.state {
            State::Running(Session { log: Some(l), .. }) => l.note(what, value),
            State::Calm(r) => r.log.note(what, value),
            _ => {}
        }
    }

    fn shared(&self) -> Option<&Shared> {
        match &self.state {
            State::Running(s) | State::Preview(s) => Some(&s.shared),
            State::Calm(r) => Some(&r.shared),
            _ => None,
        }
    }

    fn prepare_calm(&mut self, s: &calm::Settings) -> Result<(), String> {
        let root = att::sounds_dir(&self.vault).ok_or(t!("HOME non impostata", "HOME is not set"))?;
        let (all, s, sink, english) = (self.cats.clone(), s.clone(), self.sink.clone(), lang::en());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(lang::with(english, || calm::build(&root, &all, &s, sink)).map_err(|e| format!("{e:#}")));
        });
        self.state = State::PreparingCalm(rx);
        Ok(())
    }

    /// Prepara in un altro thread: decodificare i primi pezzi richiede un attimo.
    fn prepare(&mut self, s: &Settings, only: Option<usize>) -> Result<(), String> {
        let root = att::sounds_dir(&self.vault).ok_or(t!("HOME non impostata", "HOME is not set"))?;
        let (all, s, sink) = (self.cats.clone(), s.clone(), self.sink.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(sessione::build(&root, &all, &s, only, sink).map_err(|e| format!("{e:#}")));
        });
        self.state = State::Preparing(rx, only.is_some());
        Ok(())
    }
}

fn not_saved(e: &anyhow::Error) -> String {
    tf!("sessione non registrata: {e:#}", "session not recorded: {e:#}")
}

fn step(v: u32, by: i32, step: u32) -> u32 {
    v.saturating_add_signed(by * step as i32)
}

/// Respiro e meditazione: impostazioni.
fn change_calm(app: &mut App, r: calma::Row, by: i32) {
    let pick = app.ex.pick;
    let Some(s) = app.prefs.calm_mut(pick) else { return };
    calma::change(s, r, by);
    let v = s.volume;
    if r == calma::Row::Volume && let Some(sh) = app.ex.shared() {
        sh.set_volume(v);
        app.ex.note("volume", Some(v));
    }
    app.store_prefs();
}

pub fn act(app: &mut App, a: ExAct, mouse: Position) {
    match a {
        ExAct::Pick(p) => {
            if !app.ex.busy() && p != app.ex.pick {
                app.ex.state = State::Idle;
                (app.ex.pick, app.ex.crow, app.ex.map, app.ex.grab) = (p, 0, false, false);
            }
        }
        ExAct::Volume(by) if app.ex.pick == Pick::Att => act(app, ExAct::Change(5, by), mouse),
        ExAct::Volume(by) => change_calm(app, calma::Row::Volume, by),
        ExAct::Select(i) if app.ex.pick != Pick::Att => app.ex.crow = i,
        ExAct::Change(i, by) if app.ex.pick != Pick::Att => {
            if let Some(r) = calma::rows(app.ex.pick).get(i) {
                app.ex.crow = i;
                change_calm(app, *r, by);
            }
        }
        ExAct::Select(i) => {
            app.ex.row = i.min(app.ex.rows() - 1);
            app.ex.grab = false;
        }
        ExAct::Map => {
            app.ex.map = !app.ex.map;
            app.ex.grab = false;
            if app.ex.map && !app.ex.busy() {
                app.ex.row = app.ex.row.max(ROWS).min(app.ex.rows() - 1);
            }
        }
        ExAct::Put(r) => {
            let (sx, sy) = scale(r, app.prefs.att.listen);
            let (x, y) = (mouse.x.saturating_sub(r.x) as f32, mouse.y.saturating_sub(r.y) as f32);
            place(app, Place { az: x / sx - app.prefs.att.listen.side(), el: HIGH - y / sy });
        }
        ExAct::Free(i) => {
            if let Some(id) = app.ex.cats.get(i).map(|c| c.id.clone()) {
                app.prefs.att.spots.remove(&id);
                app.ex.grab = false;
                app.store_prefs();
            }
        }
        ExAct::FreeAll => {
            app.prefs.att.spots.clear();
            app.ex.grab = false;
            app.store_prefs();
        }
        ExAct::Change(i, by) => {
            app.ex.row = i;
            let s = &mut app.prefs.att;
            match i {
                0 => {
                    let n = match s.level() {
                        Some(l) => l.saturating_add_signed(by as isize).min(LEVELS.len() - 1),
                        // Su misura: si riparte dal livello con lo stesso numero di suoni o meno.
                        None => LEVELS.iter().rposition(|l| l.0 <= s.sounds).unwrap_or(0),
                    };
                    (s.sounds, s.hold, s.switch) = LEVELS[n];
                }
                1 => s.sounds = s.sounds.saturating_add_signed(by as isize),
                2 => s.hold = step(s.hold, by, 5),
                3 => s.switch = step(s.switch, by, 1),
                4 => s.minutes = step(s.minutes, by, 3),
                5 => s.volume = step(s.volume, by, 5),
                6 => s.listen = if s.listen == Listen::Casse { Listen::Cuffie } else { Listen::Casse },
                7 => s.speakers = step(s.speakers, by, 5),
                8 => s.intro = !s.intro,
                9 => s.vary = !s.vary,
                10 => s.boost = step(s.boost, by, 3),
                11 => {
                    let all = ["", "it", "en"];
                    let at = all.iter().position(|v| *v == s.voice).unwrap_or(0) as i32;
                    s.voice = all[(at + by).rem_euclid(3) as usize].into();
                }
                12 => s.speaker = calma::other(&s.speaker, by),
                _ => return,
            }
            s.clamp();
            if let Some(sh) = app.ex.shared() {
                sh.set_volume(app.prefs.att.volume);
                if i == 5 {
                    app.ex.note("volume", Some(app.prefs.att.volume));
                }
            }
            app.store_prefs();
        }
        ExAct::Cycle(i) => {
            app.ex.row = ROWS + i;
            let Some(id) = app.ex.cats.get(i).map(|c| c.id.clone()) else { return };
            let s = &mut app.prefs.att;
            let (always, never) = (s.always.contains(&id), s.never.contains(&id));
            s.always.retain(|x| *x != id);
            s.never.retain(|x| *x != id);
            if always {
                s.never.push(id);
            } else if !never {
                s.always.push(id);
            }
            app.store_prefs();
        }
        ExAct::Listen(i) => {
            if i < app.ex.cats.len() {
                app.ex.row = ROWS + i;
                begin(app, Some(i));
            }
        }
        ExAct::Start => begin(app, None),
        ExAct::Pause => {
            if let Some(s) = app.ex.shared() {
                let was = s.paused.fetch_xor(true, Relaxed);
                app.ex.note(if was { "resume" } else { "pause" }, None);
            }
        }
        ExAct::Stop => {
            let log = match &mut app.ex.state {
                State::Running(s) => s.log.take(),
                _ => None,
            };
            let before = std::mem::take(&mut app.ex.state);
            let log = match before {
                State::Calm(r) => Some(r.log),
                _ => log,
            };
            // Prima il silenzio, poi la scrittura.
            if let Some(r) = log.map(|mut l| l.close()) {
                if let Err(e) = r {
                    app.say(&not_saved(&e), true);
                }
                app.reload();
            }
        }
    }
}

/// Fissa il posto della categoria scelta, arrotondato al grado.
fn place(app: &mut App, p: Place) {
    let Some((id, (low, high))) = app.ex.row.checked_sub(ROWS).and_then(|i| app.ex.cats.get(i)).map(|c| (c.id.clone(), c.heights())) else { return };
    let l = app.prefs.att.listen;
    // Con le casse ci si ferma al bordo, in cuffia si gira intorno.
    let p = Place { az: if l == Listen::Casse { p.az.clamp(-90.0, 90.0) } else { p.az }, el: p.el.clamp(low, high) }.fit(l);
    app.prefs.att.spots.insert(id, [p.az.round() as f64, p.el.round() as f64]);
    app.store_prefs();
}

fn map_key(app: &mut App, c: KeyCode) -> bool {
    let Some(i) = app.ex.row.checked_sub(ROWS) else { return false };
    let none = Position::default();
    let by = match c {
        KeyCode::Left => (-5.0, 0.0),
        KeyCode::Right => (5.0, 0.0),
        KeyCode::Up => (0.0, 5.0),
        KeyCode::Down => (0.0, -5.0),
        KeyCode::Enter | KeyCode::Char(' ') => {
            app.ex.grab = !app.ex.grab;
            // Un suono a caso parte da davanti, all'altezza delle orecchie.
            if app.ex.grab && app.ex.cats.get(i).is_some_and(|c| app.prefs.att.place(c).is_none()) {
                place(app, Place { az: 0.0, el: 0.0 });
            }
            return true;
        }
        KeyCode::Delete | KeyCode::Char('x') => {
            act(app, ExAct::Free(i), none);
            return true;
        }
        KeyCode::Char('a') => {
            act(app, ExAct::Listen(i), none);
            return true;
        }
        KeyCode::Esc if app.ex.grab => {
            app.ex.grab = false;
            return true;
        }
        KeyCode::Esc | KeyCode::Char('m') => {
            act(app, ExAct::Map, none);
            return true;
        }
        _ => return false,
    };
    if !app.ex.grab {
        // Su e giù scelgono la categoria senza uscire dall'elenco.
        app.ex.row = match c {
            KeyCode::Up => (app.ex.row - 1).max(ROWS),
            KeyCode::Down => (app.ex.row + 1).min(app.ex.rows() - 1),
            _ => app.ex.row,
        };
    } else if let Some(p) = app.ex.cats.get(i).and_then(|c| app.prefs.att.place(c)) {
        place(app, Place { az: p.az + by.0, el: p.el + by.1 });
    }
    true
}

fn begin(app: &mut App, only: Option<usize>) {
    // Prima si ferma quello che suona.
    app.ex.state = State::Idle;
    app.status = None;
    let r = match app.prefs.calm(app.ex.pick) {
        Some(s) => app.ex.prepare_calm(s),
        None => app.ex.prepare(&app.prefs.att, only),
    };
    if let Err(e) = r {
        app.say(&e, true);
    }
}

/// Tasti della scheda; vero se il tasto è stato usato qui.
pub fn key(app: &mut App, c: KeyCode) -> bool {
    let (row, none) = (app.ex.row, Position::default());
    let volume = |app: &mut App, by| {
        act(app, ExAct::Volume(by), none);
        app.ex.row = row;
    };
    if let KeyCode::Char(n) = c && !app.ex.busy() && let Some((p, _)) = Pick::ALL.iter().find(|p| p.1 == n) {
        act(app, ExAct::Pick(*p), none);
        return true;
    }
    if app.ex.pick != Pick::Att {
        let i = app.ex.crow;
        match c {
            KeyCode::Char('+') => volume(app, 1),
            KeyCode::Char('-') => volume(app, -1),
            KeyCode::Char(' ') if app.ex.busy() => act(app, ExAct::Pause, none),
            KeyCode::Esc => act(app, ExAct::Stop, none),
            _ if app.ex.busy() => return matches!(c, KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown),
            KeyCode::Enter | KeyCode::Char('i') => act(app, ExAct::Start, none),
            KeyCode::Left => act(app, ExAct::Change(i, -1), none),
            KeyCode::Right | KeyCode::Char(' ') => act(app, ExAct::Change(i, 1), none),
            _ => return false,
        }
        return true;
    }
    if app.ex.map && !app.ex.busy() && !app.ex.cats.is_empty() && map_key(app, c) {
        return true;
    }
    match c {
        KeyCode::Char('+') => volume(app, 1),
        KeyCode::Char('-') => volume(app, -1),
        KeyCode::Char(' ') if app.ex.busy() => act(app, ExAct::Pause, none),
        KeyCode::Char('m') => act(app, ExAct::Map, none),
        KeyCode::Esc => act(app, ExAct::Stop, none),
        // Durante la sessione frecce e lettere non cambiano niente per sbaglio (resta q per uscire).
        _ if app.ex.busy() => return c == KeyCode::Up || c == KeyCode::Down || c == KeyCode::PageUp || c == KeyCode::PageDown,
        KeyCode::Enter | KeyCode::Char('i') => act(app, ExAct::Start, none),
        KeyCode::Left if row < ROWS => act(app, ExAct::Change(row, -1), none),
        KeyCode::Right if row < ROWS => act(app, ExAct::Change(row, 1), none),
        KeyCode::Char(' ') if row >= ROWS => act(app, ExAct::Cycle(row - ROWS), none),
        KeyCode::Char('a') if row >= ROWS => act(app, ExAct::Listen(row - ROWS), none),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------- disegno

pub fn draw(f: &mut Frame, app: &mut App, a: Rect) {
    match &app.ex.state {
        State::Preparing(_, false) => f.render_widget(Paragraph::new(t!("Preparo i suoni…", "Preparing the sounds…")).alignment(Alignment::Center), at(a, 0, a.height / 2, a.width, 1)),
        State::PreparingCalm(_) => f.render_widget(Paragraph::new(t!("Un attimo…", "One moment…")).alignment(Alignment::Center), at(a, 0, a.height / 2, a.width, 1)),
        State::Running(_) => running(f, app, a),
        State::Calm(_) => calma::running(f, app, a),
        _ if app.ex.map && !app.ex.cats.is_empty() => map(f, app, a),
        _ => {
            let mut x = 0;
            for (p, key) in Pick::ALL {
                let name = format!(" {key} {} ", p.name());
                let style = if p == app.ex.pick { chosen() } else { Style::new().fg(ACCENT) };
                x = put(f, app, a, x, 0, Span::styled(name, style), Some(Act::Ex(ExAct::Pick(p)))) + 1;
            }
            let b = at(a, 0, 2, a.width, a.height.saturating_sub(2));
            if app.ex.pick == Pick::Att { settings(f, app, b) } else { calma::settings(f, app, b) }
        }
    }
}

fn settings(f: &mut Frame, app: &mut App, a: Rect) {
    if app.ex.cats.is_empty() {
        let dir = att::sounds_dir(&app.ex.vault).map(|d| d.display().to_string()).unwrap_or_default();
        let s = tf!("Mancano i suoni. Si scaricano una volta sola con packaging/suoni.py, oppure metti i tuoi in {dir}: una cartella per categoria.", "No sounds yet. Download them once with packaging/suoni.py, or put your own in {dir}: one folder per category.");
        f.render_widget(Paragraph::new(s).style(dim()).wrap(Wrap { trim: true }), at(a, 0, 2, a.width, 5));
        return;
    }
    let s = app.prefs.att.clone();
    let usable = app.ex.cats.iter().filter(|c| !s.never.contains(&c.id)).count();
    let left = 34.min(a.width / 2);
    let rows: [(&str, String); ROWS] = [
        (t!("Livello", "Level"), s.level().map_or(t!("su misura", "custom"), att::level_name).into()),
        (t!("Suoni insieme", "Sounds at once"), if usable < s.sounds { tf!("{} (di {usable})", "{} (of {usable})", s.sounds) } else { s.sounds.to_string() }),
        (t!("Selettiva", "Selective"), format!("{} s", s.hold)),
        (t!("Alternanza", "Switching"), tf!("circa {} s", "about {} s", s.switch)),
        (t!("Durata", "Duration"), format!("{} min", s.minutes)),
        ("Volume", format!("{}%", s.volume)),
        (t!("Ascolto", "Output"), if s.listen == Listen::Casse { t!("casse", "speakers") } else { t!("cuffie", "headphones") }.into()),
        (t!("Angolo casse", "Speaker angle"), format!("{}°", s.speakers)),
        (t!("Spiegazione", "Explanation"), if s.intro { t!("sì", "yes") } else { "no" }.into()),
        (t!("Razza, specie", "Breed, species"), if s.vary { t!("cambia", "changes") } else { t!("fissa", "fixed") }.into()),
        (t!("Suono detto", "Named sound"), if s.boost == 0 { t!("invariato", "unchanged").into() } else { format!("+{} dB", s.boost) }),
        (t!("Lingua voce", "Voice language"), match s.voice.as_str() { "it" => t!("italiano", "Italian"), "en" => t!("inglese", "English"), _ => t!("interfaccia", "interface") }.into()),
        (t!("Voce", "Voice"), calma::speaker(&s.speaker)),
    ];
    // In un terminale basso le righe scorrono: il pulsante per iniziare si vede sempre.
    let room = ROWS.min(a.height.saturating_sub(1) as usize).max(1);
    let top = if app.ex.row < ROWS { app.ex.row.saturating_sub(room - 1) } else { 0 };
    let button = room as u16;
    for (i, (name, v)) in rows.into_iter().enumerate().skip(top).take(room) {
        let y = (i - top) as u16;
        let sel = app.ex.row == i;
        let line = at(a, 0, y, left, 1);
        app.hits.push((line, Act::Ex(ExAct::Select(i))));
        put(f, app, a, 0, y, if sel { "▌".fg(ACCENT) } else { " ".into() }, None);
        put(f, app, a, 2, y, Span::styled(name, if sel { Style::new().bold() } else { Style::new() }), None);
        put(f, app, line, 16, 0, "‹".fg(ACCENT), None);
        app.hits.push((at(line, 15, 0, 3, 1), Act::Ex(ExAct::Change(i, -1))));
        let x = put(f, app, line, 18, 0, v.bold(), None);
        put(f, app, line, x + 1, 0, "›".fg(ACCENT), None);
        app.hits.push((at(line, x, 0, 3, 1), Act::Ex(ExAct::Change(i, 1))));
    }
    let x = put(f, app, a, 2, button, Span::styled(t!(" Inizia (invio) ", " Start (enter) "), chosen()), Some(Act::Ex(ExAct::Start)));
    put(f, app, a, x + 1, button, t!(" Mappa (m) ", " Map (m) ").fg(ACCENT), Some(Act::Ex(ExAct::Map)));
    let about = t!(
        "Guarda un punto fisso e porta l'attenzione sul suono detto dalla voce. I pensieri lasciali passare. \
        Selettiva: un suono a lungo. Alternanza: cambi rapidi, a tempi irregolari. Alla fine tutti insieme. Con le casse siediti al centro, alla stessa distanza da tutte e due; angolo: 30° se sono lontane da te quanto fra loro, di più se sei più vicino.",
        "Look at a fixed point and bring your attention to the sound the voice names. Let thoughts pass. \
        Selective: one sound for a long time. Switching: quick changes, at irregular times. At the end, all together. With speakers sit in the middle, at the same distance from both; angle: 30° if they are as far from you as from each other, more if you are closer."
    );
    f.render_widget(Paragraph::new(about).style(dim()).wrap(Wrap { trim: true }), at(a, 2, button + 2, left.saturating_sub(3), a.height.saturating_sub(button + 2)));

    // Categorie.
    let b = at(a, left + 2, 0, a.width - left - 2, a.height);
    f.render_widget(Line::from(vec![t!("● sempre  ", "● always  ").fg(Color::Green), Span::styled(t!("○ a caso  ", "○ random  "), dim()), t!("✕ mai", "✕ never").fg(Color::Red)]), at(b, 0, 0, b.width, 1));
    let b = at(b, 0, 2, b.width, b.height.saturating_sub(2));
    let h = b.height as usize;
    let cur = app.ex.row.saturating_sub(ROWS);
    let first = cur.saturating_sub(h / 2).min(app.ex.cats.len().saturating_sub(h));
    for i in first..app.ex.cats.len().min(first + h) {
        let (id, n) = (app.ex.cats[i].id.clone(), match app.ex.cats[i].kinds.len() { 0 => tf!("{:>4} file", "{:>4} files", app.ex.cats[i].files.len()), n => tf!("{n:>4} tipi", "{n:>4} types") });
        let r = at(b, 0, (i - first) as u16, b.width.min(44), 1);
        let sel = app.ex.row == ROWS + i;
        app.hits.push((r, Act::Ex(ExAct::Cycle(i))));
        let mark = if s.always.contains(&id) {
            "● ".fg(Color::Green)
        } else if s.never.contains(&id) {
            "✕ ".fg(Color::Red)
        } else {
            Span::styled("○ ", dim())
        };
        let name = Span::from(format!("{:<20}", cut(&crate::nomi::category(&id), 20)));
        let line = Line::from(vec![if sel { "▌".fg(ACCENT) } else { " ".into() }, mark, if sel { name.bold() } else { name }, Span::styled(n, dim())]);
        f.render_widget(line, r);
        put(f, app, r, 34, 0, t!(" ascolta ", " listen ").fg(ACCENT), Some(Act::Ex(ExAct::Listen(i))));
        // Nell'ascolto di prova, il tipo (la razza) che si sente.
        if let Some(k) = app.ex.preview_kind(&id) {
            put(f, app, at(b, 0, r.y - b.y, b.width, 1), 44, 0, k.fg(ACCENT), None);
        }
    }
}

// ---------------------------------------------------------------- mappa

/// Colonne e righe per grado.
fn scale(r: Rect, l: Listen) -> (f32, f32) {
    (r.width.saturating_sub(1).max(1) as f32 / 2.0 / l.side(), r.height.saturating_sub(1).max(1) as f32 / (HIGH - LOW))
}

/// «Cani · Beagle».
fn with_kind(id: &str, kind: Option<String>) -> String {
    kind.map_or_else(|| crate::nomi::category(id), |k| format!("{} · {k}", crate::nomi::category(id)))
}

struct Dot {
    name: String,
    place: Place,
    style: Style,
}

/// Mappa come la vede chi ascolta: al centro quello che ha davanti, in alto i suoni alti; ai bordi, i lati o (in
/// cuffia) dietro.
fn sky(f: &mut Frame, r: Rect, l: Listen, dots: &[Dot]) {
    if r.width < 10 || r.height < 5 {
        return;
    }
    let (sx, sy) = scale(r, l);
    let cell = |p: Place| -> Option<(u16, u16)> {
        let (x, y) = (((p.az + l.side()) * sx).round(), ((HIGH - p.el) * sy).round());
        (x >= 0.0 && y >= 0.0 && x < r.width as f32 && y < r.height as f32).then_some((x as u16, y as u16))
    };
    // Una riga all'altezza delle orecchie e una colonna per davanti (in cuffia anche per i lati).
    let (mx, my) = cell(Place { az: 0.0, el: 0.0 }).unwrap_or_default();
    for x in (0..r.width).step_by(2) {
        f.render_widget(Span::styled("·", dim()), at(r, x, my, 1, 1));
    }
    for az in [-90.0, 0.0, 90.0] {
        for y in 0..r.height {
            if (l == Listen::Cuffie || az == 0.0) && let Some((x, _)) = cell(Place { az, el: 0.0 }) {
                f.render_widget(Span::styled("·", dim()), at(r, x, y, 1, 1));
            }
        }
    }
    let mut word = |x: u16, y: u16, s: &str| f.render_widget(Span::styled(s.to_string(), dim()), at(r, x, y, s.chars().count() as u16, 1));
    word(0, 0, t!("alto", "high"));
    word(0, r.height - 1, t!("basso", "low"));
    if l == Listen::Cuffie {
        word(0, my, t!("dietro", "behind"));
    }
    f.render_widget("+".fg(ACCENT), at(r, mx, my, 1, 1));
    // Celle occupate: riga, prima e ultima colonna. Prima tutti i punti, poi i nomi dove c'è posto.
    let mut used: Vec<(u16, u16, u16)> = dots.iter().filter_map(|d| cell(d.place)).map(|(x, y)| (y, x, x)).collect();
    for d in dots {
        let Some((x, y)) = cell(d.place) else { continue };
        let name = cut(&d.name, 30);
        let w = name.chars().count() as u16;
        let (right, left) = (Some(x + 2), x.checked_sub(w + 1));
        // Il nome va verso l'esterno; se no dall'altra parte, se no nella riga sopra o sotto.
        let sides = if d.place.az < 0.0 { [left, right] } else { [right, left] };
        let rows = [Some(y), y.checked_sub(1), Some(y + 1)];
        let spots: Vec<(u16, u16)> = rows.into_iter().flatten().flat_map(|y| sides.into_iter().flatten().map(move |x| (x, y))).filter(|(x, y)| x + w <= r.width && *y < r.height).collect();
        let free = |(from, row): &(u16, u16)| used.iter().all(|u| u.0 != *row || from + w < u.1 || *from > u.2 + 1);
        let own = |(from, row): &(u16, u16)| *row == y && used.iter().all(|u| u.0 != y || (u.1, u.2) == (x, x) || from + w < u.1 || *from > u.2 + 1);
        f.render_widget(Span::styled("●", d.style), at(r, x, y, 1, 1));
        if let Some((nx, ny)) = spots.iter().find(|s| own(s) || free(s)).or(spots.first()).copied() {
            used.push((ny, nx, nx + w - 1));
            f.render_widget(Span::styled(name, d.style), at(r, nx, ny, w, 1));
        }
    }
}

fn map(f: &mut Frame, app: &mut App, a: Rect) {
    let s = app.prefs.att.clone();
    let x = put(f, app, a, 0, 0, t!("Posizioni", "Positions").bold(), None);
    let x = put(f, app, a, x + 2, 0, Span::styled(if s.listen == Listen::Casse { t!("davanti a te (casse)", "in front of you (speakers)") } else { t!("tutto intorno (cuffie)", "all around (headphones)") }, dim()), None);
    let x = put(f, app, a, x + 2, 0, t!(" tutte a caso ", " all random ").fg(ACCENT), Some(Act::Ex(ExAct::FreeAll)));
    put(f, app, a, x + 1, 0, t!(" chiudi (m) ", " close (m) ").fg(ACCENT), Some(Act::Ex(ExAct::Map)));
    let b = at(a, 0, 2, 24, a.height.saturating_sub(2));
    let h = b.height as usize;
    let cur = app.ex.row.saturating_sub(ROWS);
    let first = cur.saturating_sub(h / 2).min(app.ex.cats.len().saturating_sub(h));
    let (mut dots, mut top) = (vec![], None);
    for i in 0..app.ex.cats.len() {
        let id = app.ex.cats[i].id.clone();
        let (place, sel) = (s.place(&app.ex.cats[i]), i == cur);
        let style = if sel && app.ex.grab { chosen() } else if sel { Style::new().fg(ACCENT).bold() } else { Style::new() };
        if let Some(place) = place {
            let dot = Dot { name: with_kind(&id, app.ex.preview_kind(&id)), place, style };
            // La scelta per ultima, sopra le altre.
            if sel { top = Some(dot) } else { dots.push(dot) }
        }
        if (first..first + h).contains(&i) {
            let r = at(b, 0, (i - first) as u16, b.width, 1);
            let mark = if place.is_some() { "◆ ".fg(ACCENT) } else { Span::styled("○ ", dim()) };
            f.render_widget(Line::from(vec![if sel { "▌".fg(ACCENT) } else { " ".into() }, mark, Span::styled(cut(&crate::nomi::category(&id), 20), style)]), r);
            app.hits.push((r, Act::Ex(ExAct::Select(ROWS + i))));
        }
    }
    dots.extend(top);
    let r = at(a, 26, 2, a.width.saturating_sub(26), a.height.saturating_sub(2));
    sky(f, r, s.listen, &dots);
    app.hits.push((r, Act::Ex(ExAct::Put(r))));
}

fn running(f: &mut Frame, app: &mut App, a: Rect) {
    let State::Running(s) = &app.ex.state else { return };
    let t = s.shared.seconds();
    let paused = s.shared.paused.load(Relaxed);
    let now = s.plan.steps.iter().rev().find(|p| p.at <= t);
    let phase = now.map_or(Phase::Selective, |p| p.phase);
    let name = match now {
        _ if paused => t!("in pausa", "paused").into(),
        Some(p) => match (p.target, p.say) {
            (Some(i), _) => s.kind(i).unwrap_or_else(|| s.name(i)),
            (_, Say::All) => t!("tutti insieme", "all together").into(),
            _ => String::new(),
        },
        None => String::new(),
    };
    let left = (s.plan.seconds - t).max(0.0) as u64;
    let part = (t / s.plan.seconds).clamp(0.0, 1.0);

    let phases = [(Phase::Selective, t!("selettiva", "selective")), (Phase::Switching, t!("alternanza", "switching")), (Phase::Divided, t!("divisa", "divided"))];
    let mut l: Vec<Span> = vec![];
    for (p, n) in phases {
        l.push(if p == phase { Span::from(n).bold() } else { Span::styled(n, dim()) });
        l.push("   ".into());
    }
    l.pop();
    f.render_widget(Line::from(l).alignment(Alignment::Center), at(a, 0, 0, a.width, 1));
    // Il punto da fissare: fermo, sempre nello stesso posto.
    let mid = a.height / 2;
    if app.ex.map {
        let target = now.and_then(|p| p.target);
        let dots: Vec<Dot> = s.cats.iter().zip(&s.places).enumerate().map(|(i, (_, p))| Dot { name: s.name(i), place: *p, style: if target == Some(i) { chosen() } else { dim() } }).collect();
        sky(f, at(a, 0, 2, a.width, a.height.saturating_sub(6)), app.prefs.att.listen, &dots);
    } else {
    f.render_widget(Line::from("●".fg(ACCENT)).alignment(Alignment::Center), at(a, 0, mid, a.width, 1));
    f.render_widget(Line::from(Span::styled(name, dim())).alignment(Alignment::Center), at(a, 0, mid + 2, a.width, 1));
    }
    let w = a.width.saturating_sub(8);
    let full = (w as f64 * part) as usize;
    f.render_widget(
        Line::from(vec!["━".repeat(full).fg(ACCENT), Span::styled("─".repeat(w as usize - full), dim()), Span::styled(format!("  {}:{:02}", left / 60, left % 60), dim())]),
        at(a, 0, a.height - 3, a.width, 1),
    );
    let x = put(f, app, a, 0, a.height - 1, if paused { t!(" Riprendi (spazio) ", " Resume (space) ") } else { t!(" Pausa (spazio) ", " Pause (space) ") }.into(), Some(Act::Ex(ExAct::Pause)));
    let x = put(f, app, a, x + 1, a.height - 1, t!(" Termina (esc) ", " Stop (esc) ").into(), Some(Act::Ex(ExAct::Stop)));
    let x = put(f, app, a, x + 1, a.height - 1, t!(" Mappa (m) ", " Map (m) ").into(), Some(Act::Ex(ExAct::Map)));
    let v = app.prefs.att.volume;
    let x = put(f, app, a, x + 2, a.height - 1, " − ".fg(ACCENT), Some(Act::Ex(ExAct::Change(5, -1))));
    let x = put(f, app, a, x, a.height - 1, Span::styled(format!("volume {v}%"), Style::new().add_modifier(Modifier::DIM)), None);
    put(f, app, a, x, a.height - 1, " + ".fg(ACCENT), Some(Act::Ex(ExAct::Change(5, 1))));
}

const _: () = assert!(LEVELS[LEVELS.len() - 1].0 <= MAX_SOUNDS);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::att::Rng;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn nomi_leggibili_sulla_mappa() {
        let names = ["Cani · Golden retriever", "Fuoco", "Rane", "Campanelle a vento", "Scrittura a mano", "Voce femminile", "Treno", "Sega", "Passi", "Gatti", "Onde del mare", "Martello", "Uccelli", "Pioggia"];
        let mut bad = 0;
        for seed in 1..200u64 {
            let ids = ["cani", "fuoco", "rane", "campanelle-a-vento", "scrittura-a-mano", "voce-femminile", "treno", "sega", "passi", "gatti", "onde-del-mare", "martello", "uccelli", "pioggia"];
            let places = glance_att::spazio::places(&[None; 14], &ids.map(|id| glance_att::altezze::range(id, "")), Listen::Casse, &mut Rng::new(seed * 7919));
            let dots: Vec<Dot> = names.iter().zip(places).map(|(n, place)| Dot { name: n.to_string(), place, style: Style::new() }).collect();
            let mut t = Terminal::new(TestBackend::new(110, 26)).unwrap();
            t.draw(|f| sky(f, f.area(), Listen::Casse, &dots)).unwrap();
            let b = t.backend().buffer().clone();
            let text: Vec<String> = (0..26).map(|y| (0..110).map(|x| b[(x, y)].symbol()).collect()).collect();
            bad += names.iter().filter(|n| !text.iter().any(|l| l.contains(*n))).count();
        }
        assert!(bad <= 5, "nomi coperti: {bad} su 2800");
    }
}
