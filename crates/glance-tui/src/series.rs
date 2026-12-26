//! Serie da mostrare: periodi, medie, tendenza e testo dei valori (stesse regole di `Stats.kt`).

use glance_core::{t, tf};
use chrono::{Datelike, Days, NaiveDate};
use glance_data::Metric;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    W,
    M,
    Q,
    H,
    Y,
}

impl Period {
    pub const ALL: [Period; 5] = [Period::W, Period::M, Period::Q, Period::H, Period::Y];

    pub fn days(self) -> i64 {
        match self {
            Period::W => 7,
            Period::M => 30,
            Period::Q => 90,
            Period::H => 182,
            Period::Y => 365,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Period::W => t!("7g", "7d"),
            Period::M => t!("30g", "30d"),
            Period::Q => t!("90g", "90d"),
            Period::H => "6m",
            Period::Y => t!("1a", "1y"),
        }
    }

    pub fn from(self, today: NaiveDate) -> NaiveDate {
        back(today, self.days() - 1)
    }

    /// Periodo più lungo (`step` = 1) o più corto (−1); agli estremi resta com'è.
    pub fn step(self, step: isize) -> Self {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[i.saturating_add_signed(step).min(Self::ALL.len() - 1)]
    }
}

pub fn back(d: NaiveDate, days: i64) -> NaiveDate {
    d.checked_sub_days(Days::new(days.max(0) as u64)).unwrap_or(d)
}

/// Punti (giorni da `from`, valore) nel periodo, estremi compresi.
pub fn window(m: &Metric, from: NaiveDate, to: NaiveDate) -> Vec<(f64, f64)> {
    if from > to {
        return vec![];
    }
    m.days.range(from..=to).map(|(d, v)| ((*d - from).num_days() as f64, *v)).collect()
}

/// Linea del grafico: 7 giorni com'è, 30 e 90 media mobile di 7 giorni, oltre medie settimanali.
pub fn line(raw: &[(f64, f64)], period: Period, from: NaiveDate) -> Vec<(f64, f64)> {
    match period {
        Period::W => raw.to_vec(),
        Period::M | Period::Q => raw
            .iter()
            .map(|&(x, _)| (x, mean(raw.iter().filter(|p| (p.0 - x).abs() <= 3.0).map(|p| p.1)).unwrap_or(0.0)))
            .collect(),
        Period::H | Period::Y => {
            // Settimane da lunedì; il punto sta a metà dei giorni che ha.
            let shift = from.weekday().num_days_from_monday() as f64;
            raw.chunk_by(|a, b| ((a.0 + shift) / 7.0).floor() == ((b.0 + shift) / 7.0).floor())
                .map(|w| (mean(w.iter().map(|p| p.0)).unwrap_or(0.0), mean(w.iter().map(|p| p.1)).unwrap_or(0.0)))
                .collect()
        }
    }
}

pub fn mean(it: impl Iterator<Item = f64>) -> Option<f64> {
    let (n, s) = it.fold((0u32, 0.0), |(n, s), v| (n + 1, s + v));
    (n > 0).then(|| s / n as f64)
}

pub fn bounds(p: &[(f64, f64)]) -> Option<(f64, f64)> {
    p.iter().map(|p| p.1).fold(None, |b, v| Some(b.map_or((v, v), |(lo, hi): (f64, f64)| (lo.min(v), hi.max(v)))))
}

/// Seconda metà contro la prima: 1 sale, −1 scende, 0 stabile (sotto il 3% dell'escursione) o pochi dati.
pub fn trend(p: &[(f64, f64)]) -> i8 {
    if p.len() < 4 {
        return 0;
    }
    let half = p.len() / 2;
    let avg = |s: &[(f64, f64)]| mean(s.iter().map(|p| p.1)).unwrap_or(0.0);
    let Some((lo, hi)) = bounds(p) else { return 0 };
    if hi - lo < 1e-9 {
        return 0;
    }
    match (avg(&p[p.len() - half..]) - avg(&p[..half])) / (hi - lo) {
        d if d > 0.03 => 1,
        d if d < -0.03 => -1,
        _ => 0,
    }
}

/// Punto per le migliaia e virgola per i decimali; in inglese il contrario.
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v.abs());
    let (int, dec) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out.push(t!('.', ','));
        }
        out.push(c);
    }
    if let Some(d) = dec {
        out.push(t!(',', '.'));
        out += d;
    }
    out
}

/// Valore (o media) con l'unità della metrica.
pub fn format(m: &Metric, v: f64) -> String {
    match m.unit.as_str() {
        "ora" => {
            let t = ((v * 60.0).round() as i64).max(0);
            format!("{}:{:02}", t / 60 % 24, t % 60)
        }
        "h" => {
            let t = (v * 60.0).round() as i64;
            if t < 60 { format!("{t} min") } else { format!("{} h {:02}", t / 60, t % 60) }
        }
        "sì/no" => format!("{}%", (v * 100.0).round()),
        "/10" => format!("{}/10", number(v, 1)),
        "%" => format!("{}%", number(v, m.decimals as usize)),
        "" => number(v, m.decimals as usize),
        u => format!("{} {}", number(v, m.decimals as usize), crate::nomi::unit(u)),
    }
}

/// Valore di un solo giorno: come `format`, ma i sì/no a parole e le scale senza decimali inutili.
pub fn format_day(m: &Metric, v: f64) -> String {
    match m.unit.as_str() {
        "sì/no" => if v >= 0.5 { t!("Sì", "Yes") } else { "No" }.into(),
        "/10" if v.fract() == 0.0 => format!("{v:.0}/10"),
        _ => format(m, v),
    }
}

/// Media del periodo; per i sì/no i giorni "sì".
pub fn summary(m: &Metric, p: &[(f64, f64)]) -> String {
    match mean(p.iter().map(|p| p.1)) {
        None => "—".into(),
        Some(_) if m.unit == "sì/no" => tf!("{}/{} giorni", "{}/{} days", p.iter().filter(|p| p.1 >= 0.5).count(), p.len()),
        // Una media piccola di conteggi (0,4 carte) arrotondata all'intero non direbbe niente.
        Some(a) if m.decimals == 0 && a != 0.0 && a.abs() < 10.0 && !matches!(m.unit.as_str(), "ora" | "h" | "/10") => format(&Metric { decimals: 1, days: Default::default(), ..m.clone() }, a),
        Some(a) => format(m, a),
    }
}

const DAYS: [&str; 7] = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"];
const DAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];

/// t!("oggi", "today"), t!("ieri", "yesterday") o "gio 24 dic" (con l'anno se è un altro).
pub fn day_name(d: NaiveDate, today: NaiveDate) -> String {
    match (today - d).num_days() {
        0 => t!("oggi", "today").into(),
        1 => t!("ieri", "yesterday").into(),
        _ => date_name(d, d.year() != today.year()),
    }
}

/// "gio 24 dic", con l'anno se richiesto.
pub fn date_name(d: NaiveDate, year: bool) -> String {
    let y = if year { format!(" {}", d.year()) } else { String::new() };
    format!("{} {} {}{y}", t!(DAYS, DAYS_EN)[d.weekday().num_days_from_monday() as usize], d.day(), t!(MONTHS, MONTHS_EN)[d.month0() as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(unit: &str, dec: u8) -> Metric {
        Metric::new("x", "X", unit, "G", dec)
    }

    #[test]
    fn testo_dei_valori() {
        assert_eq!(number(12345.6, 0), "12.346");
        assert_eq!(number(-1234.5, 1), "-1.234,5");
        assert_eq!(number(-0.01, 1), "0,0");
        assert_eq!(number(999.0, 0), "999");
        assert_eq!(format(&m("h", 1), 0.5), "30 min");
        assert_eq!(format(&m("h", 1), 8.1), "8 h 06");
        assert_eq!(format(&m("ora", 1), 24.5), "0:30");
        assert_eq!(format_day(&m("sì/no", 0), 1.0), "Sì");
        assert_eq!(format_day(&m("/10", 1), 7.0), "7/10");
        assert_eq!(format(&m("/10", 1), 7.25), "7,2/10");
        assert_eq!(summary(&m("sì/no", 0), &[(0.0, 1.0), (1.0, 0.0), (2.0, 1.0)]), "2/3 giorni");
        assert_eq!(summary(&m("", 0), &[]), "—");
        assert_eq!(summary(&m("carte", 0), &[(0.0, 1.0), (1.0, 0.0)]), "0,5 carte");
        assert_eq!(summary(&m("carte", 0), &[(0.0, 31.0), (1.0, 30.0)]), "30 carte");
    }

    #[test]
    fn linea_e_tendenza() {
        let raw: Vec<(f64, f64)> = (0..30).map(|i| (i as f64, i as f64)).collect();
        assert_eq!(trend(&raw), 1);
        assert_eq!(trend(&raw[..3]), 0);
        assert_eq!(line(&raw, Period::W, "2026-12-01".parse().unwrap()), raw);
        assert_eq!(line(&raw, Period::M, "2026-12-01".parse().unwrap())[10].1, 10.0);
        // 2026-12-01 è martedì: la prima settimana ha 6 giorni (0–5).
        let w = line(&raw, Period::Y, "2026-12-01".parse().unwrap());
        assert_eq!((w[0], w[1]), ((2.5, 2.5), (9.0, 9.0)));
    }

    #[test]
    fn giorni_e_periodi() {
        let t: NaiveDate = "2026-12-25".parse().unwrap();
        assert_eq!(day_name(t, t), "oggi");
        assert_eq!(day_name(back(t, 2), t), "mer 23 dic");
        assert_eq!(day_name("2025-12-25".parse().unwrap(), t), "gio 25 dic 2025");
        assert_eq!(Period::W.step(-1), Period::W);
        assert_eq!(Period::H.step(1), Period::Y);
        assert_eq!(Period::Y.step(1), Period::Y);
    }
}
