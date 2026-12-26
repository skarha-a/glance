//! Test cognitivi brevi fatti sul telefono nella batteria da 5 minuti (PVT 120 s → SART → 2-back), oltre al PVT (vedi docs/PIANO.md, "SART, 2-back, sonnolenza"):
//! - **SART** (Sustained Attention to Response Task, Robertson et al., Neuropsychologia 1997) con domande sul
//!   pensiero: `data/<dispositivo>/sart/<id>.glc`;
//! - **2-back** con lettere (memoria di lavoro): `data/<dispositivo>/nback/<id>.glc`;
//! - **"Ho sonno adesso"**: evento con KSS (Åkerstedt & Gillberg 1990): `data/<dispositivo>/sonno/<id>.glc`.
//!
//! Stessa convenzione del PVT: un file cifrato per sessione, scritto con la chiave pubblica; KSS 1–9, nebbia
//! 0–10 e contesto (id di `pvt::CONTEXTS`) scelti prima del test; `summary` ricalcolato dalle prove a ogni
//! salvataggio e lettura. Le sessioni della stessa batteria hanno lo stesso `battery` (id, vuoto = test da solo).

use crate::Metric;
use crate::pvt::CONTEXTS;
use anyhow::{Result, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Timelike};
use glance_core::{PublicKey, SecretKey, Vault, vault::valid_name};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;

pub const SART: &str = "sart";
pub const NBACK: &str = "nback";
pub const SONNO: &str = "sonno";

/// SART della batteria da 5 minuti: 108 prove (12 per cifra 1–9), cifra 250 ms + maschera 900 ms; il 3 è il no-go.
pub const SART_TRIALS: usize = 108;
pub const SART_NOGO: u8 = 3;
pub const SART_SOA_MS: f64 = 1150.0;
/// Risposte alle domande sul pensiero.
pub const PROBE_ANSWERS: [&str; 4] = ["on_task", "mind_wandering", "blank", "sleepy"];
/// 2-back della batteria: 30 stimoli, lettera 500 ms + 1300 ms, 10 bersagli.
pub const NBACK_TRIALS: usize = 30;
pub const NBACK_SOA_MS: f64 = 1800.0;

fn round(x: f64, nd: usize) -> f64 {
    format!("{x:.nd$}").parse().unwrap_or(x)
}

fn mean(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

fn local(start: i64, off: i32) -> Option<NaiveDateTime> {
    DateTime::from_timestamp(start + off as i64 * 60, 0).map(|d| d.naive_utc())
}

/// Controlli comuni a tutte le sessioni.
fn check_head(format: u32, id: &str, start: i64, off: i32, kss: u8) -> Result<()> {
    if format != 1 {
        bail!("formato sconosciuto: {format}");
    }
    if !valid_name(id) {
        bail!("id non valido");
    }
    if !(1..=9).contains(&kss) {
        bail!("KSS fuori scala (1–9)");
    }
    if start < 1_500_000_000 || off.abs() > 18 * 60 {
        bail!("inizio non valido");
    }
    Ok(())
}

fn check_test(fog: u8, duration_s: f64, context: &[String]) -> Result<()> {
    if fog > 10 {
        bail!("nebbia mentale fuori scala (0–10)");
    }
    if !(duration_s.is_finite() && duration_s > 0.0 && duration_s <= 900.0) {
        bail!("durata non valida");
    }
    if context.len() > CONTEXTS.len() || !context.iter().all(|c| CONTEXTS.iter().any(|(i, _)| i == c)) {
        bail!("contesto non valido");
    }
    Ok(())
}

fn fin(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

// ---------------------------------------------------------------- SART

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SartTrial {
    pub n: u32,
    pub digit: u8,
    /// Taglia del carattere, 0–4 (48, 72, 94, 100, 120 sp; attribuite a Robertson 1997 ma NON verificate sul full text; per cifra
    /// 12 prove = ogni taglia 2 volte + 2 taglie a caso).
    pub size: u8,
    pub tap: bool,
    /// Dall'inizio della cifra al primo tocco (solo se `tap`); finestra = fino alla cifra successiva.
    pub rt_ms: Option<f64>,
    /// Dall'inizio del test all'inizio della cifra.
    pub t_ms: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Probe {
    /// Domanda mostrata dopo la prova numero `after`.
    pub after: u32,
    /// on_task | mind_wandering | blank | sleepy
    pub answer: String,
    pub t_ms: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SartSummary {
    pub n_trials: u32,
    pub n_nogo: u32,
    /// Tocchi sul 3, % dei 3.
    pub commission_pct: f64,
    /// Nessun tocco su una cifra diversa dal 3, % delle cifre go.
    pub omission_pct: f64,
    /// TR medio dei tocchi corretti (cifre go).
    pub rt_mean_ms: Option<f64>,
    /// Coefficiente di variazione del TR (DS campionaria / media).
    pub rt_cv: Option<f64>,
    pub n_probes: u32,
    pub on_task_pct: Option<f64>,
    pub mind_wandering_pct: Option<f64>,
    pub blank_pct: Option<f64>,
    pub sleepy_pct: Option<f64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SartSession {
    pub format: u32,
    pub id: String,
    /// Id della batteria (stesso per PVT, SART e 2-back fatti in fila); vuoto = test da solo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub battery: String,
    pub start: i64,
    pub utc_offset_min: i32,
    pub duration_s: f64,
    pub kss: u8,
    pub fog: u8,
    #[serde(default)]
    pub context: Vec<String>,
    #[serde(default)]
    pub summary: SartSummary,
    pub trials: Vec<SartTrial>,
    #[serde(default)]
    pub probes: Vec<Probe>,
}

/// Esiti; `None` se mancano cifre go o no-go.
pub fn sart_summary(trials: &[SartTrial], probes: &[Probe]) -> Option<SartSummary> {
    let nogo: Vec<&SartTrial> = trials.iter().filter(|t| t.digit == SART_NOGO).collect();
    let go: Vec<&SartTrial> = trials.iter().filter(|t| t.digit != SART_NOGO).collect();
    if nogo.is_empty() || go.is_empty() {
        return None;
    }
    let rts: Vec<f64> = go.iter().filter(|t| t.tap).filter_map(|t| t.rt_ms).collect();
    let m = mean(&rts);
    let cv = m.filter(|m| rts.len() >= 2 && *m > 0.0).map(|m| {
        let var = rts.iter().map(|r| (r - m).powi(2)).sum::<f64>() / (rts.len() - 1) as f64;
        var.sqrt() / m
    });
    let np = probes.len();
    let pct = |a: &str| (np > 0).then(|| round(100.0 * probes.iter().filter(|p| p.answer == a).count() as f64 / np as f64, 1));
    Some(SartSummary {
        n_trials: trials.len() as u32,
        n_nogo: nogo.len() as u32,
        commission_pct: round(100.0 * nogo.iter().filter(|t| t.tap).count() as f64 / nogo.len() as f64, 1),
        omission_pct: round(100.0 * go.iter().filter(|t| !t.tap).count() as f64 / go.len() as f64, 1),
        rt_mean_ms: m.map(|x| round(x, 1)),
        rt_cv: cv.map(|x| round(x, 3)),
        n_probes: np as u32,
        on_task_pct: pct("on_task"),
        mind_wandering_pct: pct("mind_wandering"),
        blank_pct: pct("blank"),
        sleepy_pct: pct("sleepy"),
    })
}

impl SartSession {
    pub fn validate(&self) -> Result<()> {
        check_head(self.format, &self.id, self.start, self.utc_offset_min, self.kss)?;
        check_test(self.fog, self.duration_s, &self.context)?;
        if !self.battery.is_empty() && !valid_name(&self.battery) {
            bail!("id della batteria non valido");
        }
        if self.trials.len() > 1000 || self.probes.len() > 50 {
            bail!("troppe prove");
        }
        for (i, t) in self.trials.iter().enumerate() {
            let ok = t.n as usize == i + 1
                && (1..=9).contains(&t.digit)
                && t.size <= 4
                && fin(t.t_ms)
                && match (t.tap, t.rt_ms) {
                    (true, Some(r)) => fin(r) && r < 2.0 * SART_SOA_MS,
                    (false, None) => true,
                    _ => false,
                };
            if !ok {
                bail!("prova {} non valida", i + 1);
            }
        }
        let mut last = 0;
        for p in &self.probes {
            if p.after <= last || p.after as usize > self.trials.len() || !PROBE_ANSWERS.contains(&p.answer.as_str()) || !fin(p.t_ms) {
                bail!("domanda dopo la prova {} non valida", p.after);
            }
            last = p.after;
        }
        if sart_summary(&self.trials, &self.probes).is_none() {
            bail!("servono cifre go e no-go");
        }
        Ok(())
    }

    pub fn local_start(&self) -> Option<NaiveDateTime> {
        local(self.start, self.utc_offset_min)
    }

    pub fn standard(&self) -> bool {
        self.trials.len() == SART_TRIALS
    }
}

// ---------------------------------------------------------------- 2-back

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NbackTrial {
    pub n: u32,
    pub letter: String,
    /// Stessa lettera di due posizioni prima.
    pub target: bool,
    pub tap: bool,
    pub rt_ms: Option<f64>,
    pub t_ms: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct NbackSummary {
    pub n_trials: u32,
    pub n_targets: u32,
    pub hits: u32,
    pub false_alarms: u32,
    /// % dei bersagli toccati.
    pub hit_pct: f64,
    /// % dei non bersagli toccati.
    pub fa_pct: f64,
    /// d' con la correzione loglineare (Hautus 1995): H = (hit + 0,5)/(bersagli + 1), FA idem.
    pub dprime: f64,
    /// TR medio dei bersagli toccati.
    pub rt_hit_ms: Option<f64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NbackSession {
    pub format: u32,
    pub id: String,
    /// Id della batteria (stesso per PVT, SART e 2-back fatti in fila); vuoto = test da solo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub battery: String,
    pub start: i64,
    pub utc_offset_min: i32,
    pub duration_s: f64,
    pub kss: u8,
    pub fog: u8,
    #[serde(default)]
    pub context: Vec<String>,
    #[serde(default)]
    pub summary: NbackSummary,
    pub trials: Vec<NbackTrial>,
}

/// Inversa della normale standard (Acklam; errore relativo < 1,2e-9).
#[allow(clippy::excessive_precision)] // costanti pubblicate da Acklam, lasciate come nell'originale
pub fn probit(p: f64) -> f64 {
    const A: [f64; 6] = [-3.969683028665376e+01, 2.209460984245205e+02, -2.759285104469687e+02, 1.383577518672690e+02, -3.066479806614716e+01, 2.506628277459239e+00];
    const B: [f64; 5] = [-5.447609879822406e+01, 1.615858368580409e+02, -1.556989798598866e+02, 6.680131188771972e+01, -1.328068155288572e+01];
    const C: [f64; 6] = [-7.784894002430293e-03, -3.223964580411365e-01, -2.400758277161838e+00, -2.549732539343734e+00, 4.374664141464968e+00, 2.938163982698783e+00];
    const D: [f64; 4] = [7.784695709041462e-03, 3.224671290700398e-01, 2.445134137142996e+00, 3.754408661907416e+00];
    let pl = 0.02425;
    let tail = |q: f64| (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5]) / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0);
    if p < pl {
        tail((-2.0 * p.ln()).sqrt())
    } else if p > 1.0 - pl {
        -tail((-2.0 * (1.0 - p).ln()).sqrt())
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    }
}

/// Esiti; `None` se mancano bersagli o non bersagli.
pub fn nback_summary(trials: &[NbackTrial]) -> Option<NbackSummary> {
    let nt = trials.iter().filter(|t| t.target).count();
    let nn = trials.len() - nt;
    if nt == 0 || nn == 0 {
        return None;
    }
    let hits = trials.iter().filter(|t| t.target && t.tap).count();
    let fa = trials.iter().filter(|t| !t.target && t.tap).count();
    let h = (hits as f64 + 0.5) / (nt as f64 + 1.0);
    let f = (fa as f64 + 0.5) / (nn as f64 + 1.0);
    let rts: Vec<f64> = trials.iter().filter(|t| t.target && t.tap).filter_map(|t| t.rt_ms).collect();
    Some(NbackSummary {
        n_trials: trials.len() as u32,
        n_targets: nt as u32,
        hits: hits as u32,
        false_alarms: fa as u32,
        hit_pct: round(100.0 * hits as f64 / nt as f64, 1),
        fa_pct: round(100.0 * fa as f64 / nn as f64, 1),
        dprime: round(probit(h) - probit(f), 3),
        rt_hit_ms: mean(&rts).map(|x| round(x, 1)),
    })
}

impl NbackSession {
    pub fn validate(&self) -> Result<()> {
        check_head(self.format, &self.id, self.start, self.utc_offset_min, self.kss)?;
        check_test(self.fog, self.duration_s, &self.context)?;
        if !self.battery.is_empty() && !valid_name(&self.battery) {
            bail!("id della batteria non valido");
        }
        if self.trials.len() > 500 {
            bail!("troppe prove");
        }
        for (i, t) in self.trials.iter().enumerate() {
            let one = t.letter.len() == 1 && t.letter.bytes().all(|b| b.is_ascii_uppercase());
            // Il bersaglio deve essere coerente con la sequenza.
            let target = i >= 2 && self.trials[i - 2].letter == t.letter;
            let ok = t.n as usize == i + 1
                && one
                && t.target == target
                && fin(t.t_ms)
                && match (t.tap, t.rt_ms) {
                    (true, Some(r)) => fin(r) && r < 2.0 * NBACK_SOA_MS,
                    (false, None) => true,
                    _ => false,
                };
            if !ok {
                bail!("prova {} non valida", i + 1);
            }
        }
        if nback_summary(&self.trials).is_none() {
            bail!("servono bersagli e non bersagli");
        }
        Ok(())
    }

    pub fn local_start(&self) -> Option<NaiveDateTime> {
        local(self.start, self.utc_offset_min)
    }

    pub fn standard(&self) -> bool {
        self.trials.len() == NBACK_TRIALS
    }
}

// ---------------------------------------------------------------- "Ho sonno adesso"

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SonnoEvent {
    pub format: u32,
    pub id: String,
    /// Istante del tocco, secondi Unix.
    pub start: i64,
    pub utc_offset_min: i32,
    pub kss: u8,
}

impl SonnoEvent {
    pub fn validate(&self) -> Result<()> {
        check_head(self.format, &self.id, self.start, self.utc_offset_min, self.kss)
    }

    pub fn local_start(&self) -> Option<NaiveDateTime> {
        local(self.start, self.utc_offset_min)
    }
}

// ---------------------------------------------------------------- vault, comune

/// Una sessione letta dal vault, con percorso e dispositivo.
#[derive(Serialize, Debug, Clone)]
pub struct Stored<T> {
    pub rel: String,
    pub device: String,
    #[serde(flatten)]
    pub session: T,
}

pub trait Kind: Serialize + DeserializeOwned + Clone + Send + Sync {
    const SOURCE: &'static str;
    fn check(&self) -> Result<()>;
    /// Ricalcola `summary` dalle prove (niente per gli eventi).
    fn fill(&mut self) {}
    fn id(&self) -> &str;
    fn start(&self) -> i64;
}

impl Kind for SartSession {
    const SOURCE: &'static str = SART;
    fn check(&self) -> Result<()> {
        self.validate()
    }
    fn fill(&mut self) {
        self.summary = sart_summary(&self.trials, &self.probes).unwrap_or_default();
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn start(&self) -> i64 {
        self.start
    }
}

impl Kind for NbackSession {
    const SOURCE: &'static str = NBACK;
    fn check(&self) -> Result<()> {
        self.validate()
    }
    fn fill(&mut self) {
        self.summary = nback_summary(&self.trials).unwrap_or_default();
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn start(&self) -> i64 {
        self.start
    }
}

impl Kind for SonnoEvent {
    const SOURCE: &'static str = SONNO;
    fn check(&self) -> Result<()> {
        self.validate()
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn start(&self) -> i64 {
        self.start
    }
}

pub fn save<T: Kind>(vault: &Vault, pk: &PublicKey, device: &str, s: &T) -> Result<String> {
    s.check()?;
    let mut s = s.clone();
    s.fill();
    let rel = Vault::rel_path(device, T::SOURCE, s.id())?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(&s)?)?;
    Ok(rel)
}

/// Tutte le sessioni valide di tutti i dispositivi, dalla più vecchia.
pub fn load<T: Kind>(vault: &Vault, sk: &SecretKey) -> Result<Vec<Stored<T>>> {
    let rels: Vec<(String, String)> = vault.list()?.into_iter().filter_map(|r| crate::device_of(&r, T::SOURCE).map(|d| (r, d))).collect();
    let parsed = crate::par_map(&rels, |(rel, _)| {
        crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<T>(&p).ok()).filter(|s| s.check().is_ok())
    });
    let mut out: Vec<Stored<T>> = rels
        .into_iter()
        .zip(parsed)
        .filter_map(|((rel, device), s)| {
            let mut s = s?;
            s.fill();
            Some(Stored { rel, device, session: s })
        })
        .collect();
    out.sort_by(|a, b| (a.session.start(), a.session.id()).cmp(&(b.session.start(), b.session.id())));
    Ok(out)
}

/// Elimina una sessione: solo `data/<dispositivo>/{sart,nback,sonno}/<id>.glc`.
pub fn delete(vault: &Vault, rel: &str) -> Result<()> {
    if ![SART, NBACK, SONNO].iter().any(|s| crate::device_of(rel, s).is_some()) {
        bail!("non è una sessione dei test: {rel}");
    }
    std::fs::remove_file(vault.root.join(rel))?;
    Ok(())
}

// ---------------------------------------------------------------- metriche

fn day_mean<T>(list: &[&T], f: impl Fn(&T) -> Option<f64>) -> Option<f64> {
    mean(&list.iter().filter_map(|s| f(s)).collect::<Vec<_>>())
}

/// SART (gruppo "Attenzione", solo sessioni da 108 prove): medie delle sessioni del giorno; le domande sul
/// pensiero sono contate insieme (risposte del giorno / domande del giorno).
pub fn sart_metrics(sessions: &[Stored<SartSession>]) -> Vec<Metric> {
    let mut by_day: BTreeMap<NaiveDate, Vec<&SartSession>> = BTreeMap::new();
    for s in sessions.iter().map(|s| &s.session).filter(|s| s.standard()) {
        if let Some(t) = s.local_start() {
            by_day.entry(t.date()).or_default().push(s);
        }
    }
    let mk = |id: &str, name: &str, unit: &str, dec: u8, b: &str| Metric::new(id, name, unit, "Attenzione", dec).with_better(b);
    let mut com = mk("sart.commission", "SART: errori sul 3", "%", 0, "lower");
    let mut om = mk("sart.omission", "SART: omissioni", "%", 1, "lower");
    let mut rt = mk("sart.rt", "SART: TR medio", "ms", 0, "");
    let mut cv = mk("sart.rt_cv", "SART: variabilità del TR", "", 2, "lower");
    let mut wand = mk("sart.wander", "SART: testa altrove", "%", 0, "lower");
    let mut blank = mk("sart.blank", "SART: testa vuota", "%", 0, "lower");
    let mut sleepy = mk("sart.sleepy", "SART: sonnolenza", "%", 0, "lower");
    for (day, list) in &by_day {
        let put = |m: &mut Metric, v: Option<f64>| {
            if let Some(v) = v {
                m.days.insert(*day, v);
            }
        };
        put(&mut com, day_mean(list, |s| Some(s.summary.commission_pct)));
        put(&mut om, day_mean(list, |s| Some(s.summary.omission_pct)));
        put(&mut rt, day_mean(list, |s| s.summary.rt_mean_ms));
        put(&mut cv, day_mean(list, |s| s.summary.rt_cv));
        let np: usize = list.iter().map(|s| s.probes.len()).sum();
        let pct = |a: &str| (np > 0).then(|| 100.0 * list.iter().flat_map(|s| &s.probes).filter(|p| p.answer == a).count() as f64 / np as f64);
        put(&mut wand, pct("mind_wandering"));
        put(&mut blank, pct("blank"));
        put(&mut sleepy, pct("sleepy"));
    }
    vec![com, om, rt, cv, wand, blank, sleepy].into_iter().filter(|m| !m.days.is_empty()).collect()
}

/// 2-back (gruppo "Memoria di lavoro", solo sessioni da 30 stimoli): medie delle sessioni del giorno.
pub fn nback_metrics(sessions: &[Stored<NbackSession>]) -> Vec<Metric> {
    let mut by_day: BTreeMap<NaiveDate, Vec<&NbackSession>> = BTreeMap::new();
    for s in sessions.iter().map(|s| &s.session).filter(|s| s.standard()) {
        if let Some(t) = s.local_start() {
            by_day.entry(t.date()).or_default().push(s);
        }
    }
    let mk = |id: &str, name: &str, unit: &str, dec: u8, b: &str| Metric::new(id, name, unit, "Memoria di lavoro", dec).with_better(b);
    let mut dp = mk("nback.dprime", "2-back: d'", "", 2, "higher");
    let mut hit = mk("nback.hits", "2-back: bersagli presi", "%", 0, "higher");
    let mut fa = mk("nback.fa", "2-back: falsi allarmi", "%", 0, "lower");
    let mut rt = mk("nback.rt", "2-back: TR", "ms", 0, "lower");
    for (day, list) in &by_day {
        for (m, v) in [
            (&mut dp, day_mean(list, |s| Some(s.summary.dprime))),
            (&mut hit, day_mean(list, |s| Some(s.summary.hit_pct))),
            (&mut fa, day_mean(list, |s| Some(s.summary.fa_pct))),
            (&mut rt, day_mean(list, |s| s.summary.rt_hit_ms)),
        ] {
            if let Some(v) = v {
                m.days.insert(*day, v);
            }
        }
    }
    vec![dp, hit, fa, rt].into_iter().filter(|m| !m.days.is_empty()).collect()
}

/// "Ho sonno adesso" (gruppo "Vigilanza"): eventi del giorno e ora (decimale) del primo dalle 12 in poi.
pub fn sonno_metrics(events: &[Stored<SonnoEvent>]) -> Vec<Metric> {
    let mut n = Metric::new("sonno.n", "Ho sonno: volte", "", "Vigilanza", 0).with_better("lower");
    let mut first = Metric::new("sonno.first_pm", "Ho sonno: primo dopo le 12", "h", "Vigilanza", 1);
    for e in events {
        let Some(t) = e.session.local_start() else { continue };
        n.add(t.date(), 1.0);
        let h = t.hour() as f64 + t.minute() as f64 / 60.0;
        if h >= 12.0 {
            let v = first.days.entry(t.date()).or_insert(h);
            *v = v.min(h);
        }
    }
    vec![n, first].into_iter().filter(|m| !m.days.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_vault as vault;

    fn st(n: u32, digit: u8, rt: Option<f64>) -> SartTrial {
        SartTrial { n, digit, size: (n % 5) as u8, tap: rt.is_some(), rt_ms: rt, t_ms: n as f64 * SART_SOA_MS }
    }

    fn probe(after: u32, a: &str) -> Probe {
        Probe { after, answer: a.into(), t_ms: after as f64 * SART_SOA_MS }
    }

    /// B-12: TR tutti a 0 ms (validi per `validate`): la variabilità non deve diventare NaN,
    /// che nel JSON dei giorni diventa `null` e passerebbe come valore del giorno.
    #[test]
    fn b12_cv_con_tr_nulli_non_nan() {
        let t = [st(1, 1, Some(0.0)), st(2, 2, Some(0.0)), st(3, 3, None)];
        let s = sart_summary(&t, &[]).unwrap();
        assert!(s.rt_cv.is_none_or(|x| x.is_finite()), "rt_cv = {:?}", s.rt_cv);
    }

    #[test]
    fn sart_esiti_a_mano() {
        // 2 no-go (uno toccato), 4 go (uno mancato), TR 300, 400, 500 → media 400, DS 100, CV 0,25.
        let t = [st(1, 1, Some(300.0)), st(2, 3, Some(250.0)), st(3, 5, None), st(4, 3, None), st(5, 9, Some(400.0)), st(6, 2, Some(500.0))];
        let p = [probe(2, "on_task"), probe(4, "blank"), probe(5, "blank"), probe(6, "sleepy")];
        let s = sart_summary(&t, &p).unwrap();
        assert_eq!(
            s,
            SartSummary {
                n_trials: 6,
                n_nogo: 2,
                commission_pct: 50.0,
                omission_pct: 25.0,
                rt_mean_ms: Some(400.0),
                rt_cv: Some(0.25),
                n_probes: 4,
                on_task_pct: Some(25.0),
                mind_wandering_pct: Some(0.0),
                blank_pct: Some(50.0),
                sleepy_pct: Some(25.0),
            }
        );
        assert!(sart_summary(&[st(1, 1, Some(300.0))], &[]).is_none(), "senza no-go");
        let s = sart_summary(&t, &[]).unwrap();
        assert_eq!((s.n_probes, s.blank_pct), (0, None));
    }

    #[test]
    fn dprime_hautus() {
        // probit su valori noti.
        for (p, z) in [(0.5, 0.0), (0.975, 1.959964), (0.025, -1.959964), (0.8413447, 1.0), (0.001, -3.090232)] {
            assert!((probit(p) - z).abs() < 1e-5, "{p}");
        }
        // (dati costruiti, non della batteria) 20 bersagli, 15 presi; 42 non bersagli, 3 falsi allarmi:
        // H = 15,5/21 = 0,738095, F = 3,5/43 = 0,081395 → z = 0,637922 − (−1,395418) = 2,033 (scipy.stats.norm.ppf).
        let mut t = vec![];
        for i in 0..62u32 {
            let target = i >= 2 && i % 3 == 2 && i < 62;
            t.push((target, i));
        }
        let nt = t.iter().filter(|x| x.0).count();
        assert_eq!(nt, 20);
        let (mut hit, mut fa) = (0, 0);
        let trials: Vec<NbackTrial> = t
            .iter()
            .map(|&(target, i)| {
                let tap = if target { hit += 1; hit <= 15 } else { fa += 1; fa <= 3 };
                NbackTrial { n: i + 1, letter: "B".into(), target, tap, rt_ms: tap.then_some(600.0 + i as f64), t_ms: 0.0 }
            })
            .collect();
        let s = nback_summary(&trials).unwrap();
        assert_eq!((s.n_targets, s.hits, s.false_alarms, s.hit_pct, s.fa_pct), (20, 15, 3, 75.0, 7.1));
        assert_eq!(s.dprime, 2.033);
        // Perfetto: con la correzione d' resta finito.
        let perfect: Vec<NbackTrial> = trials.iter().map(|t| NbackTrial { tap: t.target, rt_ms: t.target.then_some(500.0), ..t.clone() }).collect();
        let p = nback_summary(&perfect).unwrap();
        assert!(p.dprime.is_finite() && p.dprime > 3.5);
        assert_eq!(p.rt_hit_ms, Some(500.0));
    }

    fn sart_session(id: &str, start: i64, n: usize) -> SartSession {
        let trials = (0..n).map(|i| st(i as u32 + 1, (i % 9) as u8 + 1, if i % 9 == 2 { None } else { Some(350.0) })).collect();
        SartSession {
            format: 1, id: id.into(), battery: "b1".into(), start, utc_offset_min: 60, duration_s: 124.0, kss: 6, fog: 4,
            context: vec!["after_lunch".into()], summary: SartSummary::default(), trials,
            probes: [probe(20, "mind_wandering"), probe(60, "on_task")].into_iter().filter(|p| p.after as usize <= n).collect(),
        }
    }

    fn nback_session(id: &str, start: i64, letters: &str, taps: &[bool]) -> NbackSession {
        let b: Vec<char> = letters.chars().collect();
        let trials = b
            .iter()
            .enumerate()
            .map(|(i, c)| NbackTrial {
                n: i as u32 + 1, letter: c.to_string(), target: i >= 2 && b[i - 2] == *c, tap: taps[i], rt_ms: taps[i].then_some(700.0), t_ms: i as f64 * NBACK_SOA_MS,
            })
            .collect();
        NbackSession { format: 1, id: id.into(), battery: String::new(), start, utc_offset_min: 60, duration_s: 54.0, kss: 5, fog: 3, context: vec![], summary: NbackSummary::default(), trials }
    }

    #[test]
    fn salva_rileggi_metriche() {
        let (_d, v, pk, sk) = vault();
        // 2026-11-24 09:30 e 15:00 (UTC+1).
        let rel = save(&v, &pk, "tel-a", &sart_session("s1", 1_795_509_000, SART_TRIALS)).unwrap();
        assert_eq!(rel, "data/tel-a/sart/s1.glc");
        save(&v, &pk, "tel-a", &sart_session("s2", 1_795_528_800, SART_TRIALS)).unwrap();
        save(&v, &pk, "tel-a", &sart_session("s3", 1_795_528_900, 30)).unwrap();
        let raw = std::fs::read(v.root.join(&rel)).unwrap();
        assert!(raw.starts_with(b"GLC1") && !raw.windows(5).any(|w| w == b"digit"));
        let all = load::<SartSession>(&v, &sk).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].session.summary.commission_pct, 0.0, "i 3 non sono toccati");
        assert_eq!(all[0].session.summary.omission_pct, 0.0);
        let ms = sart_metrics(&all);
        let d: NaiveDate = "2026-11-24".parse().unwrap();
        let get = |id: &str| ms.iter().find(|m| m.id == id).unwrap().days[&d];
        assert_eq!(get("sart.commission"), 0.0);
        assert_eq!(get("sart.rt"), 350.0);
        assert_eq!(get("sart.wander"), 50.0, "s3 (30 prove) non conta");
        assert!(ms.iter().all(|m| m.group == "Attenzione"));

        // 2-back: ABAB → bersagli alle posizioni 3 e 4.
        let n = nback_session("n1", 1_795_509_000, "ABABCD", &[false, false, true, false, true, false]);
        save(&v, &pk, "tel-a", &n).unwrap();
        let mut long = "BCDFGHKLMNPRSTVZ".repeat(4);
        long.truncate(NBACK_TRIALS);
        let mut b: Vec<char> = long.chars().collect();
        b[10] = b[8];
        let s: String = b.iter().collect();
        save(&v, &pk, "tel-a", &nback_session("n2", 1_795_528_800, &s, &[false; NBACK_TRIALS])).unwrap();
        let all = load::<NbackSession>(&v, &sk).unwrap();
        assert_eq!((all[0].session.summary.hits, all[0].session.summary.n_targets), (1, 2));
        assert_eq!(all[1].session.summary.n_targets, 1);
        let ms = nback_metrics(&all);
        assert_eq!(ms.iter().find(|m| m.id == "nback.hits").unwrap().days[&d], 0.0, "solo n2 (30 stimoli) conta");

        // Sonno: 3 eventi il 24 (10:00, 16:30, 14:15), uno il 25 alle 9.
        for (id, t) in [("z1", 1_795_510_800), ("z2", 1_795_534_200), ("z3", 1_795_526_100), ("z4", 1_795_593_600)] {
            save(&v, &pk, "tel-a", &SonnoEvent { format: 1, id: id.into(), start: t, utc_offset_min: 60, kss: 7 }).unwrap();
        }
        let ev = load::<SonnoEvent>(&v, &sk).unwrap();
        let ms = sonno_metrics(&ev);
        let get = |id: &str, d: &str| ms.iter().find(|m| m.id == id).unwrap().days.get(&d.parse::<NaiveDate>().unwrap()).copied();
        assert_eq!(get("sonno.n", "2026-11-24"), Some(3.0));
        assert_eq!(get("sonno.first_pm", "2026-11-24"), Some(14.25));
        assert_eq!(get("sonno.n", "2026-11-25"), Some(1.0));
        assert_eq!(get("sonno.first_pm", "2026-11-25"), None);

        // Eliminazione: solo i percorsi dei test.
        assert!(delete(&v, "glance-vault.json").is_err());
        assert!(delete(&v, "data/tel-a/pvt/s1.glc").is_err());
        delete(&v, "data/tel-a/sonno/z1.glc").unwrap();
        assert_eq!(load::<SonnoEvent>(&v, &sk).unwrap().len(), 3);
    }

    #[test]
    fn validazione() {
        let (_d, v, pk, _sk) = vault();
        let ok = sart_session("s1", 1_795_509_000, 30);
        assert!(save(&v, &pk, "tel-a", &ok).is_ok());
        let bad = |f: &dyn Fn(&mut SartSession)| {
            let mut s = ok.clone();
            f(&mut s);
            save(&v, &pk, "tel-a", &s).is_err()
        };
        assert!(bad(&|s| s.kss = 0));
        assert!(bad(&|s| s.fog = 11));
        assert!(bad(&|s| s.battery = "../x".into()));
        assert!(bad(&|s| s.context = vec!["x".into()]));
        assert!(bad(&|s| s.trials[0].digit = 0));
        assert!(bad(&|s| s.trials[0].size = 5));
        assert!(bad(&|s| s.trials[0].rt_ms = None), "tocco senza TR");
        assert!(bad(&|s| s.trials[2].rt_ms = Some(100.0)), "TR senza tocco");
        assert!(bad(&|s| s.probes[0].answer = "boh".into()));
        assert!(bad(&|s| s.probes.push(probe(10, "blank"))), "domande non in ordine");
        assert!(bad(&|s| s.probes.push(probe(31, "blank"))), "dopo l'ultima prova");
        let n = nback_session("n1", 1_795_509_000, "ABABCD", &[false; 6]);
        assert!(save(&v, &pk, "tel-a", &n).is_ok());
        let mut wrong = n.clone();
        wrong.trials[2].target = false;
        assert!(save(&v, &pk, "tel-a", &wrong).is_err(), "bersaglio incoerente con la sequenza");
        let mut wrong = n.clone();
        wrong.trials[0].letter = "ab".into();
        assert!(save(&v, &pk, "tel-a", &wrong).is_err());
        assert!(save(&v, &pk, "tel-a", &SonnoEvent { format: 1, id: "z".into(), start: 1_795_509_000, utc_offset_min: 60, kss: 10 }).is_err());
    }
}
