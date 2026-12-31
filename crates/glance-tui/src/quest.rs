//! Scheda Main Quest: l'obiettivo principale, con le tappe divise in colonne e quelle della colonna scelta come fermate di una metro. Nome, unità, colonne
//! e tappe li decide chi la usa, da qui o con un file di testo (`glance quest export` / `import`).

use crate::app::{Act, App};
use crate::series::number;
use crate::ui::{ACCENT, at, chosen, cut, dim, put, window_box};
use chrono::{Datelike, NaiveDate};
use glance_core::{t, tf};
use glance_data::quest::{Quest, Step, progress};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

const DONE: Color = Color::Green;
const PLANNED: Color = Color::Yellow;
/// Larghezza minima di una colonna.
const COL_W: u16 = 26;

#[derive(Clone, PartialEq, Debug)]
pub enum QAct {
    /// Sceglie la tappa; ritoccarla la apre.
    Pick(usize),
    Toggle,
    New,
    Edit,
    /// Nome e unità della quest.
    Setup,
    Delete,
    Undo,
    /// Sposta la tappa, se è da fare, prima o dopo le altre da fare della sua colonna.
    Move(isize),
    Field(usize),
    FormDone,
    Save,
    Cancel,
}

/// Quello che si sta scrivendo: una tappa (con l'id, `None` = nuova) o la quest.
pub struct Form {
    step: Option<Option<String>>,
    pub fields: Vec<String>,
    done: bool,
    pub at: usize,
}

const NAME: usize = 0;
const GROUP: usize = 1;
const WEIGHT: usize = 2;
const DATE: usize = 3;
const RESULT: usize = 4;
/// La riga "fatta" del modulo di una tappa, dopo i campi di testo.
const CHECK: usize = 5;

impl Form {
    fn rows(&self) -> usize {
        if self.step.is_some() { CHECK + 1 } else { 2 }
    }

    fn max(&self) -> usize {
        match (self.step.is_some(), self.at) {
            (_, NAME) => 100,
            (true, GROUP) => 40,
            _ => 12,
        }
    }

    pub fn write(&mut self, s: &str) {
        let max = self.max();
        if let Some(f) = self.fields.get_mut(self.at) {
            let room = max.saturating_sub(f.chars().count());
            f.extend(s.chars().filter(|c| !c.is_control()).take(room));
        }
    }
}

#[derive(Default)]
pub struct State {
    /// Posto della tappa scelta.
    pub sel: usize,
    pub form: Option<Form>,
    undo: Option<Quest>,
}

impl State {
    /// Vault chiuso: niente di decifrato resta in giro.
    pub fn forget(&mut self) {
        (self.form, self.undo) = (None, None);
    }
}

pub fn parse_day(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    ["%Y-%m-%d", "%d/%m/%Y"].iter().find_map(|f| NaiveDate::parse_from_str(s, f).ok()).filter(|d| (1900..2200).contains(&d.year()))
}

fn day(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn weight(v: f64) -> String {
    number(v, if v.fract() == 0.0 { 0 } else { 1 })
}

fn quest(app: &App) -> Option<&Quest> {
    app.snap.as_ref()?.quest.as_ref()
}

/// Salva la quest cambiata da `f`; la versione di prima resta per l'annulla.
fn change(app: &mut App, f: impl FnOnce(&mut Quest)) -> bool {
    let Some(old) = quest(app).cloned() else { return false };
    let mut q = old.clone();
    f(&mut q);
    if !app.save_quest(q) {
        return false;
    }
    app.quest.undo = Some(old);
    true
}

pub fn act(app: &mut App, a: QAct, at: Position) {
    // Senza quest letta (vault chiuso o file illeggibile) non si tocca niente.
    let Some(q) = quest(app) else { return };
    let step = q.steps.get(app.quest.sel).cloned();
    let n = q.steps.len();
    match a {
        QAct::Pick(i) if i == app.quest.sel => act(app, QAct::Edit, at),
        QAct::Pick(i) => app.quest.sel = i.min(n.saturating_sub(1)),
        QAct::Toggle => {
            let Some(s) = step else { return };
            let (today, i) = (app.today(), app.quest.sel);
            let ok = change(app, |q| {
                let s = &mut q.steps[i];
                s.done = !s.done;
                // Una data prevista ancora da venire non è il giorno in cui si è fatta.
                if s.done && s.date.is_none_or(|d| d > today) {
                    s.date = Some(today);
                }
            });
            if ok {
                app.say(&if s.done { tf!("{}: da fare · u annulla", "{}: to do · u undo", s.name) } else { tf!("{}: fatta! invio per data e risultato · u annulla", "{}: done! enter for date and result · u undo", s.name) }, false);
            }
        }
        QAct::New => {
            // Nella colonna di quella scelta, con lo stesso peso se le tappe non si pesano.
            let group = step.map_or(String::new(), |s| s.group);
            app.quest.form = Some(Form { step: Some(None), fields: vec![String::new(), group, "1".into(), String::new(), String::new()], done: false, at: 0 });
        }
        QAct::Edit => {
            let Some(s) = step else { return act(app, QAct::New, at) };
            let fields = vec![s.name, s.group, s.weight.to_string().replace('.', t!(",", ".")), s.date.map_or(String::new(), day), s.result];
            app.quest.form = Some(Form { step: Some(Some(s.id)), fields, done: s.done, at: 0 });
        }
        QAct::Setup => app.quest.form = Some(Form { step: None, fields: vec![q.name.clone(), q.unit.clone()], done: false, at: 0 }),
        QAct::Delete => {
            let Some(s) = step else { return };
            let i = app.quest.sel;
            if change(app, |q| drop(q.steps.remove(i))) {
                app.quest.sel = i.min(n.saturating_sub(2));
                app.say(&tf!("«{}» eliminata · u annulla", "\"{}\" deleted · u undo", s.name), false);
            }
        }
        QAct::Undo => match app.quest.undo.take() {
            Some(old) => {
                if app.save_quest(old.clone()) {
                    app.quest.sel = app.quest.sel.min(old.steps.len().saturating_sub(1));
                    app.say(t!("annullato", "undone"), false);
                } else {
                    app.quest.undo = Some(old);
                }
            }
            None => app.say(t!("niente da annullare", "nothing to undo"), false),
        },
        QAct::Move(by) => {
            let sel = app.quest.sel;
            if step.is_some_and(|s| s.done) {
                return app.say(t!("quelle fatte stanno in ordine di data", "the done ones are in order of date"), false);
            }
            let (c, k) = place(q, sel);
            let other = lines(q).get(c).and_then(|g| g.1.get(k.checked_add_signed(by)?).copied()).filter(|o| !q.steps[*o].done);
            if let Some(o) = other && change(app, |q| q.steps.swap(sel, o)) {
                app.quest.sel = o;
            }
        }
        QAct::Field(i) => {
            if let Some(f) = &mut app.quest.form {
                f.at = i.min(f.rows() - 1);
            }
        }
        QAct::FormDone => {
            if let Some(f) = &mut app.quest.form {
                (f.done, f.at) = (!f.done, CHECK);
            }
        }
        QAct::Cancel => app.quest.form = None,
        QAct::Save => save_form(app),
    }
}

fn save_form(app: &mut App) {
    let Some(f) = app.quest.form.take() else { return };
    let text = |i: usize| f.fields[i].trim().to_string();
    let Some(id) = f.step.clone() else {
        change(app, |q| (q.name, q.unit) = (text(0), text(1)));
        return;
    };
    let today = app.today();
    let date = parse_day(&text(DATE));
    let w = if text(WEIGHT).is_empty() { Some(1.0) } else { text(WEIGHT).replace(',', ".").parse::<f64>().ok().filter(|v| (0.0..=1e6).contains(v)) };
    // Il campo sbagliato resta aperto, con quello che si era scritto.
    let bad = if text(NAME).is_empty() {
        Some((NAME, t!("serve un nome", "a name is needed")))
    } else if w.is_none() {
        Some((WEIGHT, t!("peso non valido", "invalid weight")))
    } else if date.is_none() && !text(DATE).is_empty() {
        Some((DATE, t!("data non valida: 28/07/2027", "invalid date: 28/07/2027")))
    } else if f.done && date.is_some_and(|d| d > today) {
        Some((DATE, t!("è fatta, ma la data deve ancora venire", "it is done, but the date is in the future")))
    } else {
        None
    };
    if let Some((i, e)) = bad {
        app.say(e, true);
        app.quest.form = Some(Form { at: i, ..f });
        return;
    }
    let mut s = Step { id: String::new(), name: text(NAME), group: text(GROUP), weight: w.unwrap_or(1.0), done: f.done, date, result: text(RESULT) };
    let mut sel = app.quest.sel;
    let ok = change(app, |q| match id.and_then(|id| q.steps.iter().position(|x| x.id == id)) {
        Some(i) => {
            s.id = q.steps[i].id.clone();
            q.steps[i] = s;
            sel = i;
        }
        // Nuova, o eliminata intanto da un altro dispositivo.
        None => {
            s.id = q.free_id();
            q.steps.push(s);
            sel = q.steps.len() - 1;
        }
    });
    if ok {
        app.quest.sel = sel;
    } else {
        app.quest.form = Some(f);
    }
}

/// Tasti del modulo aperto.
pub fn form_key(app: &mut App, k: KeyEvent) {
    let pos = Position::default();
    let Some(f) = &mut app.quest.form else { return };
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let check = f.step.is_some() && f.at == CHECK;
    let n = f.rows();
    match k.code {
        KeyCode::Enter => act(app, QAct::Save, pos),
        KeyCode::Esc => act(app, QAct::Cancel, pos),
        KeyCode::Down | KeyCode::Tab => f.at = (f.at + 1) % n,
        KeyCode::Up | KeyCode::BackTab => f.at = (f.at + n - 1) % n,
        KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if check => f.done = !f.done,
        KeyCode::Backspace if !check => drop(f.fields[f.at].pop()),
        KeyCode::Char('u') if ctrl && !check => f.fields[f.at].clear(),
        KeyCode::Char(c) if !ctrl && !check => f.write(c.encode_utf8(&mut [0; 4])),
        _ => {}
    }
}

/// Tasti della scheda; vero se il tasto è stato usato qui.
pub fn key(app: &mut App, c: KeyCode) -> bool {
    let a = match c {
        KeyCode::Left => return side(app, -1),
        KeyCode::Right => return side(app, 1),
        KeyCode::Home => return vertical(app, -9999),
        KeyCode::End => return vertical(app, 9999),
        KeyCode::Char(' ') => QAct::Toggle,
        KeyCode::Enter => QAct::Edit,
        KeyCode::Char('n') => QAct::New,
        KeyCode::Char('i') => QAct::Setup,
        KeyCode::Char('u') => QAct::Undo,
        KeyCode::Char(',') => QAct::Move(-1),
        KeyCode::Char('.') => QAct::Move(1),
        KeyCode::Delete => QAct::Delete,
        _ => return false,
    };
    act(app, a, Position::default());
    true
}

/// Le colonne con le tappe nell'ordine in cui si percorrono: le fatte per data, poi quelle da fare come le ha messe chi usa la quest.
fn lines(q: &Quest) -> Vec<(&str, Vec<usize>)> {
    let mut g = q.groups();
    for (_, ids) in &mut g {
        ids.sort_by_key(|i| {
            let s = &q.steps[*i];
            (!s.done, s.date.filter(|_| s.done))
        });
    }
    g
}

/// La prossima tappa: la prima da fare della prima colonna non finita.
pub fn next(q: &Quest) -> Option<usize> {
    lines(q).iter().flat_map(|g| &g.1).copied().find(|i| !q.steps[*i].done)
}

/// Colonna e riga della tappa scelta.
fn place(q: &Quest, sel: usize) -> (usize, usize) {
    lines(q).iter().enumerate().find_map(|(c, g)| Some((c, g.1.iter().position(|i| *i == sel)?))).unwrap_or((0, 0))
}

fn go(app: &mut App, dc: isize, dr: isize) -> bool {
    let sel = quest(app).and_then(|q| {
        let (c, r) = place(q, app.quest.sel);
        let groups = lines(q);
        let g = &groups.get(c.saturating_add_signed(dc).min(groups.len().checked_sub(1)?))?.1;
        g.get(r.saturating_add_signed(dr).min(g.len() - 1)).copied()
    });
    app.quest.sel = sel.unwrap_or(0);
    true
}

pub fn vertical(app: &mut App, by: isize) -> bool {
    go(app, 0, by)
}

fn side(app: &mut App, by: isize) -> bool {
    go(app, by, 0)
}

// ---------------------------------------------------------------- disegno

/// Giorno di una tappa: quando è stata fatta, o quello previsto se non è già passato.
fn on_line(s: &Step, today: NaiveDate) -> Option<NaiveDate> {
    s.date.filter(|d| if s.done { *d <= today } else { *d >= today })
}

fn bar(done: f64, total: f64, w: u16) -> Line<'static> {
    let k = if total > 0.0 { done / total } else { 0.0 };
    // Piena solo se è finita davvero, vuota solo se non è cominciata.
    let mut n = (k * f64::from(w)).round() as u16;
    if done > 0.0 && w > 1 {
        n = n.max(1);
    }
    if done < total {
        n = n.min(w.saturating_sub(1));
    }
    Line::from(vec!["━".repeat(n as usize).fg(DONE), Span::styled("─".repeat((w - n.min(w)) as usize), dim())])
}

pub fn draw(f: &mut Frame, app: &mut App, a: Rect) {
    let Some(q) = quest(app).cloned() else {
        let s = if app.loading || app.snap.is_none() { t!("Leggo i dati…", "Reading data…") } else { t!("La Main Quest non si è potuta leggere.", "The Main Quest could not be read.") };
        f.render_widget(Span::styled(s, dim()), a);
        return;
    };
    let today = app.today();
    let setup = t!("nome e unità (i)", "name and unit (i)");
    let sw = setup.chars().count() as u16;
    let title = if q.name.is_empty() { t!("La tua Main Quest", "Your Main Quest") } else { &q.name };
    put(f, app, a, 0, 0, Span::from(cut(title, a.width.saturating_sub(sw + 2) as usize)).bold(), Some(Act::Quest(QAct::Setup)));
    put(f, app, a, a.width.saturating_sub(sw), 0, setup.fg(ACCENT), Some(Act::Quest(QAct::Setup)));
    if q.steps.is_empty() {
        let s = t!(
            "Il tuo obiettivo principale, tappa per tappa: esami, capitoli, livelli, quello che vuoi.\nOgni tappa ha una colonna (es. «1° anno»), un peso, una data e un risultato, tutti facoltativi.\n\nTante tappe insieme: scrivile in un file, vedi `glance --help`.",
            "Your main goal, step by step: exams, chapters, levels, anything you want.\nEach step has a column (e.g. \"Year 1\"), a weight, a date and a result, all optional.\n\nMany steps at once: write them in a file, see `glance --help`."
        );
        f.render_widget(Paragraph::new(s).style(dim()).wrap(ratatui::widgets::Wrap { trim: false }), at(a, 0, 2, a.width, 8));
        put(f, app, a, 0, 11.min(a.height - 1), Span::styled(t!(" + prima tappa (n) ", " + first step (n) "), chosen()), Some(Act::Quest(QAct::New)));
        return;
    }
    app.quest.sel = app.quest.sel.min(q.steps.len() - 1);
    let sel = app.quest.sel;

    // Quanto manca.
    let (done, total) = progress(&q.steps);
    let n_done = q.steps.iter().filter(|s| s.done).count();
    let pct = if total > 0.0 { (done / total * 100.0).floor() } else { 0.0 };
    f.render_widget(bar(done, total, a.width - 6), at(a, 0, 1, a.width - 6, 1));
    f.render_widget(Span::from(format!("{pct:>4.0}%")).bold(), at(a, a.width - 5, 1, 5, 1));
    let steps = tf!("{n_done}/{} tappe", "{n_done}/{} steps", q.steps.len());
    let mut facts = vec![];
    if q.unit.is_empty() {
        facts.push(steps);
    } else {
        facts.push(format!("{}/{} {}", weight(done), weight(total), q.unit));
        facts.push(steps);
        facts.push(tf!("mancano {} {}", "{} {} to go", weight(total - done), q.unit));
    }
    if let Some(v) = q.average() {
        facts.push(tf!("media {}", "average {}", number(v, 1)));
    }
    let line = facts.join(" · ");
    f.render_widget(Line::from(line), at(a, 0, 2, a.width, 1));

    // In fondo la tappa scelta, per intero.
    let s = &q.steps[sel];
    let foot = at(a, 0, a.height - 2, a.width, 2);
    let mut info = vec![];
    if !s.group.is_empty() {
        info.push(s.group.clone());
    }
    if !q.unit.is_empty() {
        info.push(format!("{} {}", weight(s.weight), q.unit));
    }
    info.push(match (s.done, s.date) {
        (true, Some(d)) => tf!("fatta il {}", "done on {}", day(d)),
        (true, None) => t!("fatta", "done").into(),
        (false, Some(d)) if d >= today => tf!("prevista il {}", "planned for {}", day(d)),
        _ => t!("da fare", "to do").into(),
    });
    if s.done && !s.result.is_empty() {
        info.push(s.result.clone());
    }
    f.render_widget(Line::from(vec![Span::from(s.name.clone()).bold(), Span::styled(format!("  {}", info.join(" · ")), dim())]), foot);
    let mut x = 0;
    for (label, act) in [
        (if s.done { t!("da fare (spazio)", "to do (space)") } else { t!("✓ fatta (spazio)", "✓ done (space)") }, QAct::Toggle),
        (t!("modifica (invio)", "edit (enter)"), QAct::Edit),
        (t!("+ tappa (n)", "+ step (n)"), QAct::New),
    ] {
        x = put(f, app, foot, x, 1, label.fg(ACCENT), Some(Act::Quest(act))) + 3;
    }

    // In mezzo la linea della colonna scelta e, sotto, tutte le colonne, che se serve scorrono.
    let mid = at(a, 0, 4, a.width, a.height.saturating_sub(7));
    let rows = q.groups().iter().map(|g| g.1.len()).max().unwrap_or(0) as u16 + 2;
    let mh = match mid.height {
        0..13 => 0,
        13..20 => 8,
        h => h.saturating_sub(rows + 1).clamp(12, 14),
    };
    if mh > 0 {
        metro(f, app, at(mid, 0, 0, mid.width, mh), &q, today);
    }
    let y = if mh > 0 { mh + 1 } else { 0 };
    columns(f, app, at(mid, 0, y, mid.width, mid.height - y), &q, today);
}

/// Va a capo fra le parole in righe larghe `w`, al massimo `n`: quello che non ci sta finisce con «…».
fn wrap(s: &str, w: usize, n: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for word in s.split_whitespace() {
        match out.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= w => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.into()),
        }
    }
    if out.len() > n {
        let rest = out.split_off(n.max(1) - 1).join(" ");
        out.push(rest);
    }
    out.iter().map(|l| cut(l, w)).collect()
}

/// La colonna scelta come linea della metro: una riga lunga, e da ogni fermata un rametto, sopra o sotto, col pallino e il nome.
fn metro(f: &mut Frame, app: &mut App, a: Rect, q: &Quest, today: NaiveDate) {
    const MIN_DX: u16 = 10;
    let sel = app.quest.sel;
    let (col, pos) = place(q, sel);
    let groups = lines(q);
    let Some((name, ids)) = groups.get(col) else { return };
    // La prossima fermata di questa linea.
    let next = ids.iter().position(|i| !q.steps[*i].done);
    let name = if name.is_empty() { t!("Tappe", "Steps") } else { name };
    let mut x = put(f, app, a, 0, 0, Span::from(cut(name, a.width as usize / 3)).fg(ACCENT).bold(), None) + 3;
    if let Some(n) = next {
        let s = &q.steps[ids[n]];
        x = put(f, app, a, x, 0, Span::styled(t!("prossima fermata: ", "next stop: "), dim()), None);
        let when = on_line(s, today).map_or(String::new(), |d| match (d - today).num_days() {
            0 => t!(" · oggi", " · today").into(),
            1 => t!(" · domani", " · tomorrow").into(),
            n => tf!(" · fra {n} giorni", " · in {n} days"),
        });
        let room = (a.width.saturating_sub(x) as usize).saturating_sub(when.chars().count());
        put(f, app, a, x, 0, Span::from(cut(&s.name, room) + &when).fg(PLANNED).bold(), Some(Act::Quest(QAct::Pick(ids[n]))));
    } else {
        put(f, app, a, x, 0, t!("capolinea: tutte fatte", "end of the line: all done").fg(DONE), None);
    }

    // `side` righe sopra e altrettante sotto. I nomi vicini stanno su lati opposti, quindi ognuno ha due passi di spazio.
    let side = (a.height - 2) / 2;
    let rail = 1 + side;
    let n = ids.len() as u16;
    let shown = n.min(((a.width - 3) / MIN_DX).saturating_sub(1)).max(1);
    let dx = ((a.width - 3) / (shown + 1)).clamp(MIN_DX, 24);
    let first = (pos as u16).saturating_sub(shown / 2).min(n - shown);
    let x_of = |k: u16| 2 + (k - first) * dx;
    let end = x_of(first + shown - 1);
    let more = first + shown < n;
    // La riga lunga: verde fin dove si è arrivati, gialla verso la prossima, poi spenta.
    let here = next.unwrap_or(ids.len()) as u16;
    for c in 0..=(end + if more { dx - 3 } else { 0 }) {
        // Il tratto prima della fermata k appartiene a k.
        let k = first + c.saturating_sub(2).div_ceil(dx);
        let s = if k < here { "━".fg(DONE) } else if k == here { "━".fg(PLANNED) } else { Span::styled("─", dim()) };
        f.render_widget(s, at(a, c, rail, 1, 1));
    }
    if first > 0 {
        f.render_widget("‹".fg(ACCENT).bold(), at(a, 0, rail, 1, 1));
    }
    if more {
        f.render_widget("›".fg(ACCENT).bold(), at(a, end + dx - 2, rail, 1, 1));
    }
    let w = (2 * dx - 4).min(30);
    for k in first..first + shown {
        let i = ids[k as usize];
        let s = &q.steps[i];
        let x = x_of(k);
        let up = k % 2 == 0;
        let color = if s.done { DONE } else if k == here { PLANNED } else { Color::Reset };
        let branch = if color == Color::Reset { dim() } else { Style::new().fg(color) };
        let joint = match (up, k <= here) {
            (true, true) => "┷",
            (false, true) => "┯",
            (true, false) => "┴",
            (false, false) => "┬",
        };
        f.render_widget(Span::styled(joint, branch), at(a, x, rail, 1, 1));
        let dot = if up { 1 } else { rail + side };
        for y in if up { 2..rail } else { rail + 1..dot } {
            f.render_widget(Span::styled("│", branch), at(a, x, y, 1, 1));
        }
        let mark = if s.done { "●" } else if k == here { "◉" } else { "○" };
        f.render_widget(Span::styled(mark, branch.add_modifier(Modifier::BOLD)), at(a, x, dot, 1, 1));

        // Il nome e, sotto, voto o data o peso: accanto al rametto, contro il pallino.
        let mut text = wrap(&s.name, w as usize, side as usize - 1);
        let extra = if s.done {
            s.result.clone()
        } else if let Some(d) = on_line(s, today) {
            d.format("%d/%m").to_string()
        } else if q.unit.is_empty() {
            String::new()
        } else {
            format!("{} {}", weight(s.weight), q.unit)
        };
        let names = text.len();
        if !extra.is_empty() {
            text.push(cut(&extra, w as usize));
        }
        let top = if up { 1 } else { rail + side + 1 - text.len() as u16 };
        let st = if i == sel { chosen() } else if k == here { Style::new().fg(PLANNED).bold() } else { Style::new() };
        for (y, l) in text.iter().enumerate() {
            f.render_widget(Span::styled(l.clone(), if y < names { st } else { dim() }), at(a, x + 2, top + y as u16, w, 1));
        }
        let y = if up { 1 } else { rail + 1 };
        app.hits.push((at(a, x, y, w + 2, side), Act::Quest(QAct::Pick(i))));
    }
}

fn columns(f: &mut Frame, app: &mut App, a: Rect, q: &Quest, today: NaiveDate) {
    let groups = lines(q);
    let sel = app.quest.sel;
    let (col, row) = place(q, sel);
    let shown = ((a.width + 2) / (COL_W + 2)).clamp(1, groups.len() as u16);
    let w = ((a.width + 2) / shown - 2).min(48);
    let shown = shown as usize;
    let first = col.saturating_sub(shown / 2).min(groups.len() - shown);
    for (k, (name, ids)) in groups.iter().enumerate().skip(first).take(shown) {
        let r = at(a, (k - first) as u16 * (w + 2), 0, w, a.height);
        let (done, total) = progress(ids.iter().map(|i| &q.steps[*i]));
        // Se le colonne non ci stanno tutte, una freccia dice da che parte continuano.
        let (before, after) = (k == first && first > 0, k == first + shown - 1 && k + 1 < groups.len());
        let count = format!("{}/{}{}", weight(done), weight(total), if after { " ›" } else { "" });
        let cw = count.chars().count() as u16;
        let title = if name.is_empty() { t!("Tappe", "Steps") } else { name };
        let title = format!("{}{title}", if before { "‹ " } else { "" });
        let title = Span::from(cut(&title, w.saturating_sub(cw + 1) as usize)).bold();
        f.render_widget(if k == col { title.fg(ACCENT) } else { title }, at(r, 0, 0, w, 1));
        f.render_widget(Span::styled(count, dim()), at(r, w.saturating_sub(cw), 0, cw, 1));
        f.render_widget(bar(done, total, w), at(r, 0, 1, w, 1));

        let list = at(r, 0, 2, w, a.height.saturating_sub(2));
        let h = list.height as usize;
        // Tagliata: l'ultima riga conta quelle fuori vista.
        let fit = if ids.len() > h { h.saturating_sub(1).max(1) } else { h };
        let from = if k == col { (row + 1).saturating_sub(fit) } else { 0 };
        for (y, i) in ids.iter().enumerate().skip(from).take(fit) {
            let s = &q.steps[*i];
            let line = at(list, 0, (y - from) as u16, w, 1);
            let planned = !s.done && on_line(s, today).is_some();
            let (dot, color) = if s.done { ("● ", DONE) } else if planned { ("○ ", PLANNED) } else { ("○ ", Color::Reset) };
            let end = match s.date {
                _ if s.done => s.result.clone(),
                Some(d) if planned => d.format("%d/%m").to_string(),
                _ if q.unit.is_empty() => String::new(),
                _ => weight(s.weight),
            };
            let ew = end.chars().count();
            let room = (w as usize).saturating_sub(3 + ew);
            let name = format!("{:<room$}", cut(&s.name, room));
            let mut st = Style::new();
            if *i == sel {
                st = chosen();
            } else if !s.done && !planned {
                st = dim();
            }
            let end = if *i == sel { Span::styled(format!(" {end}"), st) } else if s.done { format!(" {end}").bold() } else { Span::styled(format!(" {end}"), st.fg(color)) };
            f.render_widget(Line::from(vec![dot.fg(color), Span::styled(name, st), end]), line);
            app.hits.push((line, Act::Quest(QAct::Pick(*i))));
        }
        let hidden = ids.len().saturating_sub(fit);
        if hidden > 0 && h > 1 {
            f.render_widget(Span::styled(tf!("  … altre {hidden}", "  … {hidden} more"), dim()), at(list, 0, list.height - 1, w, 1));
        }
    }
}

pub fn draw_form(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(form) = &app.quest.form else { return };
    let (cur, done, step, fields) = (form.at, form.done, form.step.is_some(), form.fields.clone());
    let title = match &form.step {
        None => t!("La tua Main Quest", "Your Main Quest"),
        Some(None) => t!("Nuova tappa", "New step"),
        Some(Some(_)) => t!("Tappa", "Step"),
    };
    let labels: &[(&str, &str)] = if step {
        &[
            (t!("Nome", "Name"), ""),
            (t!("Colonna", "Column"), t!("es. 1° anno", "e.g. Year 1")),
            (t!("Peso", "Weight"), t!("quanto vale", "how much it counts")),
            (t!("Data", "Date"), t!("28/07/2027, fatta o prevista", "28/07/2027, done or planned")),
            (t!("Risultato", "Result"), t!("es. 28", "e.g. 28")),
        ]
    } else {
        &[(t!("Nome", "Name"), ""), (t!("Unità", "Unit"), t!("dei pesi, es. CFU, km, pagine", "of the weights, e.g. credits, km, pages"))]
    };
    let rows = labels.len() as u16 + u16::from(step);
    let a = window_box(f, app, area, 62, rows + 6, title);
    const X: u16 = 11;
    let room = a.width.saturating_sub(X + 1) as usize;
    for (i, ((label, hint), text)) in labels.iter().zip(&fields).enumerate() {
        let y = i as u16;
        put(f, app, a, 0, y, if i == cur { label.fg(ACCENT).bold() } else { Span::styled(*label, dim()) }, None);
        // Se non ci sta si vede la fine, dove si scrive.
        let skip = text.chars().count().saturating_sub(room);
        let mut line = vec![Span::from(text.chars().skip(skip).collect::<String>())];
        if i == cur {
            line.push("▏".fg(ACCENT));
        }
        if text.is_empty() {
            line.push(Span::styled(*hint, dim()));
        }
        f.render_widget(Line::from(line), at(a, X, y, a.width - X, 1));
        app.hits.push((at(a, 0, y, a.width, 1), Act::Quest(QAct::Field(i))));
    }
    if step {
        let y = CHECK as u16;
        let label = t!("Fatta", "Done");
        put(f, app, a, 0, y, if cur == CHECK { label.fg(ACCENT).bold() } else { Span::styled(label, dim()) }, None);
        let st = if cur == CHECK { Style::new().fg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::new() };
        put(f, app, a, X, y, Span::styled(if done { t!("● sì", "● yes") } else { "○ no" }, st), None);
        app.hits.push((at(a, 0, y, a.width, 1), Act::Quest(QAct::FormDone)));
    }
    let x = put(f, app, a, 0, rows + 1, Span::styled(t!(" Salva (invio) ", " Save (enter) "), chosen()), Some(Act::Quest(QAct::Save)));
    let x = put(f, app, a, x + 1, rows + 1, t!(" Annulla (esc) ", " Cancel (esc) ").into(), Some(Act::Quest(QAct::Cancel)));
    put(f, app, a, x + 1, rows + 1, Span::styled(t!("↑↓ campo", "↑↓ field"), dim()), None);
}

// ---------------------------------------------------------------- file di testo

/// La quest come file da modificare a mano: senza id né data di modifica, che si rifanno all'importazione.
pub fn to_text(q: &Quest) -> anyhow::Result<String> {
    let mut v = toml::Table::try_from(q)?;
    v.remove("format");
    v.remove("updated");
    if let Some(toml::Value::Array(steps)) = v.get_mut("steps") {
        steps.iter_mut().filter_map(|s| s.as_table_mut()).for_each(|s| drop(s.remove("id")));
    }
    Ok(toml::to_string_pretty(&v)?)
}

pub fn from_text(s: &str) -> anyhow::Result<Quest> {
    let mut v: toml::Table = toml::from_str(s)?;
    v.insert("format".into(), 1.into());
    v.insert("updated".into(), 0.into());
    let mut q: Quest = v.try_into()?;
    q.fill_ids();
    q.check()?;
    Ok(q)
}
