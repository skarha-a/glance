//! Attention training (ATT di A. Wells): categorie di suoni, scelta di quali usare e sequenza a caso dei
//! comandi della voce. Tre parti, 5:5:2 del tempo: selettiva (un suono alla volta, a lungo), alternanza
//! (cambi rapidi), divisa (tutti insieme). Qui niente audio: solo il piano, così si può provare.

use glance_core::t;
use serde::{Deserialize, Serialize};
use crate::bilancio::Role;
use crate::spazio::{Listen, Place};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Una cartella di `suoni/`: il nome della cartella è anche quello detto dalla voce.
#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub id: String,
    /// File sciolti: la categoria si chiama sempre allo stesso modo.
    pub files: Vec<PathBuf>,
    /// Sottocartelle (razze, specie), dalla più comune: allora la voce dice il tipo, non la categoria.
    pub kinds: Vec<Kind>,
}

impl Category {
    /// Podcast (li scarica `podcast.py`, che lascia il suo elenco) e letture vanno capiti, i brani seguiti.
    pub fn role(&self) -> Role {
        let podcast = || self.files.first().and_then(|f| f.parent()).is_some_and(|d| d.join("_elenco.tsv").exists());
        match self.id.as_str() {
            "pianoforte" | "chitarra" => Role::Music,
            id if id.starts_with("voce-") || podcast() => Role::Voice,
            _ => Role::Sound,
        }
    }

    /// Altezze in cui la si può mettere sulla mappa.
    pub fn heights(&self) -> (f32, f32) {
        crate::altezze::span(&self.id, self.kinds.iter().map(|k| k.name.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    /// Nome della cartella, in italiano; quello inglese viene da `_english.tsv` (vuoto se manca).
    pub name: String,
    pub english: String,
    pub files: Vec<PathBuf>,
}

impl Kind {
    pub fn shown(&self) -> &str {
        if glance_core::lang::en() && !self.english.is_empty() { &self.english } else { &self.name }
    }
}

pub fn label(id: &str) -> String {
    let s = id.replace(['-', '_'], " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Cartella dei suoni: `suoni/` accanto al vault (così Syncthing la porta anche sul telefono); se lì non c'è,
/// `$XDG_DATA_HOME/glance/suoni`. Come in `packaging/suoni.py`.
pub fn sounds_dir(vault: &Path) -> Option<PathBuf> {
    let shared = vault.join("suoni");
    if shared.is_dir() {
        return Some(shared);
    }
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
    };
    Some(base.join("glance/suoni"))
}

/// Le categorie con almeno un file audio, in ordine alfabetico; `_…` non sono categorie. `_ordine.txt` elenca
/// i tipi dal più comune; quelli che non nomina vengono dopo. Le cartelle si leggono in parallelo: sul telefono sono lente.
pub fn categories(root: &Path) -> Vec<Category> {
    let list = |p: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    let name = |p: &Path| p.file_name().and_then(|n| n.to_str()).filter(|n| !n.starts_with(['_', '.'])).map(String::from);
    let audio = |p: &PathBuf| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["ogg", "mp3", "flac", "wav", "m4a"].contains(&e.to_lowercase().as_str()));
    list(root)
        .into_iter()
        .filter_map(|d| {
            let id = name(&d)?;
            let (dirs, files): (Vec<_>, Vec<_>) = list(&d).into_iter().partition(|p| !audio(p) && p.is_dir());
            let mut files: Vec<PathBuf> = files.into_iter().filter(audio).collect();
            let mut kinds: Vec<Kind> = crate::audio::par(&dirs, |p| Some(Kind { name: name(p)?, english: String::new(), files: list(p).into_iter().filter(audio).collect() })).into_iter().flatten().filter(|k| !k.files.is_empty()).collect();
            if !kinds.is_empty() {
                let order = std::fs::read_to_string(d.join("_ordine.txt")).unwrap_or_default();
                let rank: std::collections::HashMap<&str, usize> = order.lines().enumerate().map(|(i, l)| (l.trim(), i)).collect();
                let table = std::fs::read_to_string(d.join("_english.tsv")).unwrap_or_default();
                let english: std::collections::HashMap<&str, &str> = table.lines().filter_map(|l| l.split_once('\t')).collect();
                for k in &mut kinds {
                    k.english = english.get(k.name.as_str()).unwrap_or(&"").to_string();
                }
                kinds.sort_by_key(|k| rank.get(k.name.as_str()).copied().unwrap_or(usize::MAX));
                if !files.is_empty() {
                    kinds.push(Kind { name: label(&id), english: crate::nomi::category(&id), files: std::mem::take(&mut files) });
                }
            }
            (!files.is_empty() || !kinds.is_empty()).then_some(Category { id, files, kinds })
        })
        .collect()
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub sounds: usize,
    /// Secondi per suono nella parte selettiva e, in media, in quella alternata.
    pub hold: u32,
    pub switch: u32,
    pub minutes: u32,
    /// Volume, 0–100.
    pub volume: u32,
    /// Categorie sempre presenti e mai usate; le altre si estraggono a caso.
    pub always: Vec<String>,
    pub never: Vec<String>,
    pub listen: Listen,
    /// Gradi di ogni cassa rispetto a davanti (0 = dritto davanti, 90 = di lato).
    pub speakers: u32,
    /// La voce spiega l'esercizio prima di cominciare.
    pub intro: bool,
    /// Razze e specie cambiano durante la sessione; se no una sola per sessione.
    pub vary: bool,
    /// Decibel in più al suono nominato dalla voce, finché lo si segue (0 = resta com'è, come nel video).
    pub boost: u32,
    /// Lingua della voce e dei nomi durante l'esercizio: "it", "en" o vuota (quella dell'interfaccia).
    pub voice: String,
    /// Chi parla: una di [`crate::audio::SPEAKERS`].
    pub speaker: String,
    /// Posti fissati sulla mappa: gradi di lato e d'altezza. Le altre categorie vanno a caso.
    pub spots: BTreeMap<String, [f64; 2]>,
    /// Com'erano prima (metri a destra e davanti): letti una volta e tradotti in `spots`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, [f64; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { sounds: 14, hold: 20, switch: 5, minutes: 12, volume: 100, always: vec![], never: vec![], listen: Listen::Casse, speakers: 40, intro: false, vary: false, boost: 0, voice: String::new(), speaker: crate::audio::SPEAKERS[0].into(), spots: BTreeMap::new(), places: BTreeMap::new() }
    }
}

/// Livelli pronti: suoni, secondi della parte selettiva e di quella alternata.
pub const LEVELS: [(usize, u32, u32); 5] =
    [(4, 20, 10), (7, 20, 5), (14, 20, 5), (14, 15, 4), (14, 10, 3)];
pub fn level_name(i: usize) -> &'static str {
    [t!("facile", "easy"), t!("medio", "medium"), t!("difficile", "hard"), t!("molto difficile", "very hard"), t!("estremo", "extreme")][i]
}
pub const MAX_SOUNDS: usize = 20;
pub const MAX_BOOST: u32 = 12;

/// Categorie che nella stessa sessione non si distinguono: versi acuti e continui, sulle stesse frequenze.
const ALIKE: [[&str; 2]; 1] = [["grilli", "cicale"]];

impl Settings {
    pub fn level(&self) -> Option<usize> {
        LEVELS.iter().position(|l| (l.0, l.1, l.2) == (self.sounds, self.hold, self.switch))
    }

    /// Valori letti da un file scritto a mano: dentro i limiti.
    pub fn clamp(&mut self) {
        self.sounds = self.sounds.clamp(2, MAX_SOUNDS);
        self.hold = self.hold.clamp(5, 60);
        self.switch = self.switch.clamp(2, 20);
        self.minutes = self.minutes.clamp(3, 60);
        self.volume = self.volume.min(100);
        self.speakers = self.speakers.clamp(10, 70);
        self.boost = self.boost.min(MAX_BOOST);
        self.speaker = crate::audio::speaker(&self.speaker).into();
        for (id, [x, y]) in std::mem::take(&mut self.places) {
            self.spots.entry(id).or_insert([x.atan2(y).to_degrees().round(), 0.0]);
        }
    }

    /// La voce parla inglese?
    pub fn english(&self) -> bool {
        match self.voice.as_str() {
            "it" => false,
            "en" => true,
            _ => glance_core::lang::en(),
        }
    }

    /// Posto fissato di una categoria, a un'altezza possibile.
    pub fn place(&self, c: &Category) -> Option<Place> {
        let (low, high) = c.heights();
        self.spots.get(&c.id).filter(|p| p[0].is_finite() && p[1].is_finite()).map(|p| Place { az: p[0] as f32, el: (p[1] as f32).clamp(low, high) }.fit(self.listen))
    }

    /// Quali categorie (indici) entrano in questa sessione, in ordine casuale.
    pub fn choose(&self, cats: &[Category], rng: &mut Rng) -> Vec<usize> {
        let mut fixed: Vec<usize> = (0..cats.len()).filter(|i| self.always.contains(&cats[*i].id)).collect();
        let mut free: Vec<usize> = (0..cats.len()).filter(|i| !self.always.contains(&cats[*i].id) && !self.never.contains(&cats[*i].id)).collect();
        rng.shuffle(&mut fixed);
        rng.shuffle(&mut free);
        fixed.extend(free);
        // Di due categorie che si confondono entra solo la prima estratta, a meno che non siano volute tutte e due.
        let mut seen: Vec<&str> = vec![];
        fixed.retain(|i| {
            let id = cats[*i].id.as_str();
            let twin = ALIKE.iter().any(|a| a.contains(&id) && a.iter().any(|b| *b != id && seen.contains(b)));
            seen.push(id);
            !twin || self.always.contains(&cats[*i].id)
        });
        fixed.truncate(self.sounds);
        rng.shuffle(&mut fixed);
        fixed
    }
}

/// xorshift64*: per estrarre suoni basta e avanza.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn random() -> Self {
        let mut b = [0u8; 8];
        // Senza casualità del sistema resta comunque l'ora.
        if glance_core::crypto::fill_random(&mut b).is_err() {
            b = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64).to_le_bytes();
        }
        Self::new(u64::from_le_bytes(b))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// In [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n.saturating_sub(1))
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Selective,
    Switching,
    Divided,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    /// Nome del suono (posizione fra quelli della sessione).
    Name(usize),
    Intro,
    Faster,
    All,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    /// Secondi dall'inizio.
    pub at: f64,
    pub phase: Phase,
    /// Suono da seguire (`None` = nessuno in particolare).
    pub target: Option<usize>,
    pub say: Say,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub seconds: f64,
    /// Per ogni suono, da quando (secondi) e quale tipo; vuoto se la categoria non ne ha.
    pub turns: Vec<Vec<(f64, usize)>>,
}

impl Plan {
    /// Tipo che si sente al secondo `t`.
    pub fn kind(&self, sound: usize, t: f64) -> Option<usize> {
        let v = self.turns.get(sound)?;
        v.iter().rev().find(|(at, _)| *at <= t + 1e-6).or(v.first()).map(|x| x.1)
    }

    /// Estrae i tipi: uno per tutta la sessione o, con `vary`, uno nuovo quando l'attenzione va altrove (quello
    /// che la voce nomina resta finché lo si segue) e poi ogni mezzo minuto circa.
    pub fn draw_kinds(&mut self, cats: &[Category], vary: bool, rng: &mut Rng) {
        const EVERY: f64 = 30.0;
        self.turns = (0..cats.len())
            .map(|i| {
                let n = cats[i].kinds.len();
                if n == 0 {
                    return vec![];
                }
                let mut times = vec![0.0];
                let mut free = 0.0;
                let fill = |times: &mut Vec<f64>, from: f64, to: f64| {
                    let k = ((to - from) / EVERY) as usize;
                    times.extend((1..k).map(|j| from + (to - from) * j as f64 / k as f64));
                };
                for (j, s) in self.steps.iter().enumerate().filter(|(_, s)| vary && s.target == Some(i)) {
                    fill(&mut times, free, s.at);
                    free = self.steps.get(j + 1).map_or(self.seconds, |x| x.at);
                    if free < self.seconds {
                        times.push(free);
                    }
                }
                if vary {
                    fill(&mut times, free, self.seconds);
                }
                let mut left: Vec<usize> = vec![];
                times
                    .into_iter()
                    .map(|t| {
                        if left.is_empty() {
                            left = (0..n).collect();
                        }
                        // Più spesso i comuni (i primi), ma prima o poi tutti; nessuno due volte finché ce n'è.
                        let w = |k: usize| 1.0 / (k as f64 + 20.0);
                        let mut r = rng.unit() * left.iter().map(|k| w(*k)).sum::<f64>();
                        let at = left.iter().position(|k| { r -= w(*k); r < 0.0 }).unwrap_or(left.len() - 1);
                        (t, left.remove(at))
                    })
                    .collect()
            })
            .collect();
    }
}

/// Piano per `n` suoni. `len` = durata in secondi delle frasi della voce.
pub fn plan(s: &Settings, n: usize, len: impl Fn(Say) -> f64, rng: &mut Rng) -> Plan {
    let total = s.minutes as f64 * 60.0;
    let (selective, switching, divided) = (total * 5.0 / 12.0, total * 5.0 / 12.0, total * 2.0 / 12.0);
    let mut steps = vec![];
    // Prima si sentono i suoni da soli, poi la voce.
    let mut t = 2.0;
    let mut recent: Vec<usize> = vec![];
    for (phase, intro, part, every) in [(Phase::Selective, Say::Intro, selective, s.hold), (Phase::Switching, Say::Faster, switching, s.switch)] {
        if intro != Say::Intro || s.intro {
            steps.push(Step { at: t, phase, target: None, say: intro });
            t += len(intro) + 1.0;
        }
        let mut count = vec![0u32; n];
        let turns = ((part / every as f64).round() as usize).max(1);
        // Nell'alternanza non si sa quando arriva il prossimo cambio: mai prima che la voce abbia finito.
        let name = (0..n).map(|i| len(Say::Name(i))).fold(0.0, f64::max) + 0.2;
        for gap in if phase == Phase::Switching { gaps(turns, every as f64, name, rng) } else { vec![every as f64; turns] } {
            let i = draw(&count, &recent, rng);
            count[i] += 1;
            recent.insert(0, i);
            recent.truncate(2);
            steps.push(Step { at: t, phase, target: Some(i), say: Say::Name(i) });
            t += gap;
        }
    }
    steps.push(Step { at: t, phase: Phase::Divided, target: None, say: Say::All });
    t += len(Say::All) + divided;
    steps.push(Step { at: t, phase: Phase::Divided, target: None, say: Say::End });
    Plan { steps, seconds: t + len(Say::End) + 2.0, turns: vec![] }
}

/// `n` attese a caso di media `mean`: per lo più brevi, ogni tanto lunghe (fino a 2–3 volte la media).
fn gaps(n: usize, mean: f64, least: f64, rng: &mut Rng) -> Vec<f64> {
    let least = least.min(mean * 0.8);
    let w: Vec<f64> = (0..n).map(|_| rng.unit().powf(1.5)).collect();
    let k = (mean - least) * n as f64 / w.iter().sum::<f64>().max(1e-9);
    w.iter().map(|w| least + w * k).collect()
}

/// Il prossimo suono: mai gli ultimi due (se ce ne sono abbastanza), più probabile chi è uscito meno. Così
/// tornano tutti ma l'ordine non si può prevedere, neanche verso la fine di un giro.
fn draw(count: &[u32], recent: &[usize], rng: &mut Rng) -> usize {
    let skip = recent.len().min(if count.len() > 3 { 2 } else { count.len().saturating_sub(1) });
    let least = count.iter().min().copied().unwrap_or(0);
    let weight = |i: usize| if recent[..skip].contains(&i) { 0.0 } else { 1.0 / (1.0 + 3.0 * (count[i] - least) as f64).powi(2) };
    let mut r = rng.unit() * (0..count.len()).map(weight).sum::<f64>();
    let mut last = 0;
    for i in 0..count.len() {
        let w = weight(i);
        if w > 0.0 {
            last = i;
            if r < w {
                break;
            }
            r -= w;
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(p: &Plan, phase: Phase) -> Vec<usize> {
        p.steps.iter().filter(|s| s.phase == phase).filter_map(|s| s.target).collect()
    }

    #[test]
    fn piano_come_il_video() {
        let s = Settings::default();
        for seed in 1..200 {
            let p = plan(&s, 14, |_| 2.0, &mut Rng::new(seed));
            let (a, b) = (names(&p, Phase::Selective), names(&p, Phase::Switching));
            assert_eq!((a.len(), b.len()), (15, 60), "5 min a 20 s, 5 min a 5 s");
            assert!(b.windows(3).all(|w| w[0] != w[1] && w[0] != w[2]), "mai uguale agli ultimi due");
            for i in 0..14 {
                let n = b.iter().filter(|x| **x == i).count();
                assert!((2..=7).contains(&n), "suono {i} detto {n} volte");
            }
            assert!(p.steps.windows(2).all(|w| w[0].at < w[1].at));
            assert!((720.0..750.0).contains(&p.seconds));
        }
        // Alternanza: tempi imprevedibili, ma la parte dura quanto deve e la voce finisce sempre.
        for every in [3, 5, 10] {
            let p = plan(&Settings { switch: every, ..s.clone() }, 14, |_| 1.4, &mut Rng::new(77));
            let at: Vec<f64> = p.steps.iter().filter(|s| s.phase == Phase::Switching && s.target.is_some()).map(|s| s.at).collect();
            let g: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
            let (min, max) = (g.iter().copied().fold(99.0, f64::min), g.iter().copied().fold(0.0, f64::max));
            assert!(min >= 1.5 && min < every as f64 * 0.85 && max > every as f64 * 1.3 && max < every as f64 * 3.0, "{every}: {min}–{max}");
            assert!((g.iter().sum::<f64>() - 300.0).abs() < every as f64 * 3.0);
        }
        let same = |x, y| plan(&s, 14, |_| 2.0, &mut Rng::new(x)) == plan(&s, 14, |_| 2.0, &mut Rng::new(y));
        assert!(!same(3, 5), "sessioni diverse");
        // Senza spiegazione la prima cosa detta è già un suono.
        let first = |intro| plan(&Settings { intro, ..s.clone() }, 14, |_| 2.0, &mut Rng::new(4)).steps[0].say;
        assert!(matches!(first(false), Say::Name(_)) && first(true) == Say::Intro);
        // Con due suoni si può solo alternare.
        assert!(names(&plan(&s, 2, |_| 1.0, &mut Rng::new(9)), Phase::Switching).windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn tipi_nelle_sottocartelle() {
        let d = tempfile::tempdir().unwrap();
        for f in ["cani/Beagle/1.ogg", "cani/Shiba inu/2.ogg", "cani/Alano/5.ogg", "cani/3.ogg", "treno/4.ogg", "treno/note.txt", "vuota/x/y.txt"] {
            std::fs::create_dir_all(d.path().join(f).parent().unwrap()).unwrap();
            std::fs::write(d.path().join(f), b"x").unwrap();
        }
        std::fs::write(d.path().join("cani/_ordine.txt"), "Shiba inu\nBeagle\n").unwrap();
        let c = categories(d.path());
        assert_eq!(c.iter().map(|c| (c.id.as_str(), c.files.len())).collect::<Vec<_>>(), [("cani", 0), ("treno", 1)]);
        assert_eq!(c[0].kinds.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["Shiba inu", "Beagle", "Alano", "Cani"]);
    }

    #[test]
    fn il_tipo_detto_resta_finche_lo_si_segue() {
        let kinds = (0..600).map(|i| Kind { name: i.to_string(), english: String::new(), files: vec![] }).collect();
        let cats: Vec<Category> = (0..14).map(|i| Category { id: i.to_string(), files: vec![], kinds: if i == 3 { Vec::clone(&kinds) } else { vec![] } }).collect();
        let (mut common, mut first) = (0, std::collections::HashSet::new());
        for seed in 1..100 {
            let mut rng = Rng::new(seed * 7919);
            let mut p = plan(&Settings::default(), 14, |_| 1.5, &mut rng);
            p.draw_kinds(&cats, false, &mut rng);
            assert_eq!(p.turns[3].len(), 1, "di solito uno solo per sessione");
            first.insert(p.kind(3, 700.0));
            p.draw_kinds(&cats, true, &mut rng);
            assert!(p.kind(0, 5.0).is_none());
            let v = &p.turns[3];
            assert!(v[0].0 == 0.0 && v.windows(2).all(|w| w[0].0 < w[1].0 && w[1].0 - w[0].0 <= 70.0), "{v:?}");
            let mut said = vec![];
            for (j, s) in p.steps.iter().enumerate().filter(|(_, s)| s.target == Some(3)) {
                let end = p.steps[j + 1].at;
                assert!(!v.iter().any(|(t, _)| *t > s.at && *t < end - 1e-6), "cambia mentre lo si segue");
                said.push(p.kind(3, s.at).unwrap());
            }
            let mut u = said.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), said.len(), "ogni volta un tipo nuovo");
            common += said.iter().filter(|k| **k < 100).count() * 2;
            common = common.saturating_sub(said.len());
        }
        assert!(first.len() > 40, "ma diverso da una sessione all'altra");
        assert!(common > 0, "i 100 più comuni escono più della metà delle volte");
    }

    #[test]
    fn scelta_delle_categorie() {
        let cats: Vec<Category> = ('a'..='j').map(|c| Category { id: c.into(), files: vec![], kinds: vec![] }).collect();
        let mut s = Settings { sounds: 5, always: vec!["c".into(), "h".into()], never: vec!["a".into(), "b".into()], ..Default::default() };
        let mut seen = std::collections::HashSet::new();
        for seed in 1..100 {
            let v = s.choose(&cats, &mut Rng::new(seed * 7919));
            assert_eq!(v.iter().collect::<std::collections::HashSet<_>>().len(), 5);
            assert!(v.contains(&2) && v.contains(&7) && !v.contains(&0) && !v.contains(&1));
            seen.extend(v);
        }
        assert_eq!(seen.len(), 8, "prima o poi escono tutte");
        s.sounds = 14;
        assert_eq!(s.choose(&cats, &mut Rng::new(1)).len(), 8, "più suoni richiesti di quelli che ci sono");
    }

    #[test]
    fn grilli_e_cicale_mai_insieme() {
        let cats: Vec<Category> = ["cani", "cicale", "grilli", "rane", "treno"].map(|c| Category { id: c.into(), files: vec![], kinds: vec![] }).into();
        let mut s = Settings { sounds: 4, ..Default::default() };
        let mut seen = std::collections::HashSet::new();
        for seed in 1..100 {
            let v = s.choose(&cats, &mut Rng::new(seed * 7919));
            assert_eq!(v.len(), 4);
            assert!(!(v.contains(&1) && v.contains(&2)));
            seen.extend(v);
        }
        assert_eq!(seen.len(), 5, "ma una volta l'una e una volta l'altra");
        s.always = vec!["grilli".into(), "cicale".into()];
        assert_eq!(s.choose(&cats, &mut Rng::new(1)).len(), 4);
        assert!([1, 2].iter().all(|i| s.choose(&cats, &mut Rng::new(1)).contains(i)), "volute tutte e due");
    }
}
