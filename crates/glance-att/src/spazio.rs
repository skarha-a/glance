//! Suoni in un punto dello spazio, tutti alla stessa distanza da chi ascolta: cambiano direzione e altezza.
//!
//! - Direzione: filtri HRTF di una testa vera (manichino KEMAR, Gardner e Martin, MIT Media Lab 1994, liberi con
//!   citazione; `kemar.bin`: da −40° a 90° d'altezza ogni 10°, vedi [`RINGS`], 144 campioni a 48 kHz, i16/8192,
//!   sinistro e destro). L'altezza cambia soprattutto il timbro sopra i 4 kHz.
//! - Stanza: riflessioni di pareti, pavimento e soffitto, più un'eco uguale per tutti.
//! - Casse: ogni orecchio sente anche la cassa opposta; [`Crosstalk`] lo compensa, dato l'angolo delle casse.

use crate::att::Rng;
use serde::{Deserialize, Serialize};

const RATE: f32 = crate::audio::RATE as f32;
const TAPS: usize = 144;
/// Campioni passati che servono: la riflessione più lunga più il ritardo fra le orecchie.
pub const PAST: usize = 2400;
/// Metri da chi ascolta, uguali per tutti.
const DIST: f32 = 2.0;
/// Distanza da chi ascolta delle pareti, e di pavimento e soffitto.
const WALL: f32 = 5.0;
const FLOOR: f32 = 2.2;
/// Altezze possibili, in gradi (0 = all'altezza delle orecchie).
pub const LOW: f32 = -40.0;
pub const HIGH: f32 = 80.0;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Listen {
    /// Solo davanti: con due casse dietro non si distingue.
    Casse,
    Cuffie,
}

impl Listen {
    /// Fin dove si va di lato, in gradi.
    pub fn side(self) -> f32 {
        if self == Listen::Casse { 90.0 } else { 180.0 }
    }
}

/// Direzione in gradi. `az`: 0 davanti, 90 a destra, −90 a sinistra, 180 dietro; `el`: 0 alle orecchie, 90 sopra la testa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub az: f32,
    pub el: f32,
}

impl Place {
    /// Metri a destra, davanti e in alto.
    fn metres(self) -> [f32; 3] {
        let (a, e) = (self.az.to_radians(), self.el.to_radians());
        [a.sin() * e.cos() * DIST, a.cos() * e.cos() * DIST, e.sin() * DIST]
    }

    /// Dentro le altezze possibili e, con le casse, davanti.
    pub fn fit(self, l: Listen) -> Self {
        let az = (self.az + 180.0).rem_euclid(360.0) - 180.0;
        let az = if l == Listen::Casse && az.abs() > 90.0 { (180.0 - az.abs()) * az.signum() } else { az };
        Self { az, el: self.el.clamp(LOW, HIGH) }
    }

    /// Quanto due posti si distinguono: destra e sinistra bene, alto e basso meno, davanti e dietro ancora meno.
    #[cfg(test)]
    fn apart(self, o: Self) -> f32 {
        let (a, b) = (self.metres(), o.metres());
        [1.0, 0.6, 0.8].iter().enumerate().map(|(i, w)| ((a[i] - b[i]) * w / DIST).powi(2)).sum::<f32>().sqrt()
    }
}

/// Quanto due posti si distinguono, in gradi: sono le orecchie, di lato, a separare due suoni; l'altezza aiuta poco.
fn split(a: Place, b: Place) -> f32 {
    let d = (a.az - b.az).abs() % 360.0;
    // In alto le direzioni si avvicinano, come i meridiani al polo.
    let near = a.el.abs().max(b.el.abs()).to_radians().cos();
    d.min(360.0 - d) * near + 0.35 * (a.el - b.el).abs()
}

/// Posti della sessione, uno per suono: `heights` dice fra quali altezze può stare. Quelli fissati restano di lato
/// dove sono, gli altri vanno a caso ma ben separati: ogni posto è, fra tanti estratti, il più lontano da quelli già
/// presi; di qualche tentativo si tiene il migliore.
pub fn places(fixed: &[Option<Place>], heights: &[(f32, f32)], l: Listen, rng: &mut Rng) -> Vec<Place> {
    let fixed: Vec<Option<Place>> = fixed.iter().zip(heights).map(|(f, h)| f.map(|p| Place { el: p.el.clamp(h.0, h.1), ..p }.fit(l))).collect();
    let mut order: Vec<usize> = (0..fixed.len()).filter(|i| fixed[*i].is_none()).collect();
    let mut best: (f32, Vec<Option<Place>>) = (-1.0, fixed.clone());
    for _ in 0..30 {
        let mut taken: Vec<Place> = fixed.iter().flatten().copied().collect();
        let near = |p: Place, taken: &[Place]| taken.iter().map(|q| split(p, *q)).fold(f32::MAX, f32::min);
        let mut least = f32::MAX;
        let mut all = fixed.clone();
        rng.shuffle(&mut order);
        for i in &order {
            let (from, to) = (heights[*i].0.to_radians().sin(), heights[*i].1.to_radians().sin());
            let one = |rng: &mut Rng| Place { az: (rng.unit() as f32 * 2.0 - 1.0) * l.side(), el: (from + (to - from) * rng.unit() as f32).asin().to_degrees() };
            let p = (0..40).map(|_| one(rng)).map(|p| (near(p, &taken), p)).max_by(|a, b| a.0.total_cmp(&b.0)).expect("quaranta");
            least = least.min(p.0);
            taken.push(p.1);
            all[*i] = Some(p.1);
        }
        if least > best.0 {
            best = (least, all);
        }
    }
    best.1.into_iter().map(|p| p.unwrap_or(Place { az: 0.0, el: 0.0 })).collect()
}

/// Quante direzioni misurate in ogni giro, da −40° a 90° d'altezza; nel file c'è solo la metà destra.
const RINGS: [usize; 14] = [56, 60, 72, 72, 72, 72, 72, 60, 56, 45, 36, 24, 12, 1];

/// Risposta delle due orecchie (sinistro, destro) per la direzione misurata più vicina.
fn hrtf(p: Place) -> ([f32; TAPS], [f32; TAPS]) {
    static DATA: &[u8] = include_bytes!("kemar.bin");
    let ring = ((p.el + 40.0) / 10.0).round().clamp(0.0, 13.0) as usize;
    let start: usize = RINGS[..ring].iter().map(|n| n / 2 + 1).sum();
    let i = start + ((p.az.abs().min(180.0) / 360.0 * RINGS[ring] as f32).round() as usize).min(RINGS[ring] / 2);
    let ear = |e: usize| std::array::from_fn(|t| {
        let k = (i * TAPS + t) * 4 + e * 2;
        i16::from_le_bytes([DATA[k], DATA[k + 1]]) as f32 / 8192.0
    });
    // Misurato a destra: a sinistra si scambiano le orecchie.
    if p.az >= 0.0 { (ear(0), ear(1)) } else { (ear(1), ear(0)) }
}

struct Tap {
    delay: usize,
    left: f32,
    right: f32,
    /// Ritardo in più all'orecchio sinistro e destro.
    dl: usize,
    dr: usize,
}

/// Filtri di una sorgente ferma.
pub struct Position {
    left: [f32; TAPS],
    right: [f32; TAPS],
    walls: Vec<Tap>,
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    // A gruppi di 8: così il compilatore usa le istruzioni vettoriali.
    let mut s = [0.0f32; 8];
    let ((ca, ta), (cb, tb)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let tail: f32 = ta.iter().zip(tb).map(|(x, y)| x * y).sum();
    for (x, y) in ca.iter().zip(cb) {
        for i in 0..8 {
            s[i] += x[i] * y[i];
        }
    }
    s.iter().sum::<f32>() + tail
}

impl Position {
    pub fn new(p: Place) -> Self {
        let g = (1.0 / DIST).sqrt();
        let shape = |h: [f32; TAPS]| {
            let mut out = h.map(|v| v * g);
            // Al contrario: `render` moltiplica per i campioni in ordine di tempo.
            out.reverse();
            out
        };
        let (l, r) = hrtf(p);
        let at = p.metres();
        // Il suono riflesso arriva come da dietro ogni superficie.
        let walls = [(0, WALL), (0, -WALL), (1, WALL), (1, -WALL), (2, FLOOR), (2, -FLOOR)]
            .map(|(axis, wall)| {
                let mut w = at;
                w[axis] = 2.0 * wall - w[axis];
                let len = w.iter().map(|v| v * v).sum::<f32>().sqrt();
                let s = w[0] / len;
                let k = 0.55 * (1.0 / len).sqrt() * (DIST / len).sqrt();
                let itd = (s.abs() * 0.00065 * RATE) as usize;
                Tap {
                    delay: ((len - DIST).max(0.0) / 343.0 * RATE) as usize,
                    left: k * (1.0 - 0.45 * s.max(0.0)),
                    right: k * (1.0 - 0.45 * (-s).max(0.0)),
                    dl: if s > 0.0 { itd } else { 0 },
                    dr: if s < 0.0 { itd } else { 0 },
                }
            })
            .into();
        Self { left: shape(l), right: shape(r), walls }
    }

    /// Somma in `l`/`r` la sorgente; `x` = [`PAST`] campioni passati, poi quelli nuovi. `soft` = gli stessi
    /// ma smorzati (le pareti assorbono gli acuti).
    pub fn render(&self, x: &[f32], soft: &[f32], l: &mut [f32], r: &mut [f32]) {
        for i in 0..l.len() {
            let now = PAST + i;
            let w = &x[now + 1 - TAPS..=now];
            let (mut a, mut b) = (dot(w, &self.left), dot(w, &self.right));
            for t in &self.walls {
                a += soft[now - t.delay - t.dl] * t.left;
                b += soft[now - t.delay - t.dr] * t.right;
            }
            l[i] += a;
            r[i] += b;
        }
    }
}

// ---------------------------------------------------------------- eco di stanza

struct Loop {
    buf: Vec<f32>,
    i: usize,
    z: f32,
}

impl Loop {
    fn new(n: usize) -> Self {
        Self { buf: vec![0.0; n], i: 0, z: 0.0 }
    }

    fn comb(&mut self, x: f32, back: f32) -> f32 {
        let y = self.buf[self.i];
        self.z += 0.55 * (y - self.z);
        self.buf[self.i] = x + self.z * back;
        self.i = (self.i + 1) % self.buf.len();
        y
    }

    fn pass(&mut self, x: f32) -> f32 {
        let d = self.buf[self.i];
        let y = d - 0.5 * x;
        self.buf[self.i] = x + 0.5 * y;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}

/// Riverbero di una stanza piccola (circa mezzo secondo), diverso per le due orecchie.
pub struct Room {
    ears: [(Vec<Loop>, Vec<Loop>); 2],
    level: f32,
}

impl Room {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let make = |k: usize| ([1617, 1789, 1931, 2089, 2239, 2393].map(|n| Loop::new(n + k)).into(), [601, 211].map(|n| Loop::new(n + k)).into());
        let fresh = || [make(0), make(37)];
        // Il livello si misura: energia della coda = 1/12 di quella di un suono a un metro.
        let mut r = Self { ears: fresh(), level: 1.0 };
        let e: f32 = (0..RATE as usize).map(|i| r.next(if i == 0 { 1.0 } else { 0.0 }).0.powi(2)).sum();
        Self { ears: fresh(), level: (1.0 / 12.0 / e).sqrt() }
    }

    pub fn next(&mut self, x: f32) -> (f32, f32) {
        let k = self.level;
        let mut one = |i: usize| {
            let (combs, passes) = &mut self.ears[i];
            let y = combs.iter_mut().map(|c| c.comb(x, 0.62)).sum::<f32>();
            passes.iter_mut().fold(y, |y, p| p.pass(y)) * k
        };
        (one(0), one(1))
    }
}

// ---------------------------------------------------------------- casse

const FIR: usize = 512;

/// Cancella nelle casse quello che arriverebbe all'orecchio sbagliato. Lavora su somma e differenza dei due
/// canali: la testa è simmetrica, quindi bastano due filtri.
pub struct Crosstalk {
    sum: Vec<f32>,
    diff: Vec<f32>,
    /// Somma e differenza passate.
    s: Vec<f32>,
    d: Vec<f32>,
}

type C = (f64, f64);

fn dft(x: &[f32], k: usize, n: usize) -> C {
    x.iter().enumerate().fold((0.0, 0.0), |(re, im), (t, v)| {
        let a = -2.0 * std::f64::consts::PI * (k * t % n) as f64 / n as f64;
        (re + *v as f64 * a.cos(), im + *v as f64 * a.sin())
    })
}

impl Crosstalk {
    /// `deg`: angolo di ogni cassa rispetto a davanti.
    pub fn new(deg: f32) -> Self {
        // Dalla cassa destra all'orecchio destro arriva `near`, al sinistro `far`.
        let (far, near) = hrtf(Place { az: deg, el: 0.0 });
        let (front, _) = hrtf(Place { az: 0.0, el: 0.0 });
        let half = FIR / 2 + 1;
        let (mut fs, mut fd): (Vec<C>, Vec<C>) = (vec![], vec![]);
        for k in 0..half {
            let hz = k as f64 * RATE as f64 / FIR as f64;
            let (a, b, h) = (dft(&near, k, FIR), dft(&far, k, FIR), dft(&front, k, FIR));
            let inv = |z: C| {
                let p = z.0 * z.0 + z.1 * z.1 + 0.03;
                (z.0 / p, -z.1 / p)
            };
            let abs = |z: C| z.0.hypot(z.1);
            let (s, d) = (inv((a.0 + b.0, a.1 + b.1)), inv((a.0 - b.0, a.1 - b.1)));
            // Un suono al centro esce dalle casse com'è: cambia la direzione, non il timbro.
            let eq = 1.0 / (abs(s) * abs(h)).max(0.05);
            // Sotto 200 Hz costerebbe troppa potenza, sopra 7 kHz basta muovere la testa: lì niente cancellazione.
            let ramp = |x: f64| x.clamp(0.0, 1.0);
            let on = ramp((hz - 120.0) / 180.0) * ramp((9000.0 - hz) / 3000.0);
            let mut d = (d.0 * on + s.0 * (1.0 - on), d.1 * on + s.1 * (1.0 - on));
            // Al massimo +9 dB sulla differenza.
            let over = abs(d) / (abs(s) * 2.8).max(1e-9);
            if over > 1.0 {
                d = (d.0 / over, d.1 / over);
            }
            fs.push((s.0 * eq, s.1 * eq));
            fd.push((d.0 * eq, d.1 * eq));
        }
        // Ritorno nel tempo, ritardato di un quarto per tenere anche la parte che anticipa.
        let back = |f: &[C]| -> Vec<f32> {
            let mut out: Vec<f32> = (0..FIR)
                .map(|t| {
                    let t0 = (t + FIR - FIR / 4) % FIR;
                    let v: f64 = f.iter().enumerate().map(|(k, z)| {
                        let a = 2.0 * std::f64::consts::PI * (k * t0 % FIR) as f64 / FIR as f64;
                        (z.0 * a.cos() - z.1 * a.sin()) * if k == 0 || k == FIR / 2 { 1.0 } else { 2.0 }
                    }).sum();
                    let edge = (t.min(FIR - 1 - t) as f64 / 40.0).min(1.0);
                    (v / FIR as f64 * edge) as f32
                })
                .collect();
            out.reverse();
            out
        };
        Self { sum: back(&fs), diff: back(&fd), s: vec![0.0; FIR], d: vec![0.0; FIR] }
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let keep = self.s.len() - FIR;
        self.s.drain(..keep);
        self.d.drain(..keep);
        for (a, b) in l.iter().zip(r.iter()) {
            self.s.push((a + b) * 0.5);
            self.d.push((a - b) * 0.5);
        }
        for i in 0..l.len() {
            let w = i + 1..i + 1 + FIR;
            let (s, d) = (dot(&self.s[w.clone()], &self.sum), dot(&self.d[w], &self.diff));
            (l[i], r[i]) = (s + d, s - d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(az: f32) -> Place {
        Place { az, el: 0.0 }
    }

    /// Impulso da `p`: quello che esce sui due canali.
    const SPEAKERS: [f32; 4] = [25.0, 30.0, 40.0, 50.0];

    fn impulse(p: Place, l: Listen) -> (Vec<f32>, Vec<f32>) {
        impulse_at(p, l, 30.0)
    }

    fn impulse_at(p: Place, l: Listen, deg: f32) -> (Vec<f32>, Vec<f32>) {
        let mut x = vec![0.0; PAST + 4800];
        x[PAST + 200] = 1.0;
        let (mut a, mut b) = (vec![0.0; 4800], vec![0.0; 4800]);
        Position { walls: vec![], ..Position::new(p) }.render(&x, &x, &mut a, &mut b);
        if l == Listen::Casse {
            Crosstalk::new(deg).run(&mut a, &mut b);
        }
        (a, b)
    }

    fn conv(x: &[f32], h: &[f32]) -> Vec<f32> {
        (0..x.len()).map(|i| (0..h.len().min(i + 1)).map(|k| x[i - k] * h[k]).sum()).collect()
    }

    /// Quello che sentono le orecchie davanti a due casse a ±`deg`.
    fn ears((l, r): (Vec<f32>, Vec<f32>), deg: f32) -> (Vec<f32>, Vec<f32>) {
        let (far, near) = hrtf(Place { az: deg, el: 0.0 });
        let add = |a: Vec<f32>, b: Vec<f32>| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<f32>>();
        (add(conv(&l, &near), conv(&r, &far)), add(conv(&l, &far), conv(&r, &near)))
    }

    /// Differenza di volume (dB, destro − sinistro, 500 Hz–6 kHz) e di tempo (µs, sotto 1,5 kHz) fra le orecchie.
    fn cues((l, r): &(Vec<f32>, Vec<f32>)) -> (f32, f32) {
        let (l, r) = (&l[..1024], &r[..1024]);
        let e = |x: &[f32]| (11..128).map(|k| dft(x, k, 1024)).map(|z| z.0 * z.0 + z.1 * z.1).sum::<f64>();
        let low = |x: &[f32]| {
            let mut y = x.to_vec();
            for _ in 0..3 {
                let mut z = 0.0;
                y.iter_mut().for_each(|v| {
                    z += 0.18 * (*v - z);
                    *v = z;
                });
            }
            y
        };
        let (a, b) = (low(l), low(r));
        let at = |d: i32| (60..960).map(|i| a[i] * b[(i as i32 - d) as usize]).sum::<f32>();
        let best = (-50..=50).max_by(|x, y| at(*x).total_cmp(&at(*y))).unwrap();
        ((10.0 * (e(r) / e(l)).log10()) as f32, best as f32 * 1e6 / RATE)
    }

    #[test]
    fn direzione_in_cuffia() {
        let (ild, itd) = cues(&impulse(side(0.0), Listen::Cuffie));
        assert!(ild.abs() < 0.5 && itd.abs() < 25.0);
        let mut last = 0.0;
        for deg in [15.0, 30.0, 45.0, 60.0, 80.0] {
            let (ild, itd) = cues(&impulse(side(deg), Listen::Cuffie));
            let (il2, it2) = cues(&impulse(side(-deg), Listen::Cuffie));
            assert!(ild > 2.0 && itd > last, "{deg}°: {ild} dB, {itd} µs");
            assert!((ild + il2).abs() < 0.1 && (itd + it2).abs() < 1.0, "sinistra speculare");
            last = itd;
        }
        assert!((550.0..900.0).contains(&last), "a 80° circa 0,7 ms: {last}");
    }

    #[test]
    fn direzione_con_le_casse() {
        for s in SPEAKERS {
        for (deg, el) in [-80.0f32, -60.0, -45.0, -15.0, 0.0, 15.0, 30.0, 45.0, 60.0, 80.0].into_iter().flat_map(|d| [-30.0, 0.0, 30.0, 60.0].map(|e| (d, e))) {
            let p = Place { az: deg, el };
            let want = cues(&impulse(p, Listen::Cuffie));
            let got = cues(&ears(impulse_at(p, Listen::Casse, s), s));
            let plain = cues(&ears(impulse(p, Listen::Cuffie), s));
            println!("casse a {s}°, suono a {deg:>4}° alto {el:>3}°  vero {:.1} dB {:.0} µs   casse {:.1} dB {:.0} µs   senza filtro {:.1} dB {:.0} µs", want.0, want.1, got.0, got.1, plain.0, plain.1);
            assert!((want.0 - got.0).abs() < 4.0, "{deg}°, {el}°: volume");
            assert!((want.1 - got.1).abs() < 170.0, "{deg}°, {el}°: tempo");
        }
        }
        // Un suono al centro esce uguale dalle due casse e circa allo stesso volume.
        let (l, r) = impulse(side(0.0), Listen::Casse);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-4));
        let e: f32 = l.iter().map(|v| v * v).sum();
        assert!((0.5..2.0).contains(&(e * DIST)), "{e}");
    }

    /// Timbro all'orecchio destro in tre fasce sopra i 3 kHz, in dB rispetto ai gravi.
    fn colour(r: &[f32]) -> [f32; 3] {
        let e = |a: usize, b: usize| (a..b).map(|k| dft(&r[..1024], k, 1024)).map(|z| 10.0 * (z.0 * z.0 + z.1 * z.1 + 1e-12).log10()).sum::<f64>() / (b - a) as f64;
        let low = e(8, 32);
        [(64, 120), (120, 190), (190, 260)].map(|(a, b)| (e(a, b) - low) as f32)
    }

    #[test]
    fn altezza() {
        for s in [30.0, 40.0] {
            // Da davanti, in alto e in basso: nessuna differenza fra le orecchie, ma un altro timbro.
            let at = |el: f32| {
                let p = Place { az: 0.0, el };
                let (real, cased) = (impulse(p, Listen::Cuffie), ears(impulse_at(p, Listen::Casse, s), s));
                assert!(cues(&real).0.abs() < 0.5 && cues(&cased).0.abs() < 0.5);
                (colour(&real.1), colour(&cased.1))
            };
            let zero = at(0.0);
            for el in [-40.0, 40.0, 70.0] {
                let v = at(el);
                let by = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] { std::array::from_fn(|i| a[i] - b[i]) };
                let (real, cased) = (by(v.0, zero.0), by(v.1, zero.1));
                println!("altezza {el}°, casse a {s}°: in cuffia {real:.1?} dB, dalle casse {cased:.1?} dB");
                assert!(real.iter().any(|d| d.abs() > 3.0), "si deve distinguere: {real:?}");
                assert!(real.iter().zip(cased).all(|(a, b)| (a - b).abs() < 2.0), "con le casse resta: {real:?} {cased:?}");
            }
        }
    }

    #[test]
    fn stanza() {
        // L'eco si spegne e resta finita.
        let mut r = Room::new();
        let y: Vec<f32> = (0..96_000).map(|i| r.next(if i == 0 { 1.0 } else { 0.0 }).0).collect();
        let en = |a: usize, b: usize| y[a..b].iter().map(|v| v * v).sum::<f32>();
        assert!((en(0, 96_000) - 1.0 / 12.0).abs() < 0.01);
        assert!(en(28_800, 96_000) < en(0, 96_000) * 1e-3, "dopo 0,6 s non si sente più");
        for az in (-180..180).step_by(10) {
            for el in (-40..=90).step_by(10) {
                let p = Place { az: az as f32, el: el as f32 };
                assert!((p.metres().iter().map(|v| v * v).sum::<f32>().sqrt() - DIST).abs() < 1e-4, "tutti alla stessa distanza");
                // Nessun posto possibile legge prima dell'inizio dei campioni passati.
                assert!(Position::new(p).walls.iter().all(|t| t.delay + t.dl.max(t.dr) < PAST));
            }
        }
    }

    #[test]
    fn posti() {
        let mut worst = [f32::MAX; 2];
        for seed in 1..100u64 {
            let mut rng = Rng::new(seed * 104_729);
            for (k, l) in [Listen::Casse, Listen::Cuffie].into_iter().enumerate() {
                let p = places(&[None; 14], &[(LOW, HIGH); 14], l, &mut rng);
                for (i, a) in p.iter().enumerate() {
                    assert!(a.apart(a.fit(l)) < 1e-3);
                    worst[k] = p[..i].iter().map(|b| a.apart(*b)).fold(worst[k], f32::min);
                }
                assert!(p.iter().any(|a| a.el > 25.0) && p.iter().any(|a| a.el < -10.0), "alti e bassi");
                assert!(p.iter().any(|a| a.az > 40.0) && p.iter().any(|a| a.az < -40.0), "da una parte e dall'altra");
                assert!(l == Listen::Casse || p.iter().any(|a| a.az.abs() > 100.0), "in cuffia anche dietro");
            }
            let mut fixed = [None; 14];
            fixed[3] = Some(Place { az: 45.0, el: 10.0 });
            let mut heights = [(LOW, HIGH); 14];
            (heights[3], heights[5]) = ((-30.0, -5.0), (-25.0, -25.0));
            let p = places(&fixed, &heights, Listen::Casse, &mut rng);
            assert_eq!(p[3], Place { az: 45.0, el: -5.0 }, "di lato resta, in altezza solo dove può stare");
            assert!((p[5].el + 25.0).abs() < 0.01, "a terra");
            assert!(p.iter().enumerate().all(|(i, a)| i == 3 || a.apart(p[3]) > 0.15), "nessuno sopra a quello fissato");
        }
        println!("più vicini: {worst:?}");
        assert!(worst.iter().all(|w| *w > 0.2), "ben separati: {worst:?}");
        assert_eq!(Place { az: -120.0, el: 95.0 }.fit(Listen::Casse), Place { az: -60.0, el: HIGH });
    }
}
