//! Motore audio: ogni suono è una traccia continua, ferma in un punto dello spazio (`spazio.rs`), fatta
//! di file della sua categoria in ordine casuale. Un thread per traccia decodifica in anticipo; il mixer
//! somma, e abbassa i suoni mentre parla la voce.

use glance_core::{t, tf};
use crate::att::{Category, Plan, Rng, Say, Settings};
use crate::bilancio::{self, Profile, Role};
use crate::spazio::{Crosstalk, Listen, PAST, Place, Position, Room, dot};
use anyhow::{Context, Result, bail};
use rodio::Source;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Duration;

pub const RATE: u32 = 48_000;
/// Oltre questa durata (podcast, audiolibri) si parte da un punto a caso e si va avanti.
const LONG: f64 = 60.0;
const PIECE: f64 = 20.0;
/// Volume efficace a cui si porta ogni file, e quello di tutti i suoni insieme.
const LEVEL: f32 = 0.06;
const MIX_LEVEL: f32 = 0.13;
const VOICE_LEVEL: f32 = 0.17;
const DUCK: f32 = 0.35;

pub struct Shared {
    frame: AtomicU64,
    pub paused: AtomicBool,
    volume: AtomicU32,
    done: AtomicBool,
    /// File cominciati: fotogramma, suono, nome. Per il diario.
    played: Mutex<Vec<(u64, usize, Arc<str>)>>,
    /// Volume dato a ogni suono dal bilanciamento, in dB.
    pub levels: Vec<f32>,
}

impl Shared {
    pub fn seconds(&self) -> f64 {
        self.frame.load(Relaxed) as f64 / RATE as f64
    }

    /// File cominciati: secondo, suono, nome.
    pub fn played(&self) -> Vec<(f64, usize, Arc<str>)> {
        self.played.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(f, i, n)| (*f as f64 / RATE as f64, *i, n.clone())).collect()
    }

    pub fn done(&self) -> bool {
        self.done.load(Relaxed)
    }

    pub fn set_volume(&self, percent: u32) {
        self.volume.store(percent, Relaxed);
    }
}

// ---------------------------------------------------------------- file

type Decoder = rodio::Decoder<std::io::BufReader<std::fs::File>>;

/// File aperto, letto in mono a [`RATE`].
struct Reader {
    dec: Decoder,
    channels: usize,
    /// Campioni del file per ogni campione in uscita.
    step: f64,
    pos: f64,
    a: f32,
    b: f32,
    ended: bool,
}

impl Reader {
    fn open(p: &Path) -> Result<Self> {
        let dec = Decoder::try_from(std::fs::File::open(p)?).with_context(|| p.display().to_string())?;
        let (channels, rate) = (dec.channels().get() as usize, dec.sample_rate().get());
        Ok(Self { dec, channels, step: rate as f64 / RATE as f64, pos: 2.0, a: 0.0, b: 0.0, ended: false })
    }

    fn mono(&mut self) -> Option<f32> {
        let mut s = 0.0;
        for _ in 0..self.channels {
            s += self.dec.next()?;
        }
        Some(s / self.channels as f32)
    }

    /// Fino a `seconds` secondi; meno (o niente) se il file finisce.
    fn read(&mut self, seconds: f64) -> Vec<f32> {
        let n = (seconds * RATE as f64) as usize;
        let mut out = Vec::with_capacity(n.min(RATE as usize * 30));
        while out.len() < n && !self.ended {
            while self.pos >= 1.0 {
                match self.mono() {
                    Some(v) => (self.a, self.b) = (self.b, v),
                    None => {
                        self.ended = true;
                        return out;
                    }
                }
                self.pos -= 1.0;
            }
            out.push(self.a + (self.b - self.a) * self.pos as f32);
            self.pos += self.step;
        }
        out
    }
}

/// Fattore che porta un pezzo al volume `level`, misurato solo dove il suono c'è (un cane che abbaia ogni
/// tanto non deve diventare un tuono), senza far saturare i picchi.
fn gain(s: &[f32], level: f32) -> f32 {
    let win = RATE as usize / 20;
    let mut p: Vec<f32> = s.chunks(win).map(|w| w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32).collect();
    p.sort_by(|a, b| b.total_cmp(a));
    let loud: Vec<f32> = p.iter().copied().take_while(|v| *v > p[0] * 0.03).collect();
    let mut rms = (loud.iter().sum::<f32>() / loud.len().max(1) as f32).sqrt();
    // Pochi colpi secchi in un file lungo, molto sopra un suono che continua: conta il suono, i colpi li smorza `scale`.
    if p.len() >= 160 && loud.len() <= 8 {
        let rest: Vec<f32> = p[loud.len()..].iter().copied().take_while(|v| *v > p[8] * 0.03).collect();
        let r = (rest.iter().sum::<f32>() / rest.len().max(1) as f32).sqrt();
        // Il solo fruscio di fondo fra un verso e l'altro non è un suono: deve staccarsi dai momenti più quieti.
        if rest.len() * 100 > p.len() * 15 && r < rms * 0.56 && r > rms * 0.1 && r * r > p[p.len() * 4 / 5] * 4.0 {
            return (level / r).min(level / rms * 4.0);
        }
        rms = rms.max(r);
    }
    let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if rms < 1e-5 { 0.0 } else { (level / rms).min(0.8 / peak) }
}

/// Porta al volume; quello che supererebbe 0,8 si piega invece di tagliarsi.
fn scale(s: &mut [f32], k: f32) {
    let over = s.iter().any(|v| (v * k).abs() > 0.8);
    for v in s {
        *v *= k;
        if over && v.abs() > 0.4 {
            *v = v.signum() * (0.4 + 0.4 * ((v.abs() - 0.4) / 0.4).tanh());
        }
    }
}

fn fade(s: &mut [f32], n: usize, end: bool) {
    let n = n.min(s.len());
    let len = s.len();
    for i in 0..n {
        let k = if end { len - 1 - i } else { i };
        s[k] *= i as f32 / n as f32;
    }
}

const MS: usize = RATE as usize / 1000;

/// Pezzo di suono, se deve cadere a un momento preciso il suo fotogramma d'inizio, e il nome del file.
type Piece = (Vec<f32>, Option<u64>, Arc<str>);

fn file_name(p: &Path) -> Arc<str> {
    p.file_name().map_or("".into(), |n| n.to_string_lossy().into())
}

/// Riempie la traccia finché qualcuno la ascolta. Finisce anche se nessun file si legge.
fn feed(files: Vec<PathBuf>, mut rng: Rng, tx: SyncSender<Piece>) {
    let mut bag: Vec<&PathBuf> = vec![];
    let mut failed = 0;
    while failed < files.len() * 2 {
        if bag.is_empty() {
            bag = files.iter().collect();
            rng.shuffle(&mut bag);
        }
        let Some((name, mut r)) = bag.pop().and_then(|p| Some((file_name(p), Reader::open(p).ok()?))) else {
            failed += 1;
            continue;
        };
        let long = r.dec.total_duration().map(|d| d.as_secs_f64()).filter(|d| *d > LONG);
        if let Some(d) = long {
            // Se il salto non riesce si parte dall'inizio.
            let _ = r.dec.try_seek(Duration::from_secs_f64(d * 0.8 * rng.unit()));
        }
        let mut g = None;
        loop {
            let mut s = r.read(if long.is_some() { PIECE } else { LONG });
            if s.is_empty() {
                break;
            }
            let first = g.is_none();
            let k = *g.get_or_insert_with(|| gain(&s, LEVEL));
            scale(&mut s, k);
            if first {
                fade(&mut s, 30 * MS, false);
            }
            let last = r.ended || long.is_none();
            if last {
                fade(&mut s, 80 * MS, true);
                // Una piccola pausa, mai uguale, fra un file e l'altro.
                s.resize(s.len() + (100 + rng.below(600)) * MS, 0.0);
            }
            if k > 0.0 {
                failed = 0;
                if tx.send((s, None, name.clone())).is_err() {
                    return;
                }
            }
            if last {
                break;
            }
        }
        if g.is_none_or(|k| k == 0.0) {
            failed += 1;
        }
    }
}

/// Nei brani i passaggi piano salgono, fino a 10 dB: se no fra gli altri suoni spariscono per minuti. `last` è il
/// guadagno a cui era arrivato il pezzo prima.
fn even(s: &mut [f32], last: &mut Option<f32>) {
    let win = RATE as usize * 2;
    for w in s.chunks_mut(win) {
        let rms = (w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt();
        let to = (LEVEL * 0.8 / rms.max(1e-5)).clamp(0.8, 3.2);
        let from = last.unwrap_or(to);
        let n = w.len() as f32;
        let peak = w.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let to = to.min(0.8 / peak.max(1e-5)).max(0.5);
        w.iter_mut().enumerate().for_each(|(i, v)| *v *= from + (to - from) * i as f32 / n);
        *last = Some(to);
    }
}

/// `f` su ogni elemento, in parallelo; risultati nello stesso ordine.
pub(crate) fn par<T: Sync, R: Send>(v: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicU64::new(0);
    let out: Vec<Mutex<Option<R>>> = v.iter().map(|_| Mutex::new(None)).collect();
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores.min(v.len()) {
            s.spawn(|| {
                while let Some((x, o)) = Some(next.fetch_add(1, Relaxed) as usize).and_then(|i| Some((v.get(i)?, &out[i]))) {
                    *o.lock().unwrap() = Some(f(x));
                }
            });
        }
    });
    out.into_iter().map(|o| o.into_inner().unwrap().unwrap()).collect()
}

/// Un pezzo di ogni file di un tipo (al massimo sei), già a volume: il bilanciamento deve valere per tutti, non solo
/// per quello che parte per primo.
fn sample(files: &[PathBuf]) -> Vec<f32> {
    let mut all = vec![];
    for p in files.iter().take(6) {
        if let Ok(mut r) = Reader::open(p) {
            let mut s = r.read(PIECE);
            let k = gain(&s, LEVEL);
            scale(&mut s, k);
            all.extend(s);
        }
    }
    all
}

/// Come [`feed`] ma per una categoria con i tipi: ognuno suona esattamente nel suo turno.
fn feed_kinds(c: Category, turns: Vec<(f64, usize)>, end: f64, mut rng: Rng, tx: SyncSender<Piece>) {
    let frame = |t: f64| (t * RATE as f64) as u64;
    let ends = turns.iter().skip(1).map(|t| t.0).chain([end]);
    let mut heard = false;
    let music = c.role() == Role::Music;
    for ((at, kind), to) in turns.iter().zip(ends) {
        let (mut now, to) = (frame(*at), frame(to));
        // I file del tipo, già a volume; quelli rotti o muti si saltano. Quelli lunghi (None) si leggono a pezzi.
        let mut files: Vec<(&PathBuf, Option<Vec<f32>>)> = c.kinds[*kind]
            .files
            .iter()
            .filter_map(|p| {
                let mut r = Reader::open(p).ok()?;
                if r.dec.total_duration().is_some_and(|d| d.as_secs_f64() > PIECE) {
                    return Some((p, None));
                }
                let mut s = r.read(LONG);
                let k = gain(&s, LEVEL);
                scale(&mut s, k);
                fade(&mut s, 30 * MS, false);
                fade(&mut s, 80 * MS, true);
                (!s.is_empty() && k > 0.0).then_some((p, Some(s)))
            })
            .collect();
        heard |= !files.is_empty();
        if !heard {
            continue;
        }
        // Manda un pezzo, tagliato alla fine del turno; falso se nessuno ascolta più.
        let put = |mut s: Vec<f32>, now: &mut u64, p: &Path| {
            let left = (to - *now) as usize;
            if s.len() >= left {
                s.truncate(left);
                fade(&mut s, 80 * MS, true);
            }
            let at = *now;
            *now += s.len() as u64;
            tx.send((s, Some(at), file_name(p))).is_ok()
        };
        while now < to {
            let before = now;
            rng.shuffle(&mut files);
            for (p, short) in &files {
                let pause = (100 + rng.below(600)) * MS;
                if let Some(s) = short {
                    let mut s = s.clone();
                    s.resize(s.len() + pause, 0.0);
                    if !put(s, &mut now, p) {
                        return;
                    }
                } else if let Ok(mut r) = Reader::open(p) {
                    // Un brano: dall'inizio alla fine, tutto allo stesso volume.
                    let (mut k, mut level) = (None, None);
                    while now < to && !r.ended {
                        let mut s = r.read(PIECE);
                        let first = k.is_none();
                        let k = *k.get_or_insert_with(|| gain(&s, LEVEL));
                        scale(&mut s, k);
                        if music {
                            even(&mut s, &mut level);
                        }
                        if first {
                            fade(&mut s, 30 * MS, false);
                        }
                        if r.ended {
                            fade(&mut s, 80 * MS, true);
                            s.resize(s.len() + pause, 0.0);
                        }
                        if !put(s, &mut now, p) {
                            return;
                        }
                    }
                }
                if now >= to {
                    break;
                }
            }
            if now == before {
                break;
            }
        }
    }
}

// ---------------------------------------------------------------- mixer

/// Fotogrammi elaborati insieme (10 ms).
const BLOCK: usize = 480;
/// Il rialzo arriva in circa mezzo secondo, mentre la voce finisce: niente scatti.
const LIFT_SPEED: f32 = 1.0 / (0.15 * RATE as f32);

struct Track {
    rx: Receiver<Piece>,
    buf: Vec<f32>,
    pos: usize,
    gain: f32,
    /// Rialzo di adesso: sale e scende piano verso quello voluto.
    lift: f32,
    /// Filtro che lo bilancia con gli altri, e i campioni che gli servono.
    shape: Option<[f32; bilancio::TAPS]>,
    raw: Vec<f32>,
    /// File appena cominciato, da segnare.
    fresh: Option<Arc<str>>,
    at: Position,
    /// Campioni passati e del blocco, com'erano e smorzati (per le pareti).
    past: Vec<f32>,
    soft: Vec<f32>,
    z: f32,
}

impl Track {
    fn new(rx: Receiver<Piece>, buf: Vec<f32>, at: Position, gain: f32) -> Self {
        Self { rx, buf, pos: 0, gain, lift: 1.0, shape: None, raw: vec![0.0; bilancio::TAPS + BLOCK], fresh: None, at, past: vec![0.0; PAST + BLOCK], soft: vec![0.0; PAST + BLOCK], z: 0.0 }
    }

    /// Somma un blocco alle orecchie e, uguale per ogni distanza, alla stanza.
    fn render(&mut self, frame: u64, lift: f32, l: &mut [f32], r: &mut [f32], room: &mut [f32]) {
        self.past.copy_within(BLOCK.., 0);
        self.soft.copy_within(BLOCK.., 0);
        self.raw.copy_within(BLOCK.., 0);
        for (i, send) in room.iter_mut().enumerate() {
            while self.pos >= self.buf.len() && let Ok((b, at, name)) = self.rx.try_recv() {
                self.fresh = Some(name);
                // Un pezzo arrivato tardi si prende da dove si dovrebbe essere: la voce resta d'accordo col suono.
                (self.buf, self.pos) = (b, at.map_or(0, |at| (frame + i as u64).saturating_sub(at) as usize));
            }
            self.raw[bilancio::TAPS + i] = self.buf.get(self.pos).copied().unwrap_or(0.0);
            let v = match &self.shape {
                Some(h) => dot(&self.raw[i + 1..=bilancio::TAPS + i], h),
                None => self.raw[bilancio::TAPS + i],
            } * self.gain * self.lift;
            self.lift += (lift - self.lift) * LIFT_SPEED;
            self.pos += 1;
            self.z += 0.45 * (v - self.z);
            self.past[PAST + i] = v;
            self.soft[PAST + i] = self.z;
            *send += v;
        }
        self.at.render(&self.past, &self.soft, l, r);
    }
}

pub struct Mix {
    tracks: Vec<Track>,
    room: Room,
    /// Solo per le casse.
    cross: Option<Crosstalk>,
    /// Comandi: fotogramma d'inizio e voce, in ordine.
    cues: Vec<(u64, Arc<Vec<f32>>)>,
    cue: usize,
    /// Da quale fotogramma e quale suono si segue; quello si alza di `boost` volte.
    targets: Vec<(u64, Option<usize>)>,
    boost: f32,
    /// Suono che guida il respiro, e volume del sottofondo (`calma.rs`).
    pub(crate) pacer: Option<crate::calma::Pacer>,
    pub(crate) trim: f32,
    voice: Option<(Arc<Vec<f32>>, usize)>,
    duck: f32,
    gate: f32,
    frame: u64,
    end: u64,
    shared: Arc<Shared>,
    /// Blocco già calcolato ma non ancora uscito: il limitatore guarda 10 ms avanti.
    ahead: Option<Vec<f32>>,
    level: f32,
    out: Vec<f32>,
    at: usize,
}

impl Mix {
    /// Il prossimo blocco (sinistro e destro alternati), prima del limitatore.
    fn block(&mut self) -> Option<Vec<f32>> {
        if self.frame >= self.end {
            return None;
        }
        // Volume e pausa con una rampa, senza scatti.
        let paused = self.shared.paused.load(Relaxed);
        let want = if paused { 0.0 } else { (self.shared.volume.load(Relaxed) as f32 / 100.0).powi(2) * 2.0 };
        let from = self.gate;
        self.gate += (want - from).clamp(-0.4, 0.4);
        if paused && from == 0.0 {
            return Some(vec![0.0; BLOCK * 2]);
        }
        let (mut l, mut r, mut room) = ([0.0; BLOCK], [0.0; BLOCK], [0.0; BLOCK]);
        let target = self.targets.iter().rev().find(|t| t.0 <= self.frame).and_then(|t| t.1);
        for (i, t) in self.tracks.iter_mut().enumerate() {
            t.render(self.frame, if target == Some(i) { self.boost } else { 1.0 }, &mut l, &mut r, &mut room);
            if let Some(name) = t.fresh.take() {
                self.shared.played.lock().unwrap_or_else(|e| e.into_inner()).push((self.frame, i, name));
            }
        }
        for i in 0..BLOCK {
            let (a, b) = self.room.next(room[i]);
            l[i] += a;
            r[i] += b;
        }
        if let Some(c) = &mut self.cross {
            c.run(&mut l, &mut r);
        }
        if let Some((at, v)) = self.cues.get(self.cue) && *at <= self.frame {
            self.voice = Some((v.clone(), 0));
            self.cue += 1;
        }
        let to = if self.voice.is_some() { DUCK } else { 1.0 };
        let n = BLOCK.min((self.end - self.frame) as usize);
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            // La voce guida sta al centro, asciutta: non si confonde con i suoni.
            let v = self.voice.as_ref().and_then(|(s, k)| s.get(k + i)).copied().unwrap_or(0.0);
            self.duck += (to - self.duck) * 0.0004;
            // Entrata e uscita di 2 s di tutto l'insieme.
            let now = self.frame + i as u64;
            let k = self.duck * self.trim * (now.min(self.end - now) as f32 / (2 * RATE) as f32).min(1.0);
            let g = from + (self.gate - from) * i as f32 / BLOCK as f32;
            let (pl, pr) = self.pacer.as_mut().map_or((0.0, 0.0), |p| p.next(now));
            out.push((l[i] * k + pl + v) * g);
            out.push((r[i] * k + pr + v) * g);
        }
        if let Some((s, k)) = &mut self.voice {
            *k += BLOCK;
            if *k >= s.len() {
                self.voice = None;
            }
        }
        self.frame += n as u64;
        self.shared.frame.store(self.frame, Relaxed);
        Some(out)
    }

    /// Riempie `out` abbassando, se serve, prima che arrivi il picco: niente distorsione. Falso = finito.
    fn refill(&mut self) -> bool {
        let Some(mut now) = self.ahead.take().or_else(|| self.block()) else {
            self.shared.done.store(true, Relaxed);
            return false;
        };
        self.ahead = self.block();
        let room = |b: &[f32]| 0.85 / b.iter().fold(0.85f32, |m, v| m.max(v.abs()));
        // Il livello alla fine del blocco va bene sia per questo sia per il prossimo; risale piano.
        let end = room(&now).min(self.ahead.as_deref().map_or(1.0, room)).min(self.level * 1.02);
        let from = self.level;
        let n = now.len();
        for (i, v) in now.iter_mut().enumerate() {
            *v *= from + (end - from) * i as f32 / n as f32;
        }
        self.level = end;
        (self.out, self.at) = (now, 0);
        true
    }
}

impl Iterator for Mix {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.out.len() && !self.refill() {
            return None;
        }
        self.at += 1;
        Some(self.out[self.at - 1])
    }
}

impl Source for Mix {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        const { rodio::ChannelCount::new(2).unwrap() }
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        const { rodio::SampleRate::new(RATE).unwrap() }
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

// ---------------------------------------------------------------- voce

/// Voci guida fra cui scegliere (Kokoro); la prima è quella di partenza.
pub const SPEAKERS: [&str; 2] = ["heart", "bella"];

/// La voce scelta, o la prima se il nome non è fra quelle che ci sono.
pub fn speaker(name: &str) -> &'static str {
    SPEAKERS.into_iter().find(|s| *s == name).unwrap_or(SPEAKERS[0])
}

/// Frase della voce guida: `_voce/_<voce>/<lingua>/<nome>.ogg`; se manca, quella di prima (`_voce/[en/]<nome>.wav`), e per
/// una categoria aggiunta a mano espeak-ng, se c'è.
pub(crate) fn voice(root: &Path, who: &str, name: &str, text: &str) -> Vec<f32> {
    let lang = t!("it", "en");
    let dir = root.join("_voce");
    let file = if lang == "it" { dir.clone() } else { dir.join(lang) }.join(format!("{name}.wav"));
    let read = |p: &Path| Reader::open(p).map(|mut r| r.read(LONG)).unwrap_or_default();
    let mut s = read(&dir.join(format!("_{}", speaker(who))).join(lang).join(format!("{name}.ogg")));
    if s.is_empty() {
        s = read(&file);
    }
    if s.is_empty()
        && let Ok(o) = std::process::Command::new("espeak-ng").args(["-v", lang, "-s", "150", "--stdout", "--", text]).stderr(std::process::Stdio::null()).output()
        && o.status.success()
    {
        // Da --stdout la durata nell'intestazione è finta: si legge da un file, che non serve tenere.
        if let Ok(d) = tempdir() {
            let p = d.join("voce.wav");
            if std::fs::write(&p, &o.stdout).is_ok() {
                s = read(&p);
            }
            let _ = std::fs::remove_dir_all(d);
        }
    }
    // Via il silenzio ai bordi: il comando deve arrivare all'istante giusto.
    let loud = |v: &f32| v.abs() > 0.01;
    let from = s.iter().position(loud).unwrap_or(0).saturating_sub(10 * MS);
    let to = (s.iter().rposition(loud).map_or(0, |i| i + 1) + 60 * MS).min(s.len());
    let mut s = s.get(from..to).unwrap_or(&[]).to_vec();
    let k = gain(&s, VOICE_LEVEL);
    s.iter_mut().for_each(|v| *v *= k);
    s
}

fn tempdir() -> std::io::Result<PathBuf> {
    let d = std::env::temp_dir().join(format!("glance-voce-{}-{}", std::process::id(), Rng::random().next()));
    std::fs::create_dir(&d)?;
    Ok(d)
}

pub fn phrase(root: &Path, who: &str, s: Say, cats: &[Category]) -> Vec<f32> {
    match s {
        Say::Name(i) => voice(root, who, &cats[i].id, &crate::nomi::category(&cats[i].id)),
        Say::Intro => voice(root, who, "_inizio", t!("Porta l'attenzione al suono che ti indico.", "Bring your attention to the sound I name.")),
        Say::Faster => voice(root, who, "_alternanza", t!("Ora passa da un suono all'altro più in fretta.", "Now switch between sounds more quickly.")),
        Say::All => voice(root, who, "_divisa", t!("Ora ascolta tutti i suoni insieme.", "Now listen to all the sounds together.")),
        Say::End => voice(root, who, "_fine", t!("L'esercizio è finito.", "The exercise is over.")),
    }
}

/// La voce di ogni passo del piano: per una categoria con i tipi, il nome di quello che si sente.
pub fn phrases(root: &Path, who: &str, plan: &Plan, cats: &[Category]) -> Vec<Arc<Vec<f32>>> {
    let mut keys: Vec<(Say, Option<usize>)> = vec![];
    let mut done: Vec<Arc<Vec<f32>>> = vec![];
    let one = |s: &crate::att::Step| {
        let kind = s.target.and_then(|i| plan.kind(i, s.at));
        if let Some(i) = keys.iter().position(|k| *k == (s.say, kind)) {
            return done[i].clone();
        }
        let v = Arc::new(match (s.say, kind) {
            (Say::Name(i), Some(k)) => {
                let kind = &cats[i].kinds[k];
                voice(root, who, &format!("{}/{}", cats[i].id, kind.name), kind.shown())
            }
            (say, _) => phrase(root, who, say, cats),
        });
        keys.push((s.say, kind));
        done.push(v.clone());
        v
    };
    plan.steps.iter().map(one).collect()
}

pub fn seconds(s: &[f32]) -> f64 {
    s.len() as f64 / RATE as f64
}

/// Prepara tutto: torna quando ogni traccia ha già il primo pezzo, quindi si parte senza buchi.
/// `say` = una voce per ogni passo del piano.
pub fn mix(cats: &[Category], plan: &Plan, say: Vec<Arc<Vec<f32>>>, places: &[Place], s: &Settings) -> Result<(Mix, Arc<Shared>)> {
    let n = cats.len();
    let mut rng = Rng::random();
    let k = MIX_LEVEL / LEVEL / (n as f32).sqrt() * 0.76;
    let rxs: Vec<Receiver<Piece>> = cats
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (tx, rx) = sync_channel(1);
            let (c, rng) = (c.clone(), Rng::new(rng.next()));
            let (turns, end) = (plan.turns.get(i).cloned().unwrap_or_default(), plan.seconds);
            std::thread::spawn(move || if turns.is_empty() { feed(c.files, rng, tx) } else { feed_kinds(c, turns, end, rng, tx) });
            rx
        })
        .collect();
    let mut tracks: Vec<Track> = vec![];
    for ((rx, c), at) in rxs.into_iter().zip(cats).zip(places) {
        let Ok((first, _, name)) = rx.recv() else { bail!(tf!("nessun suono leggibile in «{}»", "no readable sound in “{}”", c.id)) };
        let mut t = Track::new(rx, first, Position::new(*at), k);
        t.fresh = Some(name);
        tracks.push(t);
    }
    let mut levels = vec![];
    // Con i tipi che cambiano durante la sessione non c'è un equilibrio che valga dall'inizio alla fine.
    if n > 1 && plan.turns.iter().all(|t| t.len() < 2) {
        let all: Vec<Profile> = std::thread::scope(|s| {
            let jobs: Vec<_> = tracks
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let buf = &t.buf;
                    // Un file solo (o un brano) è già quello che si sente.
                    let files = plan.turns.get(i).and_then(|t| t.first()).map(|(_, k)| &cats[i].kinds[*k].files).filter(|f| f.len() > 1);
                    s.spawn(move || files.map(|f| sample(f)).filter(|s| !s.is_empty()).map_or_else(|| Profile::new(buf), |s| Profile::new(&s)))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().expect("analisi dei suoni")).collect()
        });
        for (t, g) in tracks.iter_mut().zip(bilancio::balance(&all, &cats.iter().map(Category::role).collect::<Vec<_>>())) {
            t.shape = Some(bilancio::filter(&g));
            levels.push(10.0 * bilancio::geometric(&g).log10());
        }
    }
    let shared = Arc::new(Shared { frame: AtomicU64::new(0), paused: AtomicBool::new(false), volume: AtomicU32::new(s.volume), done: AtomicBool::new(false), played: Mutex::default(), levels });
    let cues = plan.steps.iter().zip(say).map(|(s, v)| ((s.at * RATE as f64) as u64, v)).collect();
    let targets = plan.steps.iter().map(|s| ((s.at * RATE as f64) as u64, s.target)).collect();
    let end = (plan.seconds * RATE as f64) as u64;
    let cross = (s.listen == Listen::Casse).then(|| Crosstalk::new(s.speakers as f32));
    let boost = 10f32.powf(s.boost as f32 / 20.0);
    Ok((Mix { tracks, room: Room::new(), cross, cues, cue: 0, targets, boost, pacer: None, trim: 1.0, voice: None, duck: 1.0, gate: 0.0, frame: 0, end, shared: shared.clone(), ahead: None, level: 1.0, out: vec![], at: 0 }, shared))
}

/// Suona finché esiste.
#[cfg(feature = "suona")]
pub struct Output(#[allow(dead_code)] rodio::MixerDeviceSink);

#[cfg(feature = "suona")]
pub fn play(m: Mix) -> Result<Output> {
    let mut sink = rodio::DeviceSinkBuilder::from_default_device()
        .context(t!("nessuna uscita audio", "no audio output"))?
        // Gli errori del dispositivo non si scrivono sullo schermo della dashboard.
        .with_error_callback(|_| {})
        .open_stream()
        .context(t!("uscita audio", "audio output"))?;
    sink.log_on_drop(false);
    sink.mixer().add(m);
    Ok(Output(sink))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::att::{Phase, Step};
    use crate::spazio::places;
    use glance_core::PublicKey;

    /// WAV mono a 16 bit con un tono.
    pub fn tone(p: &Path, hz: f32, secs: f32, rate: u32, amp: f32) {
        let n = (secs * rate as f32) as u32;
        let mut b = b"RIFF".to_vec();
        b.extend((36 + n * 2).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(b"\x02\0\x10\0data");
        b.extend((n * 2).to_le_bytes());
        for i in 0..n {
            b.extend((((i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * amp * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(p, b).unwrap();
    }

    fn set(listen: Listen, volume: u32, boost: u32) -> Settings {
        Settings { listen, volume, boost, ..Default::default() }
    }

    /// Il suono nominato sale dei decibel scelti, gli altri no, e torna com'era quando si passa a un altro.
    #[test]
    fn suono_indicato_piu_forte() {
        let d = tempfile::tempdir().unwrap();
        let hz = [400.0, 1000.0];
        let cats: Vec<Category> = hz.map(|hz| {
            let p = d.path().join(format!("{hz}.wav"));
            tone(&p, hz, 30.0, 48_000, 0.3);
            Category { id: format!("c{hz}"), files: vec![p], kinds: vec![] }
        }).to_vec();
        let step = |at, target| Step { at, phase: Phase::Selective, target, say: Say::All };
        let plan = Plan { steps: vec![step(4.0, Some(0)), step(7.0, Some(1)), step(10.0, None)], seconds: 15.0, turns: vec![] };
        let run = |boost| {
            let (m, _) = mix(&cats, &plan, (0..3).map(|_| Arc::default()).collect(), &[Place { az: -45.0, el: 0.0 }, Place { az: 45.0, el: 0.0 }], &set(Listen::Cuffie, 50, boost)).unwrap();
            let out: Vec<f32> = m.enumerate().filter(|(i, _)| { if i % 9600 == 0 { std::thread::sleep(Duration::from_millis(3)) } i % 2 == 0 }).map(|x| x.1).collect();
            // Ampiezza di ogni tono nei quattro momenti: nessuno, primo, secondo, nessuno.
            [2.5, 5.5, 8.5, 11.5].map(|t: f32| hz.map(|hz| {
                let w = &out[(t * RATE as f32) as usize..((t + 1.0) * RATE as f32) as usize];
                let (a, b) = w.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let p = i as f32 / RATE as f32 * hz * std::f32::consts::TAU; (a + v * p.sin(), b + v * p.cos()) });
                20.0 * f32::hypot(a, b).log10()
            }))
        };
        let (flat, up) = (run(0), run(6));
        for (k, wants) in [[0.0, 0.0], [6.0, 0.0], [0.0, 6.0], [0.0, 0.0f32]].into_iter().enumerate() {
            for (i, want) in wants.into_iter().enumerate() {
                assert!((up[k][i] - flat[k][i] - want).abs() < 0.3, "momento {k}, suono {i}: {} dB invece di {want}", up[k][i] - flat[k][i]);
            }
        }
    }

    #[test]
    fn un_colpo_non_abbassa_tutto() {
        // Scrive per metà del tempo.
        let hum = |i: usize| (i as f32 * 0.05).sin() * if (i / 24_000).is_multiple_of(2) { 0.02 } else { 0.0005 };
        let clean: Vec<f32> = (0..RATE as usize * 20).map(hum).collect();
        let mut knock = clean.clone();
        knock[RATE as usize * 3 + 100..][..4800].iter_mut().for_each(|v| *v *= 3.5);
        let k = gain(&knock, LEVEL);
        assert!((gain(&clean, LEVEL) / k - 1.0).abs() < 0.1);
        scale(&mut knock, k);
        assert!(knock.iter().all(|v| v.abs() <= 0.8));
        // Un cane che abbaia ogni tanto nel silenzio resta com'era.
        let bark: Vec<f32> = (0..RATE as usize * 20).map(|i| if i < 9600 { hum(i) * 10.0 } else { hum(i) * 0.01 }).collect();
        assert!(gain(&bark, LEVEL) < 0.6);
    }

    #[test]
    fn passaggi_piano() {
        // 10 s forte, 10 s venti decibel più piano: dopo, la differenza è di circa 10.
        let mut s: Vec<f32> = (0..RATE as usize * 20).map(|i| (i as f32 * 0.05).sin() * if i < RATE as usize * 10 { 0.085 } else { 0.0085 }).collect();
        let (a, b) = s.split_at_mut(RATE as usize * 12);
        let mut last = None;
        even(a, &mut last);
        even(b, &mut last);
        let sec = |a: usize, b: usize| 20.0 * rms(&s[a * RATE as usize..b * RATE as usize]).log10();
        let gap = sec(4, 8) - sec(15, 19);
        assert!((7.0..11.0).contains(&gap), "{gap} dB");
        // A 10 s il salto è del brano finto.
        let jump = s[RATE as usize * 10 + 9..].windows(2).chain(s[..RATE as usize * 10 - 9].windows(2)).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.006, "senza scatti: {jump}");
    }

    /// Il diario di una sessione interrotta: impostazioni, suoni, cronologia e file davvero sentiti, riletti dal vault.
    #[test]
    fn diario_della_sessione() {
        let d = tempfile::tempdir().unwrap();
        let vault = glance_core::Vault::new(d.path().join("glance"));
        let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
        (kdf.m_kib, kdf.t) = (1024, 1);
        let pk = vault.create_with("pw", kdf).unwrap();
        let kinds = ["a", "b"].map(|n| {
            let p = d.path().join(format!("{n}.wav"));
            tone(&p, 500.0, 6.0, 8_000, 0.3);
            crate::att::Kind { name: n.into(), english: String::new(), files: vec![p] }
        });
        let cats = [Category { id: "cani".into(), files: vec![], kinds: kinds.to_vec() }, Category { id: "x".into(), files: kinds[1].files.clone(), kinds: vec![] }];
        let step = |at, i| Step { at, phase: Phase::Selective, target: Some(i), say: Say::Name(i) };
        let plan = Plan { steps: vec![step(2.0, 0), step(9.0, 1), step(30.0, 0)], seconds: 40.0, turns: vec![vec![(0.0, 1)], vec![]] };
        let s = set(Listen::Cuffie, 70, 3);
        let at = [Place { az: -45.0, el: -25.0 }, Place { az: 45.0, el: 0.0 }];
        let (mut m, shared) = mix(&cats, &plan, (0..3).map(|_| Arc::default()).collect(), &at, &s).unwrap();
        let sink = |key: String| crate::registro::Sink { root: vault.root.clone(), device: "pc-a".into(), public_key: key };
        let log = |key| crate::registro::Log::new(&plan, &cats, &at, &s, false, shared.clone(), Some(sink(key)));
        let mut l = log(pk.to_hex());
        m.by_ref().take(RATE as usize * 2 * 4).for_each(drop);
        assert!(!log(pk.to_hex()).close().unwrap(), "4 secondi: un avvio per sbaglio");
        l.note("volume", Some(80));
        for _ in 0..90 {
            m.by_ref().take(RATE as usize / 5).for_each(drop);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(log(PublicKey([7; 32]).to_hex()).close().is_err(), "mai con la chiave di un altro vault");
        l.tick().unwrap();
        assert!(l.close().unwrap());
        drop(l);
        let all = glance_data::att::load(&vault, &vault.unlock("pw").unwrap()).unwrap();
        assert_eq!(all.len(), 1);
        let r = &all[0];
        assert_eq!((r.end.as_str(), r.planned_s, r.steps.len()), ("stopped", 40.0, 2), "solo quello che si è sentito");
        assert!((r.seconds - 13.0).abs() < 0.2, "{}", r.seconds);
        assert_eq!((&r.settings["volume"], &r.settings["boost"], &r.settings["sounds"]), (&70.into(), &3.into(), &14.into()));
        assert_eq!((r.sounds[0].category.as_str(), r.sounds[0].az, r.sounds[0].el, &r.sounds[0].kinds), ("cani", -45.0, -25.0, &vec![(0.0, "b".to_string())]));
        assert_eq!((&r.sounds[0].files, &r.sounds[0].played), (&vec!["b.wav".to_string()], &vec![(0.0, 0)]));
        assert_eq!(r.sounds[1].files, ["b.wav"]);
        assert_eq!((r.events[0].what.as_str(), r.events[0].value, r.events[0].at), ("volume", Some(80.0), 4.0));
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn lettura_e_volume() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.wav"), d.path().join("b.wav"));
        tone(&a, 440.0, 2.0, 22_050, 0.9);
        tone(&b, 440.0, 2.0, 48_000, 0.01);
        for p in [&a, &b] {
            let s = Reader::open(p).unwrap().read(LONG);
            assert!((seconds(&s) - 2.0).abs() < 0.01, "durata giusta anche ricampionando: {}", seconds(&s));
            let k = gain(&s, LEVEL);
            assert!((rms(&s) * k - LEVEL).abs() < 0.005, "forti e deboli allo stesso volume");
        }
        assert_eq!(gain(&vec![0.0; 9600], LEVEL), 0.0);
    }

    #[test]
    fn mixer_completo() {
        let d = tempfile::tempdir().unwrap();
        let cats: Vec<Category> = (0..14)
            .map(|i| {
                let p = d.path().join(format!("{i}.wav"));
                tone(&p, 200.0 + 90.0 * i as f32, 1.5, 44_100, 0.3);
                Category { id: format!("c{i}"), files: vec![p], kinds: vec![] }
            })
            .collect();
        let step = |at, say| Step { at, phase: Phase::Selective, target: None, say };
        let plan = Plan { steps: vec![step(4.0, Say::Name(0)), step(6.0, Say::Name(1))], seconds: 12.0, turns: vec![] };
        let v = Arc::new(vec![0.0; RATE as usize]); // voce muta: si vede solo l'abbassamento
        let (m, shared) = mix(&cats, &plan, vec![v.clone(), v], &places(&[None; 14], &[(0.0, 0.0); 14], Listen::Casse, &mut Rng::new(5)), &set(Listen::Casse, 100, 0)).unwrap();
        // Dal vivo i thread sono avanti di 20 s; qui si va più veloci del tempo reale, quindi si aspettano.
        let mut out = vec![];
        for (i, s) in m.enumerate() {
            if i % 9600 == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            out.push(s);
        }
        assert!(shared.done());
        assert_eq!(out.len(), 12 * RATE as usize * 2);
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        let sec = |a: f32, b: f32| rms(&out[(a * RATE as f32) as usize * 2..(b * RATE as f32) as usize * 2]);
        assert!((0.08..0.35).contains(&sec(2.5, 4.0)), "volume d'insieme {}", sec(2.5, 4.0));
        assert!(sec(4.3, 4.9) < sec(2.5, 4.0) * 0.6, "si abbassa mentre parla la voce");
        assert!(sec(8.0, 10.0) > sec(4.3, 4.9) * 1.6, "e torna su");
        assert!(sec(0.0, 0.1) < 0.02 && sec(11.9, 12.0) < 0.02, "entrata e uscita dolci");
    }

    #[test]
    fn ogni_tipo_nel_suo_turno() {
        let d = tempfile::tempdir().unwrap();
        // Tre toni diversi, uno molto corto (si ripete) e un tipo che non si legge.
        let kinds = [("a", 300.0, 0.4), ("b", 900.0, 5.0), ("c", 2700.0, 1.0)].map(|(n, hz, secs)| {
            let p = d.path().join(format!("{n}.wav"));
            tone(&p, hz, secs, 16_000, 0.3);
            crate::att::Kind { name: n.into(), english: String::new(), files: vec![p] }
        });
        let c = Category { id: "x".into(), files: vec![], kinds: kinds.to_vec() };
        let plan = Plan { steps: vec![], seconds: 12.0, turns: vec![vec![(0.0, 1), (3.0, 0), (6.5, 2)]] };
        let (m, _) = mix(&[c], &plan, vec![], &[Place { az: 0.0, el: 0.0 }], &set(Listen::Cuffie, 70, 0)).unwrap();
        let mut out = vec![];
        for (i, v) in m.enumerate() {
            if i % 9600 == 0 {
                std::thread::sleep(Duration::from_millis(3));
            }
            if i % 2 == 0 {
                out.push(v);
            }
        }
        // Quale dei tre toni domina in ogni finestra di 0,3 s.
        let power = |w: &[f32], hz: f32| {
            let (mut a, mut b) = (0.0, 0.0);
            for (i, v) in w.iter().enumerate() {
                let p = i as f32 * hz / RATE as f32 * std::f32::consts::TAU;
                a += v * p.sin();
                b += v * p.cos();
            }
            a * a + b * b
        };
        let at = |t: f32| {
            let w = &out[(t * RATE as f32) as usize..((t + 0.3) * RATE as f32) as usize];
            [300.0, 900.0, 2700.0].iter().enumerate().max_by(|x, y| power(w, *x.1).total_cmp(&power(w, *y.1))).unwrap().0
        };
        for (t, want) in [(0.5, 1), (2.6, 1), (3.05, 0), (4.5, 0), (6.1, 0), (6.55, 2), (9.0, 2)] {
            assert_eq!(at(t), want, "a {t} s");
        }
    }

    #[test]
    fn brano_lungo_per_intero() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("brano.wav");
        tone(&p, 440.0, LONG as f32 + 15.0, 8_000, 0.3);
        let c = Category { id: "x".into(), files: vec![], kinds: vec![crate::att::Kind { name: "a".into(), english: String::new(), files: vec![p] }] };
        let (tx, rx) = std::sync::mpsc::sync_channel(100);
        feed_kinds(c, vec![(0.0, 0)], 100.0, Rng::new(3), tx);
        let (mut next, mut all) = (0, vec![]);
        for (s, at, _) in rx {
            assert_eq!(at, Some(next), "pezzi di seguito");
            next += s.len() as u64;
            all.extend(s);
        }
        assert_eq!(next, 100 * RATE as u64);
        let quiet = |t: f64| all[(t * RATE as f64) as usize..][..480].iter().all(|v| *v == 0.0);
        assert!(!quiet(61.0) && !quiet(74.0), "oltre il minuto continua");
        assert!(quiet(75.05), "poi una pausa");
        assert!(!quiet(76.0), "e ricomincia");
    }

    #[test]
    fn pausa_e_file_rotti() {
        let d = tempfile::tempdir().unwrap();
        let (ok, bad) = (d.path().join("ok.wav"), d.path().join("bad.ogg"));
        tone(&ok, 300.0, 1.0, 48_000, 0.5);
        std::fs::write(&bad, b"non sono audio").unwrap();
        let plan = Plan { steps: vec![], seconds: 5.0, turns: vec![] };
        let front = [Place { az: 0.0, el: 0.0 }];
        let broken = Category { id: "rotta".into(), files: vec![bad.clone()], kinds: vec![] };
        assert!(mix(&[broken], &plan, vec![], &front, &set(Listen::Cuffie, 70, 0)).is_err());
        // Un file rotto in mezzo si salta.
        let c = Category { id: "mista".into(), files: vec![bad, ok], kinds: vec![] };
        let (mut m, shared) = mix(&[c], &plan, vec![], &front, &set(Listen::Cuffie, 70, 0)).unwrap();
        m.by_ref().take(RATE as usize * 4).for_each(drop);
        let t = shared.seconds();
        assert!((t - 2.0).abs() < 0.02);
        shared.paused.store(true, Relaxed);
        m.by_ref().take(RATE as usize * 4).for_each(drop);
        assert!(shared.seconds() - t < 0.1, "in pausa il tempo si ferma");
        assert!(rms(&m.by_ref().take(2000).collect::<Vec<_>>()) == 0.0);
        shared.paused.store(false, Relaxed);
        m.by_ref().take(RATE as usize).for_each(drop);
        assert!(shared.seconds() > t + 0.4);
    }

    /// Ogni suono da solo alle due orecchie, per 20 s, bilanciato e no: f32, a blocchi (sinistro, destro) × 2.
    fn stems(mut m: Mix, plan: &Plan, cats: &[Category], at: &[Place], dir: &Path) {
        let mut out = vec![vec![]; m.tracks.len()];
        let mut flat: Vec<Track> = m.tracks.iter().zip(at).map(|(t, p)| Track::new(sync_channel(1).1, vec![], Position::new(*p), t.gain)).collect();
        for b in 0..20 * RATE as u64 / BLOCK as u64 {
            for ((t, f), o) in m.tracks.iter_mut().zip(&mut flat).zip(&mut out) {
                let (mut l, mut r, mut room) = ([0.0; BLOCK], [0.0; BLOCK], [0.0; BLOCK]);
                t.render(b * BLOCK as u64, 1.0, &mut l, &mut r, &mut room);
                o.extend(l.iter().chain(&r).copied());
                (f.buf, f.pos) = (t.raw[bilancio::TAPS..].to_vec(), 0);
                (l, r) = ([0.0; BLOCK], [0.0; BLOCK]);
                f.render(b * BLOCK as u64, 1.0, &mut l, &mut r, &mut room);
                o.extend(l.iter().chain(&r).copied());
            }
            if b % 200 == 0 {
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        for (i, o) in out.iter().enumerate() {
            let kind = plan.kind(i, 0.0).map_or(String::new(), |k| cats[i].kinds[k].name.clone());
            std::fs::write(dir.join(format!("{}~{kind}.f32", cats[i].id)), o.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }

    /// Prova con i suoni veri: scrive una sessione corta in un WAV e il suo piano accanto.
    /// `GLANCE_SUONI_DIR=/percorso/suoni GLANCE_WAV=/percorso/x.wav cargo test --release -p glance-tui -- --ignored sessione_vera`
    #[test]
    #[ignore = "serve la cartella dei suoni"]
    fn sessione_vera() {
        let out = std::env::var("GLANCE_WAV").unwrap();
        let root = PathBuf::from(std::env::var("GLANCE_SUONI_DIR").unwrap());
        let (all, mut rng) = (crate::att::categories(&root), Rng::random());
        let sounds = std::env::var("GLANCE_SUONI").ok().and_then(|n| n.parse().ok()).unwrap_or(14);
        let s = crate::att::Settings { minutes: 3, sounds, ..Default::default() };
        let mut cats: Vec<Category> = s.choose(&all, &mut rng).into_iter().map(|i| all[i].clone()).collect();
        // Rifà una sessione del diario: GLANCE_TIPI="rane/Rospo comune@29;Huberman@-10".
        let mut s = s;
        if let Ok(list) = std::env::var("GLANCE_TIPI") {
            cats = list.split(';').map(|x| {
                let (name, az) = x.split_once('@').unwrap();
                let (id, kind) = name.split_once('/').unwrap_or((name, ""));
                let mut c = all.iter().find(|c| c.id == id).unwrap().clone();
                c.kinds.retain(|k| k.name == kind);
                match az.parse() {
                    Ok(az) => { s.spots.insert(id.into(), [az, 0.0]); }
                    Err(_) => { s.spots.remove(id); }
                }
                c
            }).collect();
        }
        let get = |x| phrase(&root, "heart", x, &cats);
        let mut plan = crate::att::plan(&s, cats.len(), |x| seconds(&get(x)), &mut rng);
        // …con i suoi annunci: GLANCE_PASSI="2:3;22:5;82:faster;84:0;135:end" (secondo e suono, contando da 0).
        if let Ok(list) = std::env::var("GLANCE_PASSI") {
            glance_core::lang::set_here(false);
            let mut phase = Phase::Selective;
            plan.steps.clear();
            for x in list.split(';') {
                let (at, what) = x.split_once(':').unwrap();
                let at: f64 = at.parse().unwrap();
                if what == "end" {
                    plan.seconds = at;
                    break;
                }
                let target: Option<usize> = what.parse().ok();
                if target.is_none() {
                    phase = Phase::Switching;
                }
                plan.steps.push(Step { at, phase, target, say: target.map_or(Say::Faster, Say::Name) });
            }
        }
        // Solo certi file delle categorie senza tipi (podcast, voci): GLANCE_FILE="453780452e0,lanno3000_03".
        if let Ok(list) = std::env::var("GLANCE_FILE") {
            for c in cats.iter_mut().filter(|c| c.kinds.is_empty()) {
                c.files.retain(|f| list.split(',').any(|n| f.to_string_lossy().contains(n)));
            }
        }
        plan.draw_kinds(&cats, s.vary, &mut rng);
        let say = phrases(&root, "heart", &plan, &cats);
        let heights: Vec<_> = cats.iter().enumerate().map(|(i, c)| crate::altezze::range(&c.id, plan.kind(i, 0.0).map_or("", |k| &c.kinds[k].name))).collect();
        let at = places(&cats.iter().map(|c| s.place(c)).collect::<Vec<_>>(), &heights, s.listen, &mut rng);
        let t = std::time::Instant::now();
        let (m, shared) = mix(&cats, &plan, say, &at, &s).unwrap();
        for (i, c) in cats.iter().enumerate() {
            println!("{} {:?} {:+.1} dB {:?}", c.id, at[i], shared.levels[i], c.files.iter().take(2).filter(|_| c.kinds.is_empty()).map(|f| file_name(f)).collect::<Vec<_>>());
        }
        println!("pronta in {:?}", t.elapsed());
        if let Ok(dir) = std::env::var("GLANCE_PEZZI") {
            return stems(m, &plan, &cats, &at, Path::new(&dir));
        }
        let mut b: Vec<u8> = vec![];
        for (i, v) in m.enumerate() {
            if i % 96_000 == 0 {
                std::thread::sleep(Duration::from_millis(60)); // i thread di lettura restano avanti
            }
            b.extend(((v * 32767.0) as i16).to_le_bytes());
        }
        let mut w = b"RIFF".to_vec();
        w.extend((36 + b.len() as u32).to_le_bytes());
        w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        w.extend(RATE.to_le_bytes());
        w.extend((RATE * 4).to_le_bytes());
        w.extend(b"\x04\0\x10\0data");
        w.extend((b.len() as u32).to_le_bytes());
        w.extend(b);
        std::fs::write(&out, w).unwrap();
        let text: String = plan.steps.iter().map(|p| format!("{:.1} {:?} {}\n", p.at, p.phase, p.target.map_or(format!("{:?}", p.say), |i| plan.kind(i, p.at).map_or(cats[i].id.clone(), |k| format!("{}/{}", cats[i].id, cats[i].kinds[k].name))))).collect();
        std::fs::write(format!("{out}.txt"), text).unwrap();
    }

    #[test]
    fn voce_scelta_o_quella_di_prima() {
        let d = tempfile::tempdir().unwrap();
        let wav = |p: &str, secs: usize| {
            let f = d.path().join("_voce").join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let n = secs * 48_000;
            let mut b = Vec::from(*b"RIFF");
            b.extend((36 + n as u32 * 2).to_le_bytes());
            b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
            b.extend(48_000u32.to_le_bytes());
            b.extend(96_000u32.to_le_bytes());
            b.extend(b"\x02\0\x10\0data");
            b.extend((n as u32 * 2).to_le_bytes());
            b.extend((0..n).flat_map(|i| (((i as f32 * 0.05).sin() * 9000.0) as i16).to_le_bytes()));
            std::fs::write(f, b).unwrap();
        };
        // Il formato si riconosce dal contenuto, non dal nome.
        wav("_bella/it/x.ogg", 2);
        wav("x.wav", 1);
        let secs = |who| glance_core::lang::with(false, || seconds(&voice(d.path(), who, "x", "x")).round());
        assert_eq!((secs("bella"), secs("heart"), secs("sconosciuta")), (2.0, 1.0, 1.0));
    }
}
