//! Bilancia i suoni di una sessione fra loro, come farebbe un fonico: ognuno deve potersi riconoscere anche
//! quando la voce non l'ha nominato. I continui (pioggia, treni) scendono sotto i colpi brevi (orologi, passi),
//! e ognuno lascia un po' di spazio nelle frequenze dove un altro è più riconoscibile.
//!
//! Per ogni suono e banda (circa un terzo d'ottava): `peak`, i suoi momenti forti, e `floor`, quello che c'è quasi
//! sempre e quindi copre gli altri. Si cercano i guadagni che rendono uguale per tutti il rapporto fra i propri
//! momenti forti e il fondo degli altri, nella quarta banda migliore (per riconoscere un suono una non basta).

use std::f32::consts::PI;

const RATE: f32 = crate::audio::RATE as f32;
pub const BANDS: usize = 22;
const LOW: f32 = 100.0;
const HIGH: f32 = 14_000.0;
/// Finestra (43 ms) e passo (20 ms) dell'analisi.
const N: usize = 2048;
const HOP: usize = 960;
/// Bande che servono a riconoscere un suono.
const NEED: usize = 4;
/// Quanto può salire (12 dB) e scendere (3 dB) un suono, e quanto può cambiare fra una sua banda e l'altra (12 dB),
/// in potenza. Scendendo di più, voci e podcast finirebbero sotto gli altri.
const UP: f32 = 15.85;
const DOWN: f32 = 2.0;
const SHAPE: f32 = 15.85;
/// Campioni del filtro di ogni suono.
pub const TAPS: usize = 256;

type Bands = [f32; BANDS];

/// Che cosa si deve poter fare con un suono.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// Riconoscerlo.
    Sound,
    /// Capire le parole.
    Voice,
    /// Seguire la melodia.
    Music,
}

/// Quanto la musica sta sopra il livello che basterebbe a riconoscerla (4 dB, in potenza).
const MUSIC: f32 = 2.5;
/// Rapporto fra una voce e tutto il resto, in dB, pesato sulle frequenze che servono a capire le parole. Così l'indice
/// d'intelligibilità (ANSI S3.5), contando l'orecchio migliore, è circa 0,5 con 7 suoni; a −7,5
/// (0,38) la voce si riconosceva ma le parole no. Più in alto coprirebbe gli altri suoni; con tre voci o più ognuna si accontenta di meno.
const SPEECH: f32 = -3.5;
const CROWD: f32 = -11.0;

/// Di quanti dB il volume sentito può stare sopra e sotto quello di mezzo; i continui (presenti oltre l'80% del tempo) di più.
const ABOVE: f32 = 2.0;
/// In più, per i colpi brevissimi (orologi): l'orecchio li sente più piano di quanto si misura.
const BRIEF: f32 = 4.0;
const BELOW: f32 = 1.0;
const BELOW_STEADY: f32 = 5.0;
const STEADY: f32 = 0.8;
/// Con una voce, che copre proprio le loro frequenze, i suoni a intermittenza (abbai, versi, colpi) salgono di tanti dB:
/// per intero se ci sono meno del 40% del tempo, per niente oltre il 60%.
const OVER_VOICE: f32 = 5.0;

/// Peso di ogni banda per capire le parole (somma 1).
fn words() -> Bands {
    let w: Bands = std::array::from_fn(|b| match (edge(b) * edge(b + 1)).sqrt() {
        ..250.0 => 0.0,
        ..700.0 => 0.6,
        ..1500.0 => 0.9,
        ..4500.0 => 1.1,
        ..6500.0 => 0.6,
        _ => 0.0,
    });
    let sum: f32 = w.iter().sum();
    w.map(|v| v / sum)
}

/// Rapporto fra il suono `i` e tutti gli altri, in dB, sulle frequenze delle parole.
fn clarity(p: &[Profile], g: &[Bands], i: usize) -> f32 {
    let noise = spread(&std::array::from_fn(|b| p.iter().zip(g).enumerate().filter(|(j, _)| *j != i).map(|(_, (p, g))| p.mean[b] * g[b]).sum()));
    words().iter().enumerate().map(|(b, w)| w * 10.0 * ((p[i].mean[b] * g[i][b] + 1e-12) / (noise[b] + 1e-12)).log10()).sum()
}

fn edge(b: usize) -> f32 {
    LOW * (HIGH / LOW).powf(b as f32 / BANDS as f32)
}

/// Potenze per banda di un suono.
#[derive(Clone, Copy)]
pub struct Profile {
    peak: Bands,
    floor: Bands,
    mean: Bands,
    /// Media dei soli momenti in cui il suono c'è, e quanta parte del tempo sono.
    loud: Bands,
    active: f32,
}

/// Quanto l'orecchio sente ogni banda (curva A), in potenza.
fn ear() -> Bands {
    std::array::from_fn(|b| {
        let f = edge(b) * edge(b + 1);
        let (a, c, d, e) = (20.6f32.powi(2), 107.7f32.powi(2), 737.9f32.powi(2), 12_194f32.powi(2));
        (1.2589 * e * f * f / ((f + a) * ((f + c) * (f + d)).sqrt() * (f + e))).powi(2)
    })
}

/// Volume sentito quando il suono c'è, in dB.
fn loudness(p: &Profile, g: &Bands) -> f32 {
    10.0 * ear().iter().enumerate().map(|(b, w)| w * p.loud[b] * g[b]).sum::<f32>().max(1e-14).log10()
}

impl Profile {
    pub fn new(s: &[f32]) -> Self {
        let bins: [_; BANDS] = std::array::from_fn(|b| {
            let bin = |hz: f32| (hz / RATE * N as f32).ceil() as usize;
            let from = bin(edge(b));
            from..bin(edge(b + 1)).max(from + 1)
        });
        let window: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos()).collect();
        let mut rows: Vec<Vec<f32>> = vec![vec![]; BANDS];
        let mut at = 0;
        while at == 0 || at + N <= s.len() {
            let mut re: Vec<f32> = window.iter().enumerate().map(|(i, w)| s.get(at + i).unwrap_or(&0.0) * w).collect();
            let mut im = vec![0.0; N];
            fft(&mut re, &mut im);
            for (row, r) in rows.iter_mut().zip(&bins) {
                row.push(r.clone().map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>() / (N * N) as f32);
            }
            at += HOP;
        }
        let mean = std::array::from_fn(|b| rows[b].iter().sum::<f32>() / rows[b].len() as f32);
        let ear = ear();
        let sum: Vec<f32> = (0..rows[0].len()).map(|t| (0..BANDS).map(|b| ear[b] * rows[b][t]).sum()).collect();
        let mut order = sum.clone();
        order.sort_by(f32::total_cmp);
        let least = order[((order.len() - 1) as f32 * 0.98) as usize] * 0.03;
        let on: Vec<usize> = (0..sum.len()).filter(|t| sum[*t] >= least).collect();
        let loud = std::array::from_fn(|b| on.iter().map(|t| rows[b][*t]).sum::<f32>() / on.len() as f32);
        let active = on.len() as f32 / sum.len() as f32;
        for r in &mut rows {
            r.sort_by(f32::total_cmp);
        }
        let part = |p: f32| std::array::from_fn(|b| rows[b][((rows[b].len() - 1) as f32 * p) as usize]);
        Self { peak: part(0.95), floor: part(0.4), mean, loud, active }
    }
}

/// Trasformata di Fourier sul posto (lunghezza potenza di due).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let turns: Vec<(f32, f32)> = (0..len / 2).map(|k| (-2.0 * PI * k as f32 / len as f32).sin_cos()).collect();
        for from in (0..n).step_by(len) {
            for (k, (s, c)) in turns.iter().enumerate() {
                let (a, b) = (from + k, from + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
}

/// Una banda copre anche le vicine: molto quelle sopra, poco quelle sotto.
fn spread(x: &Bands) -> Bands {
    std::array::from_fn(|b| {
        (0..BANDS)
            .map(|a| match b as i32 - a as i32 {
                d @ 0..=3 => x[a] * 10f32.powf(-0.8 * d as f32),
                d @ -3..=-1 => x[a] * 10f32.powf(2.0 * d as f32),
                _ => 0.0,
            })
            .sum()
    })
}

/// Rapporto fra i momenti forti di ogni suono e il fondo degli altri, per banda.
fn ratios(p: &[Profile], g: &[Bands]) -> Vec<Bands> {
    let total: Bands = std::array::from_fn(|b| p.iter().zip(g).map(|(p, g)| p.floor[b] * g[b]).sum());
    p.iter()
        .zip(g)
        .map(|(p, g)| {
            let others = spread(&std::array::from_fn(|b| (total[b] - p.floor[b] * g[b]).max(0.0)));
            std::array::from_fn(|b| p.peak[b] * g[b] / (others[b] + 1e-9))
        })
        .collect()
}

pub fn geometric(g: &[f32]) -> f32 {
    (g.iter().map(|v| v.ln()).sum::<f32>() / g.len() as f32).exp()
}

/// Guadagni (in potenza) per suono e banda; il volume d'insieme resta quello di prima.
pub fn balance(p: &[Profile], roles: &[Role]) -> Vec<Bands> {
    let mut g = vec![[1.0f32; BANDS]; p.len()];
    if p.len() < 2 {
        return g;
    }
    for _ in 0..80 {
        let now = ratios(p, &g);
        for (g, r) in g.iter_mut().zip(now) {
            let mut order: [usize; BANDS] = std::array::from_fn(|b| b);
            order.sort_by(|a, b| r[*b].total_cmp(&r[*a]));
            let level = (1.0 / (r[order[NEED - 1]] + 1e-6)).powf(0.3);
            // Nelle bande dove non emerge lascia il posto a chi emerge.
            for (rank, b) in order.into_iter().enumerate() {
                g[b] *= level * if rank < NEED + 2 { 1.03 } else { 0.93 };
            }
        }
        let all = geometric(g.as_flattened());
        for g in &mut g {
            let top = g.iter().fold(0.0f32, |m, v| m.max(*v));
            let low = g.map(|v| (v.max(top / SHAPE) / all).ln());
            // Curva morbida, senza salti fra una banda e l'altra.
            *g = std::array::from_fn(|b| {
                let (mut s, mut n) = (0.0, 0.0);
                for (a, v) in low.iter().enumerate() {
                    let w = (-0.5 * ((a as f32 - b as f32) / 1.5).powi(2)).exp();
                    s += v * w;
                    n += w;
                }
                (s / n).exp()
            });
            let level = geometric(g);
            let k = level.clamp(1.0 / DOWN, UP) / level;
            *g = g.map(|v| v * k);
        }
    }
    // Nessuno si stacca troppo dagli altri: né assordante né inudibile. I continui possono stare più sotto, perché coprono.
    let mut all: Vec<f32> = (0..p.len()).filter(|i| roles[*i] != Role::Voice).map(|i| loudness(&p[i], &g[i])).collect();
    all.sort_by(f32::total_cmp);
    if let Some(mid) = all.get(all.len() / 2) {
        for (i, g) in g.iter_mut().enumerate() {
            let now = loudness(&p[i], g);
            let low = if p[i].active > STEADY { BELOW_STEADY } else { BELOW };
            let high = ABOVE + BRIEF * ((0.15 - p[i].active) / 0.1).clamp(0.0, 1.0);
            let up = if roles.contains(&Role::Voice) && roles[i] == Role::Sound { OVER_VOICE * ((0.6 - p[i].active) / 0.2).clamp(0.0, 1.0) } else { 0.0 };
            let k = 10f32.powf((now.clamp(mid - low, mid + high) + up - now) / 10.0);
            *g = g.map(|v| v * k);
        }
    }
    for (g, _) in g.iter_mut().zip(roles).filter(|(_, r)| **r == Role::Music) {
        *g = g.map(|v| v * MUSIC);
    }
    // Le voci: niente filtro, tranne i gravi un po' più bassi (non servono a capire e coprono gli altri).
    let voices: Vec<usize> = (0..p.len()).filter(|i| roles[*i] == Role::Voice).collect();
    let want = if voices.len() > 2 { CROWD } else { SPEECH };
    for i in &voices {
        let level = geometric(&g[*i]);
        g[*i] = std::array::from_fn(|b| if edge(b) < 250.0 { level * 0.4 } else { level });
    }
    for _ in 0..40 {
        for i in &voices {
            let k = 10f32.powf((want - clarity(p, &g, *i)) * 0.05);
            g[*i] = g[*i].map(|v| v * k);
        }
    }
    let sum = |g: &[Bands]| p.iter().zip(g).flat_map(|(p, g)| (0..BANDS).map(|b| p.mean[b] * g[b])).sum::<f32>();
    let k = sum(&vec![[1.0; BANDS]; p.len()]) / sum(&g).max(1e-12);
    g.iter().map(|g| g.map(|v| v * k)).collect()
}

/// Filtro (simmetrico: ritarda tutti i suoni allo stesso modo, 2,7 ms) con quei guadagni.
pub fn filter(g: &Bands) -> [f32; TAPS] {
    let db = |hz: f32| {
        let x = ((hz.max(LOW) / LOW).ln() / (HIGH / LOW).ln() * BANDS as f32 - 0.5).clamp(0.0, (BANDS - 1) as f32);
        let (i, f) = (x as usize, x.fract());
        g[i].ln() * (1.0 - f) + g[(i + 1).min(BANDS - 1)].ln() * f
    };
    let half = TAPS / 2;
    let want: Vec<f32> = (0..=half).map(|k| (0.5 * db(k as f32 * RATE / TAPS as f32)).exp()).collect();
    std::array::from_fn(|n| {
        let t = n as f32 - (TAPS as f32 - 1.0) / 2.0;
        let s: f32 = (1..half).map(|k| 2.0 * want[k] * (2.0 * PI * k as f32 * t / TAPS as f32).cos()).sum::<f32>() + want[0];
        s / TAPS as f32 * (0.5 + 0.5 * (2.0 * PI * t / TAPS as f32).cos())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::att::Rng;

    fn noise(seed: u64, n: usize, level: f32) -> Vec<f32> {
        let mut r = Rng::new(seed);
        (0..n).map(|_| (r.unit() as f32 - 0.5) * level).collect()
    }

    #[test]
    fn orologio_fra_i_rumori() {
        let n = RATE as usize * 6;
        // Ticchettio: 30 ms ogni secondo; attorno, sei fruscii continui.
        let mut tick = noise(9, n, 0.2);
        tick.iter_mut().enumerate().for_each(|(i, v)| if i % RATE as usize > 1440 { *v = 0.0 });
        let mut all = vec![Profile::new(&tick)];
        all.extend((1..7).map(|k| Profile::new(&noise(k * 77, n, 0.2))));
        // I colpi durano 1/33 del tempo: il 95° percentile li vede solo per la finestra, più lunga del colpo.
        let best = |g: &[Bands], i: usize| { let mut r = ratios(&all, g)[i]; r.sort_by(|a, b| b.total_cmp(a)); 10.0 * r[NEED - 1].log10() };
        let flat = vec![[1.0; BANDS]; 7];
        let roles = [Role::Sound; 7];
        let g = balance(&all, &roles);
        let worst = |g: &[Bands]| (0..7).map(|i| best(g, i)).fold(f32::MAX, f32::min);
        assert!(worst(&g) > worst(&flat) + 2.0, "il più coperto emerge di più: {} → {}", worst(&flat), worst(&g));
        assert!(loudness(&all[0], &g[0]) > loudness(&all[1], &g[1]) + 3.0, "il ticchettio si sente più dei rumori continui");
        let sum = |g: &[Bands]| all.iter().zip(g).flat_map(|(p, g)| (0..BANDS).map(|b| p.mean[b] * g[b])).sum::<f32>();
        assert!((sum(&g) / sum(&flat) - 1.0).abs() < 0.01, "stesso volume d'insieme");
        assert_eq!(balance(&all[..1], &roles), vec![[1.0; BANDS]], "da solo non cambia");
    }

    /// Una matita a tratti brevi non diventa assordante, un verso a metà del tempo non sparisce.
    #[test]
    fn nessuno_si_stacca() {
        let n = RATE as usize * 6;
        let gate = |seed, level, on: f32| {
            let mut s = noise(seed, n, level);
            s.iter_mut().enumerate().for_each(|(i, v)| if (i as f32 / RATE).fract() > on { *v = 0.0 });
            s
        };
        let all: Vec<Profile> = [gate(1, 0.2, 0.2), gate(2, 0.05, 0.5), gate(3, 0.3, 0.5), gate(4, 0.2, 0.6), gate(5, 0.2, 1.0), gate(6, 0.2, 1.0)].iter().map(|s| Profile::new(s)).collect();
        let g = balance(&all, &[Role::Sound; 6]);
        let l: Vec<f32> = all.iter().zip(&g).map(|(p, g)| loudness(p, g)).collect();
        let short = &l[..4];
        let gap = short.iter().copied().fold(f32::MIN, f32::max) - short.iter().copied().fold(f32::MAX, f32::min);
        assert!(gap <= ABOVE + BELOW + 0.1, "{l:?}");
    }

    /// Un cane che abbaia ogni tanto non si perde sotto un podcast.
    #[test]
    fn con_una_voce_i_versi_brevi_salgono() {
        let n = RATE as usize * 6;
        let mut bark = noise(1, n, 0.2);
        bark.iter_mut().enumerate().for_each(|(i, v)| if (i as f32 / RATE).fract() > 0.3 { *v = 0.0 });
        let mut all = vec![Profile::new(&bark)];
        all.extend((2..7).map(|k| Profile::new(&noise(k * 77, n, 0.2))));
        let gap = |last: Role| {
            let mut roles = [Role::Sound; 6];
            roles[5] = last;
            let g = balance(&all, &roles);
            loudness(&all[0], &g[0]) - loudness(&all[1], &g[1])
        };
        let up = gap(Role::Voice) - gap(Role::Sound);
        assert!((up - OVER_VOICE).abs() < 1.5, "{up} dB");
    }

    #[test]
    fn parole_e_musica() {
        let n = RATE as usize * 4;
        let all: Vec<Profile> = (1..15).map(|k| Profile::new(&noise(k * 77, n, 0.2))).collect();
        let mut roles = [Role::Sound; 14];
        for voices in [1, 2, 4] {
            roles[..voices].fill(Role::Voice);
            let g = balance(&all, &roles);
            for i in 0..voices {
                let want = if voices > 2 { CROWD } else { SPEECH };
                assert!((clarity(&all, &g, i) - want).abs() < 0.3, "{voices} voci: {} dB", clarity(&all, &g, i));
            }
        }
        roles = [Role::Sound; 14];
        roles[3] = Role::Music;
        let g = balance(&all, &roles);
        assert!(geometric(&g[3]) > geometric(&g[4]) * 2.5);
    }

    #[test]
    fn filtro_come_richiesto() {
        let g: Bands = std::array::from_fn(|b| if b < 11 { 4.0 } else { 0.25 });
        let h = filter(&g);
        let at = |hz: f32| {
            let (a, b) = h.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let p = 2.0 * PI * hz * i as f32 / RATE; (a + v * p.cos(), b + v * p.sin()) });
            20.0 * f32::hypot(a, b).log10()
        };
        for (hz, want) in [(300.0, 6.0), (600.0, 6.0), (3000.0, -6.0), (9000.0, -6.0)] {
            assert!((at(hz) - want).abs() < 0.7, "{hz} Hz: {} dB invece di {want}", at(hz));
        }
    }
}
