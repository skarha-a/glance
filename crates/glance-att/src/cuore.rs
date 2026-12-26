//! Il battito durante il respiro lento. Inspirando il cuore accelera, espirando rallenta: a un ritmo personale, fra 4,5 e
//! 7 respiri al minuto, quest'onda è più ampia. Qui si misura quanto è ampia (non quando arriva: il ritardo del Bluetooth
//! non conta) e si sceglie il ritmo, dal vivo ([`Heart::Follow`]) o provandone cinque ([`Heart::Search`]).
//! I battiti li porta chi suona, da qualunque sensore: sul telefono un bracciale Garmin, attraverso Gadgetbridge.

use crate::calma::Breath;
use glance_data::calm::HeartLog;
use glance_data::onda::{self, Wave};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::{Mutex, MutexGuard};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Heart {
    #[default]
    Off,
    /// Si vede e si registra, il ritmo resta quello scelto.
    Show,
    /// Il ritmo si sposta dove l'onda cresce.
    Follow,
    /// Due minuti per ognuno dei [`PACES`]: alla fine, il migliore.
    Search,
}

/// Decimi di respiri al minuto, nell'ordine in cui si provano.
pub const PACES: [u32; 5] = [65, 60, 55, 50, 45];
pub const BLOCK_S: f64 = 120.0;
/// Limiti del ritmo che si adatta.
const SLOWEST: f64 = 45.0;
const FASTEST: f64 = 70.0;
/// Respiri fra una decisione e l'altra; il primo, di passaggio, non si misura.
const STEP_BREATHS: usize = 5;
/// Passi in decimi: il primo, il più piccolo, e il ritmo verso cui si va finché l'onda è troppo debole per scegliere.
const STEP: f64 = 3.0;
const LEAST_STEP: f64 = 2.0;
const COMMON: f64 = 55.0;
/// Sotto questa parte spiegata dal respiro, l'onda non si distingue dal resto.
const LEAST_SYNC: f64 = 0.2;

#[derive(Clone, Copy, Debug)]
struct Beat {
    at: f64,
    rr: f64,
    /// Falso se salta troppo rispetto ai vicini (battito perso o mosso).
    ok: bool,
}

#[derive(Default)]
struct State {
    beats: Vec<Beat>,
    exact: bool,
    /// Adattamento: primo respiro al ritmo di adesso, onda di prima, passo (decimi, con il verso).
    from: usize,
    last: Option<f64>,
    step: f64,
    waves: Vec<(u32, f64)>,
}

/// I respiri della sessione, che possono cambiare mentre va, e i battiti arrivati.
pub struct Guide {
    pub mode: Heart,
    breaths: Mutex<Vec<Breath>>,
    version: AtomicU32,
    state: Mutex<State>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Come in [`onda::wave`], con i battiti e i respiri di qui.
fn wave(beats: &[Beat], breaths: &[Breath], from: f64, to: f64) -> Option<Wave> {
    onda::wave(beats.iter().filter(|b| b.ok).map(|b| (b.at, b.rr)), &triples(breaths), from, to)
}

fn triples(breaths: &[Breath]) -> Vec<onda::Breath> {
    breaths.iter().map(|b| (b.at, b.inhale, b.exhale)).collect()
}

/// Da `at` a `end` senza avanzi: respiri tutti uguali, il più vicino possibile al ritmo (decimi al minuto).
fn fill(out: &mut Vec<Breath>, mut at: f64, end: f64, rate: f64, inhale: f64) {
    let n = ((end - at) / (600.0 / rate)).round().max(1.0);
    let cycle = (end - at) / n;
    for _ in 0..n as usize {
        out.push(Breath { at, inhale: cycle * inhale, exhale: cycle * (1.0 - inhale) });
        at += cycle;
    }
}

/// I respiri della ricerca: la discesa da 10 al minuto al primo ritmo (`ramp`), poi un blocco per ritmo.
pub fn search(mut ramp: Vec<Breath>, inhale: f64) -> Vec<Breath> {
    for rate in PACES {
        let at = ramp.last().map_or(0.0, Breath::end);
        let cycle = 600.0 / f64::from(rate);
        fill(&mut ramp, at, at + (BLOCK_S / cycle).round() * cycle, f64::from(rate), inhale);
    }
    ramp
}

impl Guide {
    /// `settled`: quanti respiri servono per arrivare al ritmo scelto.
    pub fn new(mode: Heart, breaths: Vec<Breath>, settled: usize) -> Self {
        Self { mode, breaths: Mutex::new(breaths), version: AtomicU32::new(0), state: Mutex::new(State { from: settled, step: -STEP, ..Default::default() }) }
    }

    pub fn breaths(&self) -> Vec<Breath> {
        lock(&self.breaths).clone()
    }

    /// Cambia quando cambiano i respiri.
    pub fn version(&self) -> u32 {
        self.version.load(Acquire)
    }

    /// Un battito: secondo della sessione in cui è arrivato e intervallo dal precedente, in ms. `exact` = intervallo
    /// misurato; se no viene dai battiti al minuto, uno al secondo circa.
    pub fn beat(&self, at: f64, rr: f64, exact: bool) {
        if !at.is_finite() || !(300.0..=2000.0).contains(&rr) {
            return;
        }
        let mut s = lock(&self.state);
        // Un sensore solo: gli intervalli, se arrivano, valgono più dei battiti al minuto.
        if s.exact != exact {
            if !exact {
                return;
            }
            s.beats.clear();
            s.exact = true;
        }
        // Il Bluetooth li consegna a gruppi: finché torna, l'ora del battito è quella di prima più l'intervallo.
        let time = match s.beats.last() {
            Some(p) if exact && (-0.5..3.0).contains(&(at - p.at - rr / 1000.0)) => p.at + rr / 1000.0,
            _ => at,
        };
        if s.beats.last().is_some_and(|p| time <= p.at) {
            return;
        }
        let ok = onda::plausible(s.beats.iter().map(|b| b.rr), rr);
        s.beats.push(Beat { at: time, rr, ok });
        if self.mode == Heart::Follow {
            self.adapt(&mut s, at);
        }
    }

    /// Ogni pochi respiri: se l'onda è cresciuta si continua nello stesso verso, se no si torna indietro.
    fn adapt(&self, s: &mut State, now: f64) {
        let mut list = lock(&self.breaths);
        let Some(last) = list.get(s.from + STEP_BREATHS - 1) else { return };
        if now < last.end() {
            return;
        }
        let here = list.partition_point(|b| b.end() <= now);
        let w = wave(&s.beats, &list, list[s.from + 1].at, last.end());
        // Senza battiti non si decide niente: il ritmo resta.
        let Some(w) = w else {
            s.from = here;
            return;
        };
        let rate = 600.0 / (last.inhale + last.exhale);
        if w.sync < LEAST_SYNC {
            // Onda che non si distingue: verso il ritmo che va bene ai più, e lì si aspetta.
            if (rate - COMMON).abs() < STEP {
                s.from = here;
                return;
            }
            s.step = STEP * (COMMON - rate).signum();
            s.last = None;
        } else {
            s.waves.push((rate.round() as u32, (w.bpm * 10.0).round() / 10.0));
            if s.last.is_some_and(|l| w.bpm < l) {
                s.step = -s.step.signum() * LEAST_STEP;
            }
            s.last = Some(w.bpm);
        }
        if !(SLOWEST..=FASTEST).contains(&(rate + s.step)) {
            s.step = -s.step;
        }
        // Quelli già sentiti o in arrivo non si toccano: il suono è avanti rispetto alle cuffie.
        let keep = list.partition_point(|b| b.at < now + 1.5);
        let end = list.last().map_or(0.0, Breath::end);
        let at = list[keep - 1].end();
        s.from = keep;
        if end - at < 2.0 * 600.0 / rate {
            return;
        }
        let share = last.inhale / (last.inhale + last.exhale);
        list.truncate(keep);
        fill(&mut list, at, end, (rate + s.step).clamp(SLOWEST, FASTEST), share);
        self.version.fetch_add(1, Release);
    }

    /// Battiti al minuto di adesso (`None` se non ne arrivano) e l'onda degli ultimi respiri.
    pub fn now(&self, t: f64) -> (Option<f64>, Option<Wave>) {
        let s = lock(&self.state);
        let recent: Vec<f64> = s.beats.iter().rev().take_while(|b| b.at > t - 8.0).filter(|b| b.ok).map(|b| b.rr).collect();
        let bpm = (!recent.is_empty()).then(|| 60_000.0 * recent.len() as f64 / recent.iter().sum::<f64>());
        (bpm, bpm.and_then(|_| wave(&s.beats, &lock(&self.breaths), t - 40.0, t)))
    }

    /// Ultimi battiti buoni, `(secondo, battiti al minuto)`, per disegnare l'onda.
    pub fn recent(&self, t: f64, seconds: f64) -> Vec<(f64, f64)> {
        let s = lock(&self.state);
        let i = s.beats.partition_point(|b| b.at < t - seconds);
        s.beats[i..].iter().filter(|b| b.ok).map(|b| (b.at, 60_000.0 / b.rr)).collect()
    }

    /// Onda a ogni ritmo provato, `(decimi al minuto, battiti)`.
    fn waves(&self, s: &State) -> Vec<(u32, f64)> {
        if self.mode != Heart::Search {
            return s.waves.clone();
        }
        let list = lock(&self.breaths);
        let heard = s.beats.last().map_or(0.0, |b| b.at);
        PACES
            .iter()
            .filter_map(|p| {
                let cycle = 600.0 / f64::from(*p);
                let mut same = list.iter().skip(s.from).filter(|b| (b.inhale + b.exhale - cycle).abs() < 0.01);
                // I primi tre respiri servono al cuore per abituarsi.
                let from = same.nth(3)?.at;
                let to = same.next_back()?.end();
                let w = wave(&s.beats, &list, from, to).filter(|_| heard > to - 5.0)?;
                Some((*p, if w.sync >= LEAST_SYNC { (w.bpm * 10.0).round() / 10.0 } else { 0.0 }))
            })
            .collect()
    }

    /// Per il diario; `None` se non è arrivato nessun battito.
    pub fn log(&self, t: f64) -> Option<HeartLog> {
        let s = lock(&self.state);
        if s.beats.is_empty() {
            return None;
        }
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let waves = self.waves(&s);
        // Il ritmo migliore si dice solo se la ricerca è arrivata in fondo, con almeno quattro ritmi misurati.
        let best = (self.mode == Heart::Search && waves.len() >= 4 && waves.iter().any(|w| w.0 == PACES[4]))
            .then(|| waves.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)))
            .flatten()
            .filter(|w| w.1 > 0.0)
            .map(|w| w.0);
        Some(HeartLog {
            source: if s.exact { "rr" } else { "bpm" }.into(),
            beats: s.beats.iter().map(|b| (round(b.at), b.rr.round() as u32)).collect(),
            breaths: lock(&self.breaths).iter().filter(|b| b.at <= t).map(|b| (round(b.at), round(b.inhale), round(b.exhale))).collect(),
            waves,
            best,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::att::Rng;
    use crate::calma::{Exercise, Settings, schedule};

    /// Un cuore finto: 65 battiti al minuto, onda più ampia al ritmo `best`, rumore, consegna in ritardo e a gruppi.
    fn play(mode: Heart, best: f64, minutes: u32, exact: bool, noise: f64) -> Guide {
        let s = Settings { heart: mode, minutes, rate: 65, ..Settings::new(Exercise::Breath) };
        let g = Guide::new(mode, schedule(&s, 5.0), crate::calma::RAMP);
        let end = g.breaths().last().unwrap().end();
        let mut rng = Rng::new(11);
        let (mut t, mut held) = (1.0, vec![]);
        while t < end {
            let list = g.breaths();
            let i = list.partition_point(|b| b.end() <= t).min(list.len() - 1);
            let rate = 600.0 / (list[i].inhale + list[i].exhale);
            let size = 7.0 * (-((rate - best) / 9.0).powi(2)).exp();
            let hr = 65.0 + 0.01 * t + size * onda::phase(&triples(&list), t - 1.2).map_or(0.0, f64::sin) + noise * (rng.below(2001) as f64 / 1000.0 - 1.0);
            let rr = 60_000.0 / hr;
            t += rr / 1000.0;
            if exact {
                // Un battito perso ogni tanto: un intervallo doppio.
                held.push(if rng.below(60) == 0 { rr * 2.0 } else { rr });
                if held.len() == 3 {
                    held.drain(..).for_each(|rr| g.beat(t + 0.4, rr, true));
                }
            } else {
                g.beat(t, 60_000.0 / hr.round(), false);
            }
        }
        g
    }

    #[test]
    fn cerca_il_ritmo_con_l_onda_piu_ampia() {
        for best in PACES {
            for exact in [true, false] {
                let g = play(Heart::Search, f64::from(best), 10, exact, 2.0);
                let l = g.log(1e9).unwrap();
                assert_eq!(l.waves.iter().map(|w| w.0).collect::<Vec<_>>(), PACES, "{best} {exact}");
                assert_eq!(l.best, Some(best), "{exact} {:?}", l.waves);
            }
        }
    }

    #[test]
    fn segue_il_cuore_e_finisce_in_orario() {
        for best in [50.0, 55.0, 60.0] {
            let g = play(Heart::Follow, best, 15, true, 1.5);
            let b = g.breaths();
            assert!(g.version() > 5);
            assert!(b.windows(2).all(|w| (w[0].end() - w[1].at).abs() < 1e-6));
            let s = Settings { minutes: 15, rate: 65, ..Settings::new(Exercise::Breath) };
            assert!((b.last().unwrap().end() - schedule(&s, 5.0).last().unwrap().end()).abs() < 1e-6);
            let rates: Vec<f64> = b.iter().skip(8).map(|b| 600.0 / (b.inhale + b.exhale)).collect();
            assert!(rates.iter().all(|r| (43.0..=72.0).contains(r)), "{rates:?}");
            // Nell'ultimo terzo si sta vicino al ritmo giusto.
            let late = &rates[rates.len() * 2 / 3..];
            let mean = late.iter().sum::<f64>() / late.len() as f64;
            assert!((mean - best).abs() < 5.0, "{best}: {mean}");
        }
    }

    #[test]
    fn senza_battiti_il_ritmo_resta_quello() {
        let s = Settings { heart: Heart::Follow, ..Settings::new(Exercise::Breath) };
        let list = schedule(&s, 5.0);
        let g = Guide::new(Heart::Follow, list.clone(), 8);
        assert!(g.log(100.0).is_none() && g.now(100.0) == (None, None));
        // Battiti a caso: al più si va al ritmo comune e ci si ferma.
        let mut rng = Rng::new(3);
        let mut t = 0.0;
        while t < 300.0 {
            let rr = 850.0 + rng.below(100) as f64;
            t += rr / 1000.0;
            g.beat(t, rr, true);
        }
        let rates: Vec<f64> = g.breaths().iter().skip(8).map(|b| 600.0 / (b.inhale + b.exhale)).collect();
        assert!(rates.iter().all(|r| (50.0..=63.0).contains(r)), "{rates:?}");
        // Fuori scala o indietro nel tempo: scartati.
        let n = g.log(1e9).unwrap().beats.len();
        g.beat(t + 1.0, 100.0, true);
        g.beat(1.0, 900.0, true);
        g.beat(f64::NAN, 900.0, true);
        g.beat(t + 1.0, 900.0, false);
        assert_eq!(g.log(1e9).unwrap().beats.len(), n);
    }

    #[test]
    fn misura_l_onda_giusta() {
        let g = play(Heart::Show, 65.0, 10, true, 0.0);
        let (bpm, w) = g.now(300.0);
        assert!((bpm.unwrap() - 68.0).abs() < 8.0);
        let w = w.unwrap();
        assert!((w.bpm - 14.0).abs() < 2.0 && w.sync > 0.8, "{w:?}");
        assert_eq!(g.version(), 0);
        assert!(g.log(1e9).unwrap().best.is_none());
    }
}
