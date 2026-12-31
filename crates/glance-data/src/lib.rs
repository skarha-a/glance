//! Dati di Glance: legge le sorgenti (vault di Glance con PC, personali, eventi, PVT e test cognitivi, MacroFalco, AnkiStats, Gadgetbridge) e le
//! trasforma in metriche giornaliere. Usato dall'app Android (via JNI) e in futuro
//! dalla dashboard desktop.

pub mod anki;
pub mod att;
pub mod calm;
pub mod charts;
pub mod cognitivi;
pub mod custom;
pub mod events;
pub mod gadgetbridge;
pub mod macrofalco;
pub mod onda;
pub mod pc;
pub mod pvt;
pub mod quest;
pub mod unlocks;

use chrono::NaiveDate;
use glance_core::{SecretKey, Vault};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Una serie giornaliera. Un giorno assente = dato non disponibile (non zero).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Metric {
    pub id: String,
    pub name: String,
    pub unit: String,
    /// Gruppo mostrato nell'interfaccia (PC, Alimentazione, Corpo, Allenamento, Studio…).
    pub group: String,
    pub decimals: u8,
    /// "higher" = più è meglio, "lower" = meno è meglio, "" o "none" = neutra.
    pub better: String,
    /// Nome inglese (solo metriche personali che ce l'hanno; vuoto = si usa `name`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name_en: String,
    pub days: BTreeMap<NaiveDate, f64>,
}

impl Metric {
    pub fn new(id: &str, name: &str, unit: &str, group: &str, decimals: u8) -> Self {
        Self { id: id.into(), name: name.into(), unit: unit.into(), group: group.into(), decimals, better: String::new(), name_en: String::new(), days: BTreeMap::new() }
    }

    pub fn with_better(mut self, b: &str) -> Self {
        self.better = b.into();
        self
    }

    pub fn add(&mut self, day: NaiveDate, v: f64) {
        *self.days.entry(day).or_insert(0.0) += v;
    }

    /// Riempie con zero i giorni mancanti dal primo giorno con dati fino a `until`
    /// (per i conteggi dove "nessun dato" significa davvero zero).
    pub fn zero_fill(&mut self, until: NaiveDate) {
        let Some(first) = self.days.keys().next().copied() else { return };
        let mut d = first;
        while d <= until {
            self.days.entry(d).or_insert(0.0);
            d = d.succ_opt().unwrap();
        }
    }
}

#[derive(Serialize, Debug, Default)]
pub struct Dataset {
    pub metrics: Vec<Metric>,
    /// Definizioni delle metriche personalizzate (anche quelle ancora senza valori).
    pub custom: Vec<custom::Def>,
    /// App viste al PC negli ultimi 30 giorni, con ore e categoria (per sceglierle nell'app).
    pub pc_apps: Vec<pc::PcApp>,
    /// Cibi di MacroFalco (grammi al giorno, solo i giorni in cui c'è il cibo) da aggiungere ai grafici;
    /// fuori da `metrics`: sono tanti e si caricano a parte.
    pub foods: Vec<Metric>,
    /// Sorgenti che non si sono potute leggere (messaggio leggibile).
    pub errors: Vec<String>,
    /// Millisecondi di ogni fase della lettura (per il log dell'app).
    pub timings: Vec<(String, u64)>,
}

impl Dataset {
    fn push(&mut self, source: &str, r: anyhow::Result<Vec<Metric>>) {
        match r {
            Ok(ms) => self.metrics.extend(ms.into_iter().filter(|m| !m.days.is_empty())),
            Err(e) => self.errors.push(format!("{source}: {e:#}")),
        }
    }
}

/// Legge tutto dalla cartella condivisa di Syncthing (`base`): `glance/`, `macrofalco/`,
/// `ankidata/stats.json`, `gadgetbridge/Gadgetbridge.db`. Le sorgenti assenti si saltano in silenzio.
pub fn load_all(base: &Path, sk: Option<&SecretKey>, today: NaiveDate) -> Dataset {
    let mut ds = Dataset::default();
    let mut t = std::time::Instant::now();
    let mut lap = |ds: &mut Dataset, name: &str| {
        ds.timings.push((name.into(), t.elapsed().as_millis() as u64));
        t = std::time::Instant::now();
    };
    if let Some(sk) = sk {
        let v = Vault::new(base.join("glance"));
        if v.exists() {
            match pc::load(&v, sk, today) {
                Ok(p) => {
                    ds.pc_apps = p.apps;
                    ds.metrics.extend(p.metrics.into_iter().filter(|m| !m.days.is_empty()));
                }
                Err(e) => ds.errors.push(format!("PC: {e:#}")),
            }
            lap(&mut ds, "pc");
            match custom::load(&v, sk) {
                // Le personalizzate si mostrano anche senza valori (il riquadro serve per inserirli).
                Ok((defs, ms)) => {
                    ds.custom = defs;
                    ds.metrics.extend(ms);
                }
                Err(e) => ds.errors.push(format!("Personali: {e:#}")),
            }
            lap(&mut ds, "personali");
            match events::load(&v, sk) {
                Ok(evs) => ds.metrics.extend(emotion_metrics(&evs, today)),
                Err(e) => ds.errors.push(format!("Eventi: {e:#}")),
            }
            lap(&mut ds, "eventi");
            match pvt::load(&v, sk) {
                Ok(ss) => ds.metrics.extend(pvt::metrics(&ss)),
                Err(e) => ds.errors.push(format!("PVT: {e:#}")),
            }
            lap(&mut ds, "pvt");
            ds.push("Sblocchi", unlocks::load(&v, sk, today));
            lap(&mut ds, "sblocchi");
            use cognitivi::{NbackSession, SartSession, SonnoEvent};
            match cognitivi::load::<SartSession>(&v, sk) {
                Ok(ss) => ds.metrics.extend(cognitivi::sart_metrics(&ss)),
                Err(e) => ds.errors.push(format!("SART: {e:#}")),
            }
            match cognitivi::load::<NbackSession>(&v, sk) {
                Ok(ss) => ds.metrics.extend(cognitivi::nback_metrics(&ss)),
                Err(e) => ds.errors.push(format!("2-back: {e:#}")),
            }
            match cognitivi::load::<SonnoEvent>(&v, sk) {
                Ok(ss) => ds.metrics.extend(cognitivi::sonno_metrics(&ss)),
                Err(e) => ds.errors.push(format!("Ho sonno: {e:#}")),
            }
            match att::load(&v, sk) {
                Ok(ss) => ds.metrics.extend(att::metrics(&ss, today)),
                Err(e) => ds.errors.push(format!("Attention training: {e:#}")),
            }
            match calm::load(&v, sk) {
                Ok(ss) => ds.metrics.extend(calm::metrics(&ss, today)),
                Err(e) => ds.errors.push(format!("Respiro e meditazione: {e:#}")),
            }
            lap(&mut ds, "test");
        }
    }
    let mf = base.join("macrofalco");
    if mf.is_dir() {
        ds.push("MacroFalco", cached(&MF_CACHE, signature(&mf), today, || macrofalco::load(&mf, today)));
        let (foods, rest) = std::mem::take(&mut ds.metrics).into_iter().partition(|m| m.id.starts_with(macrofalco::FOOD_PREFIX));
        ds.foods = foods;
        ds.metrics = rest;
    }
    lap(&mut ds, "macrofalco");
    let anki = base.join("ankidata").join("stats.json");
    if anki.is_file() {
        ds.push("Anki", cached(&ANKI_CACHE, signature(&anki), today, || anki::load(&anki, today)));
    }
    lap(&mut ds, "anki");
    let gb = base.join("gadgetbridge").join("Gadgetbridge.db");
    if gb.is_file() {
        ds.push("Gadgetbridge", cached(&GB_CACHE, signature(&gb), today, || gadgetbridge::load(&gb, today)));
    }
    lap(&mut ds, "gadgetbridge");
    ds
}

/// Emozioni degli eventi come metriche giornaliere: per ogni emozione di base l'intensità
/// massima del giorno (0 se quel giorno ci sono eventi ma non quell'emozione; senza intensità
/// conta 5), più il numero di eventi (0 nei giorni senza, dal primo evento).
fn emotion_metrics(evs: &[events::Stored], today: NaiveDate) -> Vec<Metric> {
    const CORES: [(&str, &str); 7] = [
        ("happy", "Felice"), ("sad", "Triste"), ("disgusted", "Disgustato"), ("angry", "Arrabbiato"),
        ("fearful", "Impaurito"), ("bad", "Giù"), ("surprised", "Sorpreso"),
    ];
    let mut count = Metric::new("events.count", "Eventi", "", "Emozioni", 0);
    let mut by_core: Vec<Metric> = CORES
        .iter()
        .map(|(id, name)| Metric::new(&format!("emo.{id}"), &format!("Emozione: {name}"), "/10", "Emozioni", 1).with_better(if *id == "happy" { "higher" } else { "none" }))
        .collect();
    let days: std::collections::BTreeSet<NaiveDate> = evs.iter().map(|e| e.event.date).filter(|d| *d <= today).collect();
    for d in &days {
        for m in &mut by_core {
            m.days.insert(*d, 0.0);
        }
    }
    for e in evs.iter().filter(|e| e.event.date <= today) {
        count.add(e.event.date, 1.0);
        for em in &e.event.emotions {
            let core = em.path.split('/').next().unwrap_or("");
            if let Some(m) = by_core.iter_mut().find(|m| m.id == format!("emo.{core}")) {
                let v = em.intensity.unwrap_or(5) as f64;
                let cur = m.days.entry(e.event.date).or_insert(0.0);
                if v > *cur {
                    *cur = v;
                }
            }
        }
    }
    count.zero_fill(today);
    let mut out = vec![count];
    out.extend(by_core.into_iter().filter(|m| m.days.values().any(|v| *v > 0.0)));
    out.retain(|m| !m.days.is_empty());
    out
}

/// MacroFalco (19 MB di log), Anki e Gadgetbridge si rileggono solo se i loro file sono cambiati:
/// la firma è l'elenco di (nome, dimensione, ultima modifica).
type Cache = std::sync::Mutex<Option<(String, NaiveDate, Vec<Metric>)>>;
static MF_CACHE: Cache = std::sync::Mutex::new(None);
static ANKI_CACHE: Cache = std::sync::Mutex::new(None);
static GB_CACHE: Cache = std::sync::Mutex::new(None);

fn signature(p: &Path) -> String {
    let mut parts = Vec::new();
    let mut add = |p: &Path| {
        if let Ok(m) = std::fs::metadata(p) {
            let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
            parts.push(format!("{}:{}:{}", p.display(), m.len(), t));
        }
    };
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            let mut files: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
            files.sort();
            files.iter().for_each(|f| add(f));
        }
    } else {
        add(p);
    }
    parts.join("|")
}

fn cached(cache: &Cache, sig: String, today: NaiveDate, load: impl FnOnce() -> anyhow::Result<Vec<Metric>>) -> anyhow::Result<Vec<Metric>> {
    let mut g = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, d, ms)) = g.as_ref() && *s == sig && *d == today {
        return Ok(ms.clone());
    }
    let ms = load()?;
    *g = Some((sig, today, ms.clone()));
    Ok(ms)
}

type Stamp = (u64, std::time::SystemTime);

/// Dimensione e ultima modifica: se non cambiano, il file è quello già letto.
pub(crate) fn file_stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}
type PlainCache = std::collections::HashMap<std::path::PathBuf, (Stamp, u64, std::sync::Arc<Vec<u8>>)>;

/// File del vault già decifrati in questo processo: percorso → (dimensione e ultima modifica,
/// impronta della chiave, contenuto in chiaro). Rileggere i dati non ridecifra ogni volta centinaia di
/// file (un valore personale = un file); un file cambiato cambia dimensione o data.
static PLAIN_CACHE: std::sync::LazyLock<std::sync::Mutex<PlainCache>> = std::sync::LazyLock::new(Default::default);

pub(crate) fn read_cached(vault: &Vault, sk: &SecretKey, rel: &str) -> anyhow::Result<std::sync::Arc<Vec<u8>>> {
    let path = vault.root.join(rel);
    let stamp = file_stamp(&path);
    // Impronta della chiave (non serve che sia crittografica: distingue solo un vault da un altro;
    // `sk.public()` costerebbe una moltiplicazione su curva per file).
    let pk = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        sk.as_bytes().hash(&mut h);
        h.finish()
    };
    if let Some(st) = stamp
        && let Some((s, k, plain)) = PLAIN_CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&path)
        && *s == st
        && *k == pk
    {
        return Ok(plain.clone());
    }
    let plain = std::sync::Arc::new(vault.read_sealed(sk, rel)?);
    if let Some(st) = stamp {
        PLAIN_CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(path, (st, pk, plain.clone()));
    }
    Ok(plain)
}

/// `f` su ogni elemento, in parallelo sui core disponibili; risultati nello stesso ordine.
/// Serve per decifrare: ogni file costa una moltiplicazione su curva ellittica.
pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    par_map_min(items, 32, f)
}

/// Come `par_map`, ma in parallelo già da `min` elementi (per elementi pesanti, es. ms l'uno).
pub(crate) fn par_map_min<T: Sync, R: Send>(items: &[T], min: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    if n <= 1 || items.len() < min {
        return items.iter().map(f).collect();
    }
    let chunk = items.len().div_ceil(n);
    let f = &f;
    std::thread::scope(|s| {
        let hs: Vec<_> = items.chunks(chunk).map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<R>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

pub(crate) fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub type Date = NaiveDate;

/// Data locale di oggi.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Dispositivo di un file `data/<dispositivo>/<source>/<id>.glc` del vault; `None` per ogni altro percorso.
pub(crate) fn device_of(rel: &str, source: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        ["data", dev, src, file] if *src == source && glance_core::vault::valid_name(dev) && file.strip_suffix(".glc").is_some_and(glance_core::vault::valid_name) => Some(dev.to_string()),
        _ => None,
    }
}

/// Vault di prova in una cartella temporanea, con Argon2 leggero perché i test siano veloci.
#[cfg(test)]
pub(crate) fn test_vault() -> (tempfile::TempDir, Vault, glance_core::PublicKey, SecretKey) {
    let d = tempfile::tempdir().unwrap();
    let v = Vault::new(d.path());
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 1024;
    kdf.t = 1;
    let pk = v.create_with("pw", kdf).unwrap();
    let sk = v.unlock("pw").unwrap();
    (d, v, pk, sk)
}
