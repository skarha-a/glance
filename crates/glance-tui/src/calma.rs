//! Scheda Esercizi: respiro lento e meditazione (impostazioni e sessione). Il motore è `glance_att::calma`.

use crate::app::{Act, App};
use crate::esercizi::{ExAct, Pick};
use crate::ui::{ACCENT, at, chosen, dim, put};
use glance_att::audio::{Output, SPEAKERS, Shared};
use glance_att::calma::{BACKGROUNDS, Breath, Exercise, Settings, lungs};
use glance_att::registro::Log;
use glance_core::{t, tf};
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

pub struct Run {
    pub _out: Output,
    pub shared: Arc<Shared>,
    pub seconds: f64,
    pub breaths: Vec<Breath>,
    pub log: Log,
}

/// Righe delle impostazioni, dall'alto.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Minutes,
    Rate,
    Inhale,
    Tone,
    Words,
    Reminders,
    Background,
    Volume,
    Voice,
    Speaker,
}

pub fn rows(p: Pick) -> &'static [Row] {
    match p {
        Pick::Breath => &[Row::Minutes, Row::Rate, Row::Inhale, Row::Tone, Row::Words, Row::Background, Row::Volume, Row::Voice, Row::Speaker],
        _ => &[Row::Minutes, Row::Words, Row::Reminders, Row::Background, Row::Volume, Row::Voice, Row::Speaker],
    }
}

pub fn change(s: &mut Settings, r: Row, by: i32) {
    let step = |v: u32, k: i32| v.saturating_add_signed(by * k);
    let turn = |all: &[&str], v: &str| all[(all.iter().position(|x| *x == v).unwrap_or(0) as i32 + by).rem_euclid(all.len() as i32) as usize].to_string();
    match r {
        Row::Minutes => s.minutes = step(s.minutes, if s.exercise == Exercise::Breath { 1 } else { 5 }),
        Row::Rate => s.rate = step(s.rate, 5),
        Row::Inhale => s.inhale = step(s.inhale, 5),
        Row::Tone => s.tone = !s.tone,
        Row::Words => s.words = !s.words,
        Row::Reminders => s.reminders = step(s.reminders, 1),
        Row::Background => s.background = turn(&BACKGROUNDS, &s.background),
        Row::Volume => s.volume = step(s.volume, 5),
        Row::Voice => s.voice = turn(&["", "it", "en"], &s.voice),
        Row::Speaker => s.speaker = other(&s.speaker, by),
    }
    s.clamp();
}

/// Voce guida seguente (o quella prima).
pub fn other(now: &str, by: i32) -> String {
    let i = SPEAKERS.iter().position(|s| *s == now).unwrap_or(0) as i32;
    SPEAKERS[(i + by).rem_euclid(SPEAKERS.len() as i32) as usize].into()
}

/// «heart» → «Heart».
pub fn speaker(id: &str) -> String {
    id[..1].to_uppercase() + &id[1..]
}

fn shown(s: &Settings, r: Row) -> (&'static str, String) {
    let yes = |v| if v { t!("sì", "yes") } else { "no" }.to_string();
    match r {
        Row::Minutes => (t!("Durata", "Duration"), format!("{} min", s.minutes)),
        Row::Rate => (t!("Ritmo", "Pace"), tf!("{:.1} al minuto", "{:.1} per minute", f64::from(s.rate) / 10.0)),
        Row::Inhale => {
            let (i, e) = s.breath();
            (t!("Dentro · fuori", "In · out"), format!("{i:.1} · {e:.1} s"))
        }
        Row::Tone => (t!("Suono guida", "Guide sound"), yes(s.tone)),
        Row::Words => (t!("Frasi", "Words"), yes(s.words)),
        Row::Reminders => (t!("Promemoria", "Reminders"), s.reminders.to_string()),
        Row::Background => (t!("Sottofondo", "Background"), if s.background.is_empty() { t!("silenzio", "silence").into() } else { crate::nomi::category(&s.background).to_lowercase() }),
        Row::Volume => ("Volume", format!("{}%", s.volume)),
        Row::Voice => (t!("Lingua voce", "Language"), match s.voice.as_str() { "it" => t!("italiano", "Italian"), "en" => t!("inglese", "English"), _ => t!("interfaccia", "interface") }.into()),
        Row::Speaker => (t!("Voce", "Voice"), speaker(&s.speaker)),
    }
}

pub fn settings(f: &mut Frame, app: &mut App, a: Rect) {
    let pick = app.ex.pick;
    let Some(s) = app.prefs.calm(pick).cloned() else { return };
    for (i, r) in rows(pick).iter().enumerate() {
        let sel = app.ex.crow == i;
        let line = at(a, 0, i as u16, 44.min(a.width), 1);
        let (name, v) = shown(&s, *r);
        app.hits.push((line, Act::Ex(ExAct::Select(i))));
        put(f, app, line, 0, 0, if sel { "▌".fg(ACCENT) } else { " ".into() }, None);
        put(f, app, line, 2, 0, Span::styled(name, if sel { Style::new().bold() } else { Style::new() }), None);
        put(f, app, line, 18, 0, "‹".fg(ACCENT), None);
        app.hits.push((at(line, 17, 0, 3, 1), Act::Ex(ExAct::Change(i, -1))));
        let x = put(f, app, line, 20, 0, v.bold(), None);
        put(f, app, line, x + 1, 0, "›".fg(ACCENT), None);
        app.hits.push((at(line, x, 0, 3, 1), Act::Ex(ExAct::Change(i, 1))));
    }
    let y = rows(pick).len() as u16 + 1;
    put(f, app, a, 2, y, Span::styled(t!(" Inizia (invio) ", " Start (enter) "), chosen()), Some(Act::Ex(ExAct::Start)));
    let about = if pick == Pick::Breath {
        t!(
            "Inspira dal naso mentre il suono sale, espira mentre scende: si può fare a occhi chiusi. Si parte da 10 respiri al minuto e si rallenta nel primo minuto. \
            L'HRV sale mentre lo fai; per alzare quella di notte gli studi non sono concordi, ma chi ci è riuscito lo faceva ogni sera. Se gira la testa, fermati e respira normalmente.",
            "Breathe in through the nose while the sound rises, out while it falls: you can keep your eyes closed. It starts at 10 breaths a minute and slows down in the first minute. \
            HRV rises while you do it; studies disagree on night HRV, but where it rose people practised every evening. If you feel dizzy, stop and breathe normally."
        )
    } else {
        t!(
            "Segui il respiro com'è, senza guidarlo. Quando ti accorgi di esserti distratto, torna al respiro: è questo l'esercizio. \
            Poche frasi all'inizio e alla fine, in mezzo silenzio e i promemoria che scegli. Senza voce restano solo le campane.",
            "Follow the breath as it is, without steering it. When you notice the mind has wandered, come back: that is the exercise. \
            A few words at the start and at the end, silence in between and as many reminders as you choose. Without words only the bells remain."
        )
    };
    f.render_widget(Paragraph::new(about).style(dim()).wrap(Wrap { trim: true }), at(a, 2, y + 2, a.width.saturating_sub(4).min(76), a.height.saturating_sub(y + 2)));
}

pub fn running(f: &mut Frame, app: &mut App, a: Rect) {
    let Some(r) = app.ex.calm() else { return };
    let (now, paused, seconds) = (r.shared.seconds(), r.shared.paused.load(Relaxed), r.seconds);
    let breath = lungs(&r.breaths, now);
    let mid = a.height / 2;
    if let Some((v, inhale)) = breath {
        // Una barra che si allarga dal centro inspirando e si stringe espirando.
        let full = a.width.saturating_sub(12).min(60);
        let w = 2 + (f64::from(full - 2.min(full)) * v).round() as u16;
        for y in 0..3 {
            f.render_widget(Line::from("█".repeat(w as usize).fg(ACCENT)).alignment(Alignment::Center), at(a, 0, (mid + y).saturating_sub(2), a.width, 1));
        }
        let word = if paused { t!("in pausa", "paused") } else if inhale { t!("inspira", "breathe in") } else { t!("espira", "breathe out") };
        f.render_widget(Line::from(Span::styled(word, dim())).alignment(Alignment::Center), at(a, 0, mid + 3, a.width, 1));
    } else {
        f.render_widget(Line::from("●".fg(ACCENT)).alignment(Alignment::Center), at(a, 0, mid, a.width, 1));
        if paused {
            f.render_widget(Line::from(Span::styled(t!("in pausa", "paused"), dim())).alignment(Alignment::Center), at(a, 0, mid + 2, a.width, 1));
        }
    }
    let left = (seconds - now).max(0.0) as u64;
    let w = a.width.saturating_sub(8);
    let full = (f64::from(w) * (now / seconds).clamp(0.0, 1.0)) as usize;
    f.render_widget(
        Line::from(vec!["━".repeat(full).fg(ACCENT), Span::styled("─".repeat(w as usize - full), dim()), Span::styled(format!("  {}:{:02}", left / 60, left % 60), dim())]),
        at(a, 0, a.height.saturating_sub(3), a.width, 1),
    );
    let y = a.height.saturating_sub(1);
    let x = put(f, app, a, 0, y, if paused { t!(" Riprendi (spazio) ", " Resume (space) ") } else { t!(" Pausa (spazio) ", " Pause (space) ") }.into(), Some(Act::Ex(ExAct::Pause)));
    let x = put(f, app, a, x + 1, y, t!(" Termina (esc) ", " Stop (esc) ").into(), Some(Act::Ex(ExAct::Stop)));
    let v = app.prefs.calm(app.ex.pick).map_or(100, |s| s.volume);
    let x = put(f, app, a, x + 2, y, " − ".fg(ACCENT), Some(Act::Ex(ExAct::Volume(-1))));
    let x = put(f, app, a, x, y, Span::styled(format!("volume {v}%"), dim()), None);
    put(f, app, a, x, y, " + ".fg(ACCENT), Some(Act::Ex(ExAct::Volume(1))));
}
