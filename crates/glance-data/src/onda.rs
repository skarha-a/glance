//! L'onda del cuore: quanto il battito sale e scende con il respiro. La usano l'esercizio mentre va (`glance-att`) e le
//! metriche delle sessioni registrate (`calm.rs`).

use serde::Serialize;
use std::f64::consts::PI;

/// Un respiro: inizio, inspirazione, espirazione, in secondi.
pub type Breath = (f64, f64, f64);

/// Battiti al minuto fra il punto più basso e il più alto, e quanta parte dei cambi segue il respiro (0–1).
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub bpm: f64,
    pub sync: f64,
}

/// Falso se l'intervallo salta troppo rispetto ai cinque prima (battito perso o braccio mosso).
pub fn plausible(before: impl DoubleEndedIterator<Item = f64>, rr: f64) -> bool {
    let mut near: Vec<f64> = before.rev().take(5).collect();
    near.sort_by(f64::total_cmp);
    near.get(near.len() / 2).is_none_or(|m| (rr - m).abs() <= 0.25 * m)
}

/// Momento del ciclo in radianti: 0–π inspirando, π–2π espirando.
pub fn phase(breaths: &[Breath], t: f64) -> Option<f64> {
    let (at, inhale, exhale) = *breaths.get(breaths.partition_point(|b| b.0 + b.1 + b.2 <= t))?;
    let x = t - at;
    (x >= 0.0).then(|| if x < inhale { PI * x / inhale } else { PI + PI * (x - inhale) / exhale })
}

/// Dai battiti (secondo, ms dal precedente): onda alla frequenza del respiro fra due momenti (minimi quadrati, con la deriva lenta tolta); `None` con troppi buchi.
pub fn wave(beats: impl Iterator<Item = (f64, f64)>, breaths: &[Breath], from: f64, to: f64) -> Option<Wave> {
    let pts: Vec<(f64, f64, f64)> =
        beats.filter(|b| b.0 >= from && b.0 < to).filter_map(|(at, rr)| Some((at, phase(breaths, at)?, 60_000.0 / rr))).collect();
    let mut covered: Vec<i64> = pts.iter().map(|p| ((p.0 - from) / 2.0) as i64).collect();
    covered.dedup();
    if pts.len() < 12 || (covered.len() as f64) < 0.7 * (to - from) / 2.0 {
        return None;
    }
    let (n, mid) = (pts.len() as f64, (from + to) / 2.0);
    let mean = pts.iter().map(|p| p.2).sum::<f64>() / n;
    let row = |p: &(f64, f64, f64)| [1.0, (p.0 - mid) / (to - from), p.1.cos(), p.1.sin()];
    let mut m = [[0.0f64; 5]; 4];
    for p in &pts {
        let r = row(p);
        for i in 0..4 {
            for j in 0..4 {
                m[i][j] += r[i] * r[j];
            }
            m[i][4] += r[i] * (p.2 - mean);
        }
    }
    for i in 0..4 {
        let k = (i..4).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, k);
        if m[i][i].abs() < 1e-9 {
            return None;
        }
        let top = m[i];
        for (j, r) in m.iter_mut().enumerate() {
            if j != i {
                let f = r[i] / top[i];
                r.iter_mut().zip(top).for_each(|(a, b)| *a -= f * b);
            }
        }
    }
    let c: Vec<f64> = (0..4).map(|i| m[i][4] / m[i][i]).collect();
    let (mut all, mut rest) = (0.0, 0.0);
    for p in &pts {
        let r = row(p);
        let slow = p.2 - mean - c[0] - c[1] * r[1];
        all += slow * slow;
        rest += (slow - c[2] * r[2] - c[3] * r[3]).powi(2);
    }
    let sync = if all > 1e-9 { (1.0 - rest / all).clamp(0.0, 1.0) } else { 0.0 };
    Some(Wave { bpm: 2.0 * c[2].hypot(c[3]), sync })
}
