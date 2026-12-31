//! Disegno. Usa i 16 colori del terminale, così segue il suo tema (chiaro o scuro); niente cornici se
//! non per i riquadri. Ogni cosa cliccabile si registra in `app.hits`.

use crate::nomi;
use glance_core::{t, tf};
use crate::app::{Act, App, From, Lock, Row, Tab, Tile};
use crate::emotions;
use crate::series::{self, Period, back, bounds, day_name, format, format_day, summary, trend, window};
use chrono::NaiveDate;
use glance_data::Metric;
use glance_data::custom::Def;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Line as Stroke, Points};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

pub const ACCENT: Color = Color::Cyan;
/// Colore per posizione nel grafico.
const SERIES: [Color; crate::app::MAX_CHART] = [Color::Cyan, Color::Yellow, Color::Magenta, Color::Green, Color::Blue, Color::Red];
const SIDE_W: u16 = 38;

pub fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

pub fn chosen() -> Style {
    Style::new().fg(ACCENT).add_modifier(Modifier::REVERSED | Modifier::BOLD)
}

pub fn cut(s: &str, w: usize) -> String {
    if s.chars().count() <= w { s.into() } else { s.chars().take(w.saturating_sub(1)).chain(['…']).collect() }
}

/// Rettangolo dentro `a`, spostato di (x, y) e tagliato ai suoi bordi.
pub fn at(a: Rect, x: u16, y: u16, w: u16, h: u16) -> Rect {
    Rect::new(a.x.saturating_add(x), a.y.saturating_add(y), w, h).intersection(a)
}

/// Scrive `s` da (x, y) dentro `a`; con un'azione la zona è cliccabile. Torna la colonna successiva.
pub fn put(f: &mut Frame, app: &mut App, a: Rect, x: u16, y: u16, s: Span, act: Option<Act>) -> u16 {
    let w = s.width() as u16;
    let r = at(a, x, y, w, 1);
    if !r.is_empty() {
        f.render_widget(s, r);
        if let Some(act) = act {
            app.hits.push((r, act));
        }
    }
    x + w
}

pub fn draw(f: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = f.area();
    if area.width < 66 || area.height < 16 {
        f.render_widget(Paragraph::new(t!("Finestra troppo piccola: servono almeno 66×16.", "Window too small: at least 66×16 is needed.")).wrap(Wrap { trim: true }), area);
        return;
    }
    header(f, app, at(area, 1, 0, area.width - 2, 1));
    let body = at(area, 1, 2, area.width - 2, area.height - 4);
    match app.tab {
        Tab::Quest if app.lock == Lock::Open => crate::quest::draw(f, app, body),
        Tab::Today => today(f, app, body),
        Tab::Charts => charts(f, app, body),
        Tab::Values if app.lock == Lock::Open => values(f, app, body),
        Tab::Diary if app.lock == Lock::Open => diary(f, app, body),
        Tab::Exercises => crate::esercizi::draw(f, app, body),
        _ => locked(f, app, body),
    }
    footer(f, app, at(area, 1, area.height - 1, area.width - 2, 1));
    match app.lock {
        Lock::Asking | Lock::Opening => password(f, app, area),
        _ if app.help => help(f, app, area),
        _ if app.quest.form.is_some() => crate::quest::draw_form(f, app, area),
        _ if app.naming.is_some() => naming(f, app, area),
        _ => {}
    }
}

fn header(f: &mut Frame, app: &mut App, a: Rect) {
    // Quando lo spazio è poco vanno via il nome del programma e gli spazi fra le schede, poi mezzo nome della prima.
    let wide = a.width >= 124;
    let mut x = if wide { put(f, app, a, 0, 0, "glance".fg(ACCENT).bold(), None) + 2 } else { 0 };
    for (t, _) in Tab::ALL {
        let name = if t == Tab::Quest && a.width < 74 { "Main" } else { t.name() };
        // La prima lettera è il tasto.
        let st = if app.tab == t { chosen() } else { Style::new() };
        let from = x;
        x = put(f, app, a, x, 0, Span::styled(" ", st), None);
        x = put(f, app, a, x, 0, Span::styled(&name[..1], st.add_modifier(Modifier::UNDERLINED)), None);
        x = put(f, app, a, x, 0, Span::styled(format!("{} ", &name[1..]), st), None);
        app.hits.push((at(a, from, 0, x - from, 1), Act::Tab(t)));
        x += u16::from(wide);
    }
    let tabs = x;
    let mut x = a.width - 11;
    if tabs <= x {
        put(f, app, a, x, 0, Span::styled(t!(" IT ", " EN "), dim()), Some(Act::Language));
    }
    x += 4;
    put(f, app, a, x, 0, " ? ".into(), Some(Act::Help));
    put(f, app, a, x + 4, 0, " ✕ ".into(), Some(Act::Quit));
    let periods = 4 + Period::ALL.iter().map(|p| p.label().len() as u16 + 2).sum::<u16>() + 1;
    if matches!(app.tab, Tab::Today | Tab::Charts) && tabs + periods <= x {
        x -= periods;
        // Fra le schede e i periodi, un numero (che è anche il tasto) per ogni grafico del telefono.
        let mut n = tabs + 1;
        for i in 0..app.shared().len().min(9) {
            if n + 4 > x {
                break;
            }
            n = put(f, app, a, n, 0, Span::styled(format!(" {} ", i + 1), if i == app.tile { chosen() } else { Style::new().fg(ACCENT) }), Some(Act::GoChart(i)));
        }
        for p in Period::ALL {
            let st = if app.prefs.period == p { chosen() } else { dim() };
            x = put(f, app, a, x, 0, Span::styled(format!(" {} ", p.label()), st), Some(Act::Period(p)));
        }
    }
}

fn footer(f: &mut Frame, app: &mut App, a: Rect) {
    if let Some((s, error, _)) = &app.status {
        let s = Span::styled(cut(s, a.width as usize), Style::new().fg(if *error { Color::Red } else { Color::Green }));
        f.render_widget(s, a);
        return;
    }
    let keys = match app.tab {
        _ if app.searching => t!("scrivi per cercare · invio conferma · esc annulla", "type to search · enter confirm · esc cancel"),
        Tab::Quest => t!("frecce scegli · spazio fatta · invio modifica · n nuova · , . sposta · canc elimina · u annulla · i nome · ? aiuto", "arrows select · space done · enter edit · n new · , . move · del delete · u undo · i name · ? help"),
        Tab::Today => t!("↑↓ scegli · ←→ giorno · +/− periodo · g modifica · n nuovo · t nome · ? aiuto · q esci", "↑↓ select · ←→ day · +/− period · g edit · n new · t name · ? help · q quit"),
        Tab::Charts => t!("1–9 grafico · t nome · ↑↓ scegli · spazio mette/toglie · ←→ giorno · / cerca · f in Oggi · c svuota · ? aiuto", "1–9 graph · t rename · ↑↓ select · space add/remove · ←→ day · / search · f in Overview · c clear · ? help"),
        Tab::Values => t!("↑↓ metrica · ←→ valore · numeri · invio salva · canc toglie · pag↑↓ giorno · u annulla", "↑↓ metric · ←→ value · digits · enter save · del remove · pg↑↓ day · u undo"),
        Tab::Exercises if app.ex.busy() && app.ex.pick != crate::esercizi::Pick::Att => t!("spazio pausa · esc termina · +/− volume", "space pause · esc stop · +/− volume"),
        Tab::Exercises if app.ex.pick != crate::esercizi::Pick::Att => t!("1 2 3 esercizio · ↑↓ scegli · ←→ cambia · invio inizia", "1 2 3 exercise · ↑↓ select · ←→ change · enter start"),
        Tab::Exercises if app.ex.busy() => t!("spazio pausa · esc termina · m mappa · +/− volume", "space pause · esc stop · m map · +/− volume"),
        Tab::Exercises if app.ex.grab => t!("frecce spostano · invio lascia · canc torna a caso · a ascolta", "arrows move · enter drop · del back to random · a listen"),
        Tab::Exercises if app.ex.map => t!("clic o invio per posizionare · ↑↓ scegli · canc a caso · a ascolta · m chiudi", "click or enter to place · ↑↓ select · del random · a listen · m close"),
        Tab::Exercises => t!("↑↓ scegli · ←→ cambia · spazio sempre/mai/a caso · a ascolta · m mappa · invio inizia", "↑↓ select · ←→ change · space always/never/random · a listen · m map · enter start"),
        Tab::Diary => t!("↑↓ scorri · ? aiuto · q esci", "↑↓ scroll · ? help · q quit"),
    };
    f.render_widget(Span::styled(cut(keys, a.width as usize), dim()), a);
    if app.loading {
        put(f, app, a, a.width.saturating_sub(2), 0, "…".fg(ACCENT), None);
    }
}

fn arrow(m: &Metric, p: &[(f64, f64)]) -> Span<'static> {
    let t = trend(p);
    let s = match t {
        1 => "▲",
        -1 => "▼",
        _ => "·",
    };
    match (m.better.as_str(), t) {
        (_, 0) => Span::styled(s, dim()),
        ("higher", 1) | ("lower", -1) => s.fg(Color::Green),
        ("higher", -1) | ("lower", 1) => s.fg(Color::Red),
        _ => Span::raw(s),
    }
}

// ---------------------------------------------------------------- Oggi

fn today(f: &mut Frame, app: &mut App, a: Rect) {
    let day = app.today();
    let mut x = put(f, app, a, 0, 0, Span::from(series::date_name(day, false)).bold(), None) + 3;
    if app.lock == Lock::Open {
        let n = app.missing();
        if n > 0 {
            let s = if n == 1 { t!("● 1 valore da inserire", "● 1 value to enter").to_string() } else { tf!("● {n} valori da inserire", "● {n} values to enter") };
            put(f, app, a, x, 0, s.fg(Color::Yellow), Some(Act::Tab(Tab::Values)));
        }
        let close = t!("chiudi il vault (l)", "close the vault (l)");
        put(f, app, a, a.width - close.len() as u16, 0, close.dim(), Some(Act::CloseVault));
    } else if app.lock == Lock::Skipped {
        x = put(f, app, a, x, 0, t!("vault chiuso: ", "vault closed: ").dim(), None);
        put(f, app, a, x, 0, t!("apri (p)", "open (p)").fg(ACCENT).underlined(), Some(Act::AskPassword));
    }
    let a = at(a, 0, 2, a.width, a.height.saturating_sub(2));
    put(f, app, a, 0, a.height.saturating_sub(1), t!("+ nuovo grafico (n)", "+ new graph (n)").fg(ACCENT), Some(Act::NewChart));
    let tiles = app.tiles();
    if tiles.is_empty() {
        let s = if app.snap.is_none() { t!("Leggo i dati…", "Reading data…") } else { t!("Nessun riquadro. Nei Grafici, f su una metrica la mette qui.", "No tiles. In Graphs, f on a metric puts it here.") };
        f.render_widget(Span::styled(s, dim()), a);
        return;
    }
    // A sinistra la colonna dei riquadri, tutto il resto è del grafico scelto.
    let side = SIDE_W.min(a.width * 2 / 5);
    let col = at(a, 0, 0, side, a.height.saturating_sub(1));
    let tiles: Vec<(Tile, Vec<Metric>)> = tiles.into_iter().map(|t| { let ms = app.metrics_of(&t.ids).into_iter().cloned().collect(); (t, ms) }).collect();
    let height = |t: &(Tile, Vec<Metric>)| 2 + t.1.len().max(1) as u16;
    // Quello scelto resta sempre visibile: si parte dal primo che lo lascia entrare.
    let sel = app.tile.min(tiles.len() - 1);
    let (mut first, mut used) = (sel, height(&tiles[sel]));
    while first > 0 && used + height(&tiles[first - 1]) <= col.height {
        first -= 1;
        used += height(&tiles[first]);
    }
    let mut y = 0;
    for (i, t) in tiles.iter().enumerate().skip(first) {
        // Uno tagliato a metà fa capire che sotto ce ne sono altri.
        let r = at(col, 0, y, side, height(t));
        if r.height < 2 {
            break;
        }
        tile(f, app, r, t, i, i == sel, day);
        y += r.height;
    }
    let right = at(a, side + 2, 0, a.width - side - 2, a.height);
    let (t, ms) = &tiles[sel];
    let rename = t!("rinomina (t)", "rename (t)");
    let x = put(f, app, right, 0, 0, Span::from(cut(&t.title, (right.width as usize).saturating_sub(rename.len() + 2))).bold(), Some(Act::Rename));
    put(f, app, right, x + 2, 0, rename.fg(ACCENT), Some(Act::Rename));
    let right = at(right, 0, 1, right.width, right.height.saturating_sub(1));
    if ms.is_empty() {
        f.render_widget(Span::styled(t!("Nessun dato: g per aggiungere metriche.", "No data: g to add values."), dim()), right);
    } else {
        plot(f, app, right, ms);
    }
}

/// Riquadro: le metriche del grafico, ognuna con l'ultimo valore, da quanti giorni è e la tendenza.
fn tile(f: &mut Frame, app: &mut App, r: Rect, (t, ms): &(Tile, Vec<Metric>), i: usize, sel: bool, day: NaiveDate) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if sel { Style::new().fg(ACCENT) } else { dim() })
        .title(Span::styled(format!(" {} ", cut(&t.title, r.width.saturating_sub(5) as usize)), if sel { Style::new().bold() } else { Style::new() }));
    let inner = block.inner(r);
    f.render_widget(block, r);
    app.hits.push((r, Act::Tile(i)));
    if ms.is_empty() {
        f.render_widget(Span::styled(t!("nessun dato", "no data"), dim()), at(inner, 1, 0, inner.width.saturating_sub(1), 1));
    }
    for (y, m) in ms.iter().enumerate() {
        let line = at(inner, 0, y as u16, inner.width, 1);
        let (value, old) = m.days.range(..=day).next_back().map_or(("—".into(), 0), |(d, v)| (format_day(m, *v), (day - *d).num_days()));
        let age = if old == 0 { String::new() } else { format!(" −{old}{}", t!("g", "d")) };
        let trend = arrow(m, &window(m, app.prefs.period.from(day), day));
        let end = Line::from(vec![Span::from(value).bold(), Span::styled(age, dim()), " ".into(), trend]);
        let w = (end.width() as u16).min(line.width);
        // Con una metrica sola il nome è già il titolo.
        let name = nomi::metric(m);
        let name = if ms.len() == 1 && name == t.title { String::new() } else { cut(&name, line.width.saturating_sub(w + 3) as usize) };
        f.render_widget(Line::from(vec!["● ".fg(SERIES[y]), name.into()]), line);
        f.render_widget(end, at(line, line.width - w, 0, w, 1));
    }
}

// ---------------------------------------------------------------- Grafici

fn charts(f: &mut Frame, app: &mut App, a: Rect) {
    let side = SIDE_W.min(a.width * 2 / 5);
    list(f, app, at(a, 0, 0, side, a.height));
    chart(f, app, at(a, side + 2, 0, a.width - side - 2, a.height));
}

fn list(f: &mut Frame, app: &mut App, a: Rect) {
    let search = if app.searching {
        Span::from(format!("/ {}▏", app.filter)).fg(ACCENT)
    } else if app.filter.is_empty() {
        Span::styled(t!("/ cerca", "/ search"), dim())
    } else {
        Span::from(format!("/ {}", app.filter)).fg(ACCENT)
    };
    f.render_widget(search, at(a, 0, 0, a.width, 1));
    app.hits.push((at(a, 0, 0, a.width, 1), Act::Search));
    let a = at(a, 0, 1, a.width, a.height - 1);
    let rows = app.rows();
    if rows.is_empty() {
        f.render_widget(Span::styled(if app.snap.is_none() { t!("Leggo i dati…", "Reading data…") } else { t!("niente trovato", "nothing found") }, dim()), a);
        return;
    }
    let h = a.height as usize;
    // Scorre tenendo la riga scelta verso il centro.
    let first = app.row.saturating_sub(h / 2).min(rows.len().saturating_sub(h));
    let day = app.today();
    let shown: Vec<String> = app.charted().iter().map(|m| m.id.clone()).collect();
    for (y, (i, row)) in rows.iter().enumerate().skip(first).take(h).enumerate() {
        let r = at(a, 0, y as u16, a.width, 1);
        let sel = i == app.row;
        app.hits.push((r, Act::Row(i)));
        let mark = if sel { "▌".fg(ACCENT) } else { " ".into() };
        match row {
            Row::Group { name, open, count } => {
                let n = if *open { String::new() } else { format!("  {count}") };
                f.render_widget(Line::from(vec![mark, Span::styled(if *open { "▾ " } else { "▸ " }, dim()), Span::from(nomi::group(name).to_string()).bold(), Span::styled(n, dim())]), r);
            }
            Row::Metric(mi) => {
                let m = &app.metrics()[*mi];
                let dot = match shown.iter().position(|id| *id == m.id) {
                    Some(c) => "● ".fg(SERIES[c]),
                    None => Span::styled("○ ", dim()),
                };
                let star = app.prefs.favorites.contains(&m.id);
                let v = summary(m, &window(m, app.prefs.period.from(day), day));
                // Colonne: segno 1, pallino 2 (rientrato di 1), nome, valore, stella 2.
                let room = (r.width as usize).saturating_sub(4 + 1 + v.chars().count() + 2);
                let name = Span::from(format!("{:<room$}", cut(&nomi::metric(m), room)));
                let line = Line::from(vec![mark, " ".into(), dot, if sel { name.bold() } else { name }, Span::styled(format!(" {v}"), dim())]);
                f.render_widget(line, r);
                let sr = at(r, r.width - 2, 0, 2, 1);
                f.render_widget(if star { " ★".fg(Color::Yellow) } else { Span::styled(" ☆", dim()) }, sr);
                app.hits.push((sr, Act::Favorite(i)));
            }
        }
    }
}

fn chart(f: &mut Frame, app: &mut App, a: Rect) {
    let mut a = a;
    // Il nome del grafico scelto in Oggi, e ‹ › per passare agli altri.
    if let Some(t) = app.current().filter(|_| a.height > 8) {
        let count = format!("  {}/{}", app.tile + 1, app.tiles().len());
        let note = if matches!(t.from, From::Phone(_)) { t!("  anche sul telefono", "  also on the phone") } else { "" };
        let count_w = count.len();
        let name = cut(&t.title, (a.width as usize).saturating_sub(4 + count_w));
        let w = name.chars().count() as u16;
        f.render_widget(Line::from(vec!["‹ ".fg(ACCENT), Span::from(name).bold(), " ›".fg(ACCENT), Span::styled(count + note, dim())]), at(a, 0, 0, a.width, 1));
        app.hits.push((at(a, 0, 0, 2, 1), Act::NextChart(-1)));
        app.hits.push((at(a, 2, 0, w, 1), Act::Rename));
        app.hits.push((at(a, 2 + w, 0, 8, 1), Act::NextChart(1)));
        let rename = t!("rinomina (t)", "rename (t)");
        let used = 4 + w + (count_w + note.chars().count()) as u16;
        if used + 2 + rename.len() as u16 <= a.width {
            put(f, app, a, used + 2, 0, rename.fg(ACCENT), Some(Act::Rename));
        }
        a = at(a, 0, 1, a.width, a.height - 1);
    }
    let ms: Vec<Metric> = app.charted().into_iter().cloned().collect();
    if ms.is_empty() {
        let s = if app.snap.is_none() { "" } else { t!("Scegli una metrica a sinistra: spazio o clic.", "Pick a metric on the left: space or click.") };
        f.render_widget(Span::styled(s, dim()), a);
        return;
    }
    plot(f, app, a, &ms);
}

/// Il grafico di queste metriche (almeno una) in tutto lo spazio di `a`, con sotto i valori del giorno scelto.
fn plot(f: &mut Frame, app: &mut App, a: Rect, ms: &[Metric]) {
    let (day, period) = (app.today(), app.prefs.period);
    let (from, days) = (period.from(day), period.days());
    let cursor = app.cursor.unwrap_or(day).clamp(from, day);
    let cx = (cursor - from).num_days() as f64;

    // Sotto: date, giorno scelto, una riga per metrica, eventi di quel giorno (al massimo 2).
    let events: Vec<String> = app.snap.iter().flat_map(|s| &s.events).filter(|e| e.event.date == cursor).take(2).map(|e| e.event.text.replace('\n', " ")).collect();
    let below = 3 + ms.len() as u16 + events.len() as u16;
    let ylab = if ms.len() == 1 { 9 } else { 0 };
    let plot = at(a, ylab, 0, a.width.saturating_sub(ylab), a.height.saturating_sub(below).max(3));

    let raws: Vec<Vec<(f64, f64)>> = ms.iter().map(|m| window(m, from, day)).collect();
    let lines: Vec<Vec<(f64, f64)>> = raws.iter().map(|r| series::line(r, period, from)).collect();
    // Da sola: scala vera, con i giorni singoli come puntini. Insieme: ognuna sul proprio minimo e massimo.
    let alone = ms.len() == 1;
    let dots = alone && matches!(period, Period::M | Period::Q);
    let norm = |i: usize, p: &[(f64, f64)]| -> Vec<(f64, f64)> {
        let Some((lo, hi)) = bounds(if dots { &raws[i] } else { &lines[i] }) else { return vec![] };
        p.iter().map(|&(x, v)| (x, if hi - lo < 1e-9 { 0.5 } else { (v - lo) / (hi - lo) })).collect()
    };
    let drawn: Vec<Vec<(f64, f64)>> = lines.iter().enumerate().map(|(i, l)| norm(i, l)).collect();
    let points = if dots { norm(0, &raws[0]) } else { vec![] };
    let canvas = Canvas::default().marker(Marker::Braille).x_bounds([-0.5, days as f64 - 0.5]).y_bounds([-0.03, 1.03]).paint(|c| {
        c.draw(&Stroke::new(cx, -0.03, cx, 1.03, Color::DarkGray));
        c.layer();
        if dots {
            c.draw(&Points::new(&points, Color::DarkGray));
            c.layer();
        }
        for (i, l) in drawn.iter().enumerate().rev() {
            for w in l.windows(2) {
                c.draw(&Stroke::new(w[0].0, w[0].1, w[1].0, w[1].1, SERIES[i]));
            }
            c.draw(&Points::new(l, SERIES[i]));
            c.layer();
        }
    });
    f.render_widget(canvas, plot);
    app.hits.push((plot, Act::Chart(plot)));

    if alone && let Some((lo, hi)) = bounds(if dots { &raws[0] } else { &lines[0] }) {
        let mid = plot.height / 2;
        let labels = if hi - lo < 1e-9 { vec![(mid, lo)] } else { vec![(0, hi), (mid, (lo + hi) / 2.0), (plot.height - 1, lo)] };
        for (y, v) in labels {
            f.render_widget(Paragraph::new(Span::styled(cut(&short(&ms[0], v), 8), dim())).alignment(Alignment::Right), at(a, 0, y, 8, 1));
        }
    }
    let mut next = 0;
    let n = (plot.width / 12).clamp(2, 7) as i64;
    for k in 0..n {
        let off = k * (days - 1) / (n - 1);
        let s = back(day, days - 1 - off).format("%d/%m").to_string();
        let x = ((off as f64 + 0.5) / days as f64 * plot.width as f64) as u16;
        let x = x.saturating_sub(2).min(plot.width.saturating_sub(5));
        if k == 0 || x >= next {
            f.render_widget(Span::styled(s, dim()), at(a, ylab + x, plot.height, 5, 1));
            next = x + 6;
        }
    }

    let mut y = plot.height + 2;
    let what = match period {
        Period::W => "",
        Period::M | Period::Q => t!("linea: media di 7 giorni", "line: 7-day average"),
        _ => t!("linea: medie settimanali", "line: weekly averages"),
    };
    f.render_widget(Line::from(vec![Span::from(day_name(cursor, day)).bold(), Span::styled(format!("   {what}"), dim())]), at(a, 0, y, a.width, 1));
    let name_w = ms.iter().map(|m| nomi::metric(m).chars().count()).max().unwrap_or(0).min(26);
    for (i, m) in ms.iter().enumerate() {
        y += 1;
        let v = m.days.get(&cursor).map_or("—".into(), |v| format_day(m, *v));
        let line = Line::from(vec![
            "● ".fg(SERIES[i]),
            format!("{:<name_w$}  ", cut(&nomi::metric(m), name_w)).into(),
            Span::from(format!("{v:<13}")).bold(),
            Span::styled(format!("{} {} ", if m.unit == "sì/no" { t!("sì", "yes") } else { t!("media", "avg") }, summary(m, &raws[i])), dim()),
            arrow(m, &raws[i]),
        ]);
        f.render_widget(line, at(a, 0, y, a.width, 1));
    }
    for e in events {
        y += 1;
        f.render_widget(Line::from(vec!["◆ ".fg(Color::Yellow), cut(&e, a.width.saturating_sub(2) as usize).into()]), at(a, 0, y, a.width, 1));
    }
}

/// Valore senza unità lunga, per l'asse.
fn short(m: &Metric, v: f64) -> String {
    match m.unit.as_str() {
        "ora" | "h" | "%" | "sì/no" => format(m, v),
        _ => {
            let (lo, hi) = bounds(&m.days.values().map(|v| (0.0, *v)).collect::<Vec<_>>()).unwrap_or((0.0, 0.0));
            let dec = if m.decimals == 0 && hi - lo >= 5.0 { 0 } else { m.decimals.max(1) as usize };
            series::number(v, dec)
        }
    }
}

// ---------------------------------------------------------------- Valori

fn values(f: &mut Frame, app: &mut App, a: Rect) {
    let day = app.today();
    let mut x = put(f, app, a, 0, 0, " ‹ ".fg(ACCENT), Some(Act::EntryDay(1)));
    x = put(f, app, a, x, 0, Span::from(format!("{:^12}", day_name(app.entry_day(), day))).bold(), None);
    if app.entry_back > 0 {
        put(f, app, a, x, 0, " › ".fg(ACCENT), Some(Act::EntryDay(-1)));
    }
    let a = at(a, 0, 2, a.width, a.height - 2);
    let defs = app.defs().to_vec();
    if defs.is_empty() {
        f.render_widget(Span::styled(if app.loading { t!("Leggo i dati…", "Reading data…") } else { t!("Nessuna metrica personale: si creano dall'app.", "No personal metrics: create them in the app.") }, dim()), a);
        return;
    }
    const H: u16 = 4;
    let visible = (a.height / H).max(1) as usize;
    let first = (app.value + 1).saturating_sub(visible);
    for (i, d) in defs.iter().enumerate().skip(first).take(visible) {
        value(f, app, at(a, 0, (i - first) as u16 * H, a.width, H), i, d);
    }
    if defs.len() > first + visible && a.height > visible as u16 * H {
        f.render_widget(Span::styled(t!("↓ altre metriche sotto", "↓ more metrics below"), dim()), at(a, 0, a.height - 1, a.width, 1));
    }
}

fn value(f: &mut Frame, app: &mut App, r: Rect, i: usize, d: &Def) {
    let sel = i == app.value;
    let stored = app.stored(d);
    let pending = if sel { app.pending } else { None };
    if sel {
        for y in 0..r.height.saturating_sub(1) {
            f.render_widget("▌".fg(ACCENT), at(r, 0, y, 1, 1));
        }
    }
    let name = Span::from(nomi::def(d));
    let mut x = put(f, app, r, 2, 0, if sel { name.bold() } else { name }, None);
    if d.lag > 0 {
        x = put(f, app, r, x, 0, Span::styled(tf!("  per {}", "  for {}", day_name(app.value_day(d), app.today())), dim()), None);
    }
    if stored.is_none() {
        put(f, app, r, x, 0, "  ●".fg(Color::Yellow), None);
    }
    let m = d.to_metric();
    let mark = |v: f64| match pending {
        Some(p) if p == v => Style::new().fg(ACCENT).add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        _ if stored.is_some_and(|s| s.round() == v) => chosen(),
        _ => Style::new(),
    };
    let mut x = 2;
    match d.kind.as_str() {
        "scale" => {
            for v in 1..=10 {
                x = put(f, app, r, x, 1, Span::styled(format!(" {v} "), mark(v as f64)), Some(Act::Pick(i, v as f64))) + 1;
            }
        }
        "yesno" => {
            for (v, s) in [(0.0, " No "), (1.0, t!(" Sì ", " Yes "))] {
                x = put(f, app, r, x, 1, Span::styled(s, mark(v)), Some(Act::Pick(i, v))) + 1;
            }
        }
        _ => {
            x = put(f, app, r, x, 1, " − ".fg(ACCENT).bold(), Some(Act::Step(i, -1.0)));
            let (text, st) = match (&app.edit, pending, stored) {
                (Some(e), ..) if sel => (format!("{e}▏"), Style::new().fg(ACCENT)),
                (_, Some(p), _) => (format_day(&m, p), Style::new().fg(ACCENT).add_modifier(Modifier::BOLD | Modifier::UNDERLINED)),
                (_, _, Some(s)) => (format_day(&m, s), Style::new().bold()),
                _ => ("—".into(), dim()),
            };
            x = put(f, app, r, x, 1, " ".into(), None);
            x = put(f, app, r, x, 1, Span::styled(format!("{text:^10}"), st), Some(Act::Edit(i)));
            x = put(f, app, r, x + 1, 1, " + ".fg(ACCENT).bold(), Some(Act::Step(i, 1.0)));
        }
    }
    let editing = sel && app.edit.as_ref().is_some_and(|e| !e.is_empty());
    if editing || pending.is_some_and(|p| Some(p) != stored) {
        put(f, app, r, x + 1, 1, t!(" ✓ salva ", " ✓ save ").fg(Color::Green).bold(), Some(Act::Save(i)));
    } else if stored.is_some() && sel {
        put(f, app, r, x + 1, 1, Span::styled(t!(" togli ", " remove "), dim()), Some(Act::Remove(i)));
    }
    // La frase del livello scelto o, se non c'è, il promemoria della scala.
    let phrase = pending
        .or(stored)
        .and_then(|v| nomi::levels(d).get(if d.kind == "scale" { (v.round() as usize).saturating_sub(1) } else { v as usize }))
        .filter(|s| !s.is_empty())
        .unwrap_or(&d.hint);
    f.render_widget(Span::styled(cut(phrase, r.width.saturating_sub(3) as usize), dim()), at(r, 3, 2, r.width.saturating_sub(3), 1));
}

fn locked(f: &mut Frame, app: &mut App, a: Rect) {
    let s = if app.lock == Lock::NoVault { t!("Nessun vault in questa cartella.", "No vault in this folder.") } else { t!("Questi dati sono nel vault, che è chiuso.", "This data is in the vault, which is closed.") };
    f.render_widget(Span::styled(s, dim()), a);
    if app.lock != Lock::NoVault {
        put(f, app, a, 0, 2, t!(" Apri il vault (p) ", " Open the vault (p) ").fg(ACCENT).reversed(), Some(Act::AskPassword));
    }
}

// ---------------------------------------------------------------- Diario

fn diary(f: &mut Frame, app: &mut App, a: Rect) {
    let Some(snap) = &app.snap else { return };
    if snap.events.is_empty() {
        f.render_widget(Span::styled(t!("Nessun evento nel diario.", "No events in the diary."), dim()), a);
        return;
    }
    let mut lines: Vec<Line> = vec![];
    let mut last = None;
    for s in snap.events.iter().skip(app.diary) {
        if lines.len() > a.height as usize {
            break;
        }
        let e = &s.event;
        if last != Some(e.date) {
            if last.is_some() {
                lines.push(Line::default());
            }
            lines.push(Line::from(Span::from(day_name(e.date, snap.today)).fg(ACCENT).bold()));
            last = Some(e.date);
        }
        let mut l = vec![Span::styled(format!("{:<7}", e.time.as_deref().unwrap_or("")), dim()), Span::from(e.text.replace('\n', " ")).bold()];
        for em in &e.emotions {
            let n = em.intensity.map_or(String::new(), |i| format!(" {i}"));
            l.push(Span::from(format!("  {}{n}", emotions::label(&em.path))).fg(emotion_color(&em.path)));
        }
        lines.push(Line::from(l));
        lines.extend(e.note.lines().map(|n| Line::from(Span::styled(format!("       {n}"), dim()))));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), a);
}

fn emotion_color(path: &str) -> Color {
    match path.split('/').next().unwrap_or("") {
        "happy" => Color::Yellow,
        "sad" => Color::Blue,
        "angry" => Color::Red,
        "fearful" => Color::Magenta,
        "disgusted" => Color::Green,
        "surprised" => Color::Cyan,
        _ => Color::Reset,
    }
}

// ---------------------------------------------------------------- finestre

pub fn window_box(f: &mut Frame, app: &mut App, a: Rect, w: u16, h: u16, title: &str) -> Rect {
    let (w, h) = (w.min(a.width), h.min(a.height));
    let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(format!(" {title} "));
    let inner = b.inner(r);
    f.render_widget(b, r);
    // I clic fuori dai pulsanti non arrivano a quello che c'è sotto.
    app.hits.push((a, Act::Nothing));
    at(inner, 2, 1, inner.width.saturating_sub(4), inner.height.saturating_sub(1))
}

fn password(f: &mut Frame, app: &mut App, area: Rect) {
    let a = window_box(f, app, area, 50, 8, t!("Password del vault", "Vault password"));
    if app.lock == Lock::Opening {
        f.render_widget(Span::styled(t!("Apro il vault…", "Opening the vault…"), dim()), a);
        return;
    }
    let room = a.width as usize - 1;
    let stars = "•".repeat(app.password.chars().count().min(room));
    f.render_widget(Line::from(vec![stars.into(), "▏".fg(ACCENT)]), a);
    if !app.password_error.is_empty() {
        f.render_widget(Span::from(cut(&app.password_error, a.width as usize)).fg(Color::Red), at(a, 0, 1, a.width, 1));
    }
    let x = put(f, app, a, 0, 3, Span::styled(t!(" Apri (invio) ", " Open (enter) "), chosen()), Some(Act::SendPassword));
    put(f, app, a, x + 1, 3, t!(" Continua senza (esc) ", " Continue without it (esc) ").into(), Some(Act::SkipPassword));
}

/// Nome di un grafico: nuovo o da cambiare.
fn naming(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(n) = &app.naming else { return };
    let (text, new) = (n.text.clone(), n.key.is_none());
    let a = window_box(f, app, area, 50, 7, if new { t!("Nuovo grafico: nome", "New graph: name") } else { t!("Rinomina il grafico", "Rename the graph") });
    // Se non ci sta si vede la fine, dove si scrive.
    let room = a.width.saturating_sub(1) as usize;
    let text: String = text.chars().skip(text.chars().count().saturating_sub(room)).collect();
    f.render_widget(Line::from(vec![text.into(), "▏".fg(ACCENT)]), at(a, 0, 0, a.width, 1));
    let x = put(f, app, a, 0, 2, Span::styled(if new { t!(" Crea (invio) ", " Create (enter) ") } else { t!(" Salva (invio) ", " Save (enter) ") }, chosen()), Some(Act::SaveName));
    put(f, app, a, x + 1, 2, t!(" Annulla (esc) ", " Cancel (esc) ").into(), Some(Act::CancelName));
}

fn help(f: &mut Frame, app: &mut App, area: Rect) {
    let keys: [(&str, &str); 27] = [
        ("m o g v d e, tab", t!("cambia scheda", "switch tab")),
        ("+ −", t!("periodo più lungo / più corto", "longer / shorter period")),
        ("r", t!("rilegge i dati (lo fa da sola ogni minuto)", "reload the data (automatic every minute)")),
        ("p", t!("apre il vault (resta aperto fino allo spegnimento)", "open the vault (stays open until shutdown)")),
        ("l", t!("chiude il vault: poi serve di nuovo la password", "close the vault: the password is needed again")),
        ("F2", t!("lingua: italiano / inglese", "language: English / Italian")),
        ("q, ctrl+c", t!("esce", "quit")),
        ("", ""),
        ("Main Quest", t!("frecce scegli, spazio = fatta / da fare, invio = modifica", "arrows select, space = done / to do, enter = edit")),
        ("", t!("n nuova, canc elimina, , . sposta, u annulla, i nome e unità", "n new, del delete, , . move, u undo, i name and unit")),
        (t!("Oggi", "Overview"), t!("↑↓ riquadro, ←→ giorno, g o invio = modifica il grafico", "↑↓ tile, ←→ day, g or enter = edit the graph")),
        ("", t!("n = nuovo grafico, t = cambia nome, canc = elimina", "n = new graph, t = rename, del = delete")),
        (t!("Grafici", "Graphs"), t!("↑↓ scegli, spazio = mette/toglie o apre la categoria", "↑↓ select, space = add/remove or open the group")),
        ("", t!("←→ giorno, inizio/fine = primo giorno / oggi", "←→ day, home/end = first day / today")),
        ("", t!("/ cerca, f = mostra in Oggi, c = svuota il grafico", "/ search, f = show in Overview, c = clear the graph")),
        ("", t!(", e . = altro grafico, 1–9 = quelli del telefono (anche in Oggi)", ", and . = another graph, 1–9 = the phone's (also in Overview)")),
        (t!("Valori", "Values"), t!("scala: 1–9 e 0 (= 10) salvano subito", "scale: 1–9 and 0 (= 10) save at once")),
        ("", t!("sì/no: s, n · numeri: scrivi e invio", "yes/no: y, n · numbers: type and enter")),
        ("", t!("←→ cambia, invio salva, canc toglie, u annulla", "←→ change, enter save, del remove, u undo")),
        ("", t!("pag↑ pag↓ = giorno prima / dopo", "pg↑ pg↓ = previous / next day")),
        (t!("Esercizi", "Exercises"), t!("invio inizia, spazio pausa (o sempre/mai/a caso)", "enter start, space pause (or always/never/random)")),
        ("", t!("1 2 3 = attention training, respiro lento, meditazione", "1 2 3 = attention training, slow breathing, meditation")),
        ("", t!("a ascolta la categoria, esc ferma, +/− volume", "a listen to the category, esc stop, +/− volume")),
        ("", t!("m mappa (non Main Quest): clic, invio e frecce = posto, canc = a caso", "m map (not Main Quest): click, enter and arrows = place, del = random")),
        ("", ""),
        ("Mouse", t!("clic su tutto, rotella per scorrere", "click anything, wheel to scroll")),
        ("", t!("trascina sul grafico per scegliere il giorno", "drag on the graph to pick a day")),
    ];
    let a = window_box(f, app, area, 74, keys.len() as u16 + 4, t!("Tasti", "Keys"));
    app.hits.push((area, Act::Help));
    let lines: Vec<Line> = keys.iter().map(|(k, d)| Line::from(vec![format!("{k:<16}").fg(ACCENT), (*d).into()])).collect();
    f.render_widget(Paragraph::new(lines), a);
}
