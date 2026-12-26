//! Nomi inglesi di metriche, gruppi, unità e categorie di suoni (stesse parole di `I18n.kt` dell'app Android). I
//! nomi italiani sono quelli dei dati; le metriche personali restano come scritte, se non hanno un nome inglese.

use glance_core::lang::en;
use glance_data::{Metric, custom::Def};

pub fn metric(m: &Metric) -> String {
    if !en() {
        return m.name.clone();
    }
    match m.id.as_str() {
        "mf.kcal" => "Calories",
        "mf.expenditure" => "Energy expenditure",
        "mf.protein" => "Protein",
        "mf.carbs" => "Carbs",
        "mf.fat" => "Fat",
        "mf.caffeine" => "Caffeine",
        "mf.weight" => "Weight",
        "mf.gym" => "Workout",
        "anki.reviews" => "Anki reviews",
        "anki.minutes" => "Study time",
        "anki.learned" => "New cards",
        "pc.active" => "PC use",
        "pc.good" => "PC: positive time",
        "pc.bad" => "PC: negative time",
        "pc.neutral" => "PC: neutral time",
        "pc.first" => "First PC activity",
        "pc.last" => "Last PC activity",
        "events.count" => "Events",
        "gb.steps" => "Steps",
        "gb.intensity" => "Intensity minutes",
        "gb.sleep" => "Sleep",
        "gb.sleep_deep" => "Deep sleep",
        "gb.sleep_score" => "Sleep score",
        "gb.bedtime" => "Fell asleep",
        "gb.wake" => "Woke up",
        "gb.hr_rest" => "Resting HR",
        "gb.hrv" => "Overnight HRV",
        "gb.stress" => "Average stress",
        "gb.energy" => "Body Battery max",
        "gb.resp" => "Respiration",
        "gb.spo2" => "Overnight SpO2",
        "gb.spo2_min" => "Lowest SpO2",
        "pvt.rt" => "PVT: median RT",
        "pvt.lapses" => "PVT: lapses",
        "pvt.rt_am" => "PVT: morning RT",
        "pvt.rt_pm" => "PVT: afternoon RT",
        "pvt.rt_bat" => "PVT battery: median RT",
        "pvt.lapses_bat" => "PVT battery: lapses",
        "sart.commission" => "SART: errors on 3",
        "sart.omission" => "SART: misses",
        "sart.rt" => "SART: mean RT",
        "sart.rt_cv" => "SART: RT variability",
        "sart.wander" => "SART: mind elsewhere",
        "sart.blank" => "SART: mind blank",
        "sart.sleepy" => "SART: sleepy",
        "nback.dprime" => "2-back: d'",
        "nback.hits" => "2-back: targets hit",
        "nback.fa" => "2-back: false alarms",
        "nback.rt" => "2-back: RT",
        "att.minutes" => "Attention training",
        "breath.minutes" => "Slow breathing",
        "meditation.minutes" => "Meditation",
        "breath.wave" => "Breathing: heart wave",
        "breath.sync" => "Breathing: heart in step",
        "breath.pace" => "Breathing: pace",
        "phone.unlocks" => "Phone unlocks",
        "sonno.n" => "Sleepy: times",
        "sonno.first_pm" => "Sleepy: first after noon",
        id => match id.strip_prefix("emo.") {
            Some(e) => return format!("Emotion: {}", crate::att::label(e)),
            None if m.name_en.trim().is_empty() => return m.name.clone(),
            None => return m.name_en.trim().into(),
        },
    }
    .into()
}

pub fn def(d: &Def) -> String {
    if en() && !d.name_en.trim().is_empty() { d.name_en.trim().into() } else { d.name.trim().into() }
}

/// Descrizioni dei livelli.
pub fn levels(d: &Def) -> &[String] {
    if en() && d.levels_en.iter().any(|l| !l.is_empty()) { &d.levels_en } else { &d.levels }
}

pub fn group(g: &str) -> &str {
    if !en() {
        return g;
    }
    match g {
        "Personali" => "Personal",
        "Studio" => "Study",
        "Alimentazione" => "Nutrition",
        "Cibi" => "Foods",
        "Corpo" => "Body",
        "Allenamento" => "Training",
        "Emozioni" => "Emotions",
        "Sonno" => "Sleep",
        "Salute" => "Health",
        "Movimento" => "Activity",
        "Telefono" => "Phone",
        "Vigilanza" => "Alertness",
        "Attenzione" => "Attention",
        "Esercizi" => "Exercises",
        "Memoria di lavoro" => "Working memory",
        g => g,
    }
}

pub fn unit(u: &str) -> &str {
    if !en() {
        return u;
    }
    match u {
        "carte" => "cards",
        "passi" => "steps",
        "resp/min" => "breaths/min",
        u => u,
    }
}

pub use glance_att::nomi::category;
