//! Uso del PC: file `pc-activity` scritti da glance-tracker nel vault di Glance.
//!
//! Ogni app ha una categoria (positiva, neutra, negativa: es. Anki positiva, un social negativo),
//! scelta dall'utente nell'app. Le categorie stanno in `data/<dispositivo>/pc-categories/map.glc`
//! (`{"apps":{"anki":{"c":"good","t":1794..}}}`); fra dispositivi, per ogni app vince `t` più recente.
//!
//! Siti: nelle finestre di un browser il sito si ricava dal titolo (vedi [`site_of`]) e ha una
//! categoria propria con chiave `web:<sito>` nella stessa mappa; se è scelta vince su quella del browser.

use crate::Metric;
use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SOURCE: &str = "pc-activity";
pub const CATEGORIES: &str = "pc-categories";
pub const CATS: [&str; 3] = ["good", "neutral", "bad"];

#[derive(Deserialize)]
struct DayFile {
    date: NaiveDate,
    #[serde(default)]
    utc_offset_min: i32,
    spans: Vec<Span>,
}

#[derive(Deserialize, Clone)]
struct Span {
    s: i64,
    e: i64,
    k: String,
    #[serde(default)]
    app: String,
    #[serde(default)]
    title: String,
    /// Minuti da UTC di questo intervallo se diversi da quelli del file (giorni del cambio d'ora).
    #[serde(default)]
    o: Option<i32>,
}

#[derive(Default, Clone)]
struct Day {
    active: i64,
    first: Option<i64>,
    last: Option<i64>,
    /// Secondi per (app, sito): il sito c'è solo per le finestre di un browser.
    by_app: HashMap<(String, Option<String>), i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CatEntry {
    /// good | neutral | bad
    pub c: String,
    /// Quando è stata scelta (secondi Unix).
    pub t: i64,
}

#[derive(Serialize, Deserialize, Default)]
struct CatFile {
    apps: BTreeMap<String, CatEntry>,
}

/// Un'app (o un sito, `web:<sito>`) vista al PC: per l'elenco delle categorie nell'app.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct PcApp {
    pub app: String,
    /// Ore negli ultimi 30 giorni.
    pub hours: f64,
    pub category: String,
}

pub struct PcData {
    pub metrics: Vec<Metric>,
    pub apps: Vec<PcApp>,
}

/// Nome dell'app per le categorie: vuoto = nessuna finestra.
fn app_key(app: &str) -> String {
    if app.is_empty() { "(nessuna finestra)".into() } else { app.to_string() }
}

/// Un file del tracker già decifrato: il contenuto, i candidati "profilo del browser" che contiene
/// e il suo giorno già aggregato (valido finché i profili trovati su tutti i file non cambiano).
struct DayEntry {
    doc: DayFile,
    profile_counts: HashMap<String, usize>,
    profile_total: usize,
    day: std::sync::Mutex<Option<(Vec<String>, Day)>>,
}

impl DayEntry {
    fn new(doc: DayFile) -> Self {
        let (profile_counts, profile_total) = profile_candidates(doc.spans.iter().filter(|s| is_browser(&s.app)).map(|s| s.title.as_str()));
        Self { doc, profile_counts, profile_total, day: std::sync::Mutex::new(None) }
    }

    /// Il giorno di questo file con i profili `profiles` (`key` = gli stessi, ordinati).
    fn day(&self, profiles: &HashSet<String>, key: &[String]) -> Day {
        let mut g = self.day.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, d)) = g.as_ref() && k == key {
            return d.clone();
        }
        let d = day_of(&self.doc, profiles);
        *g = Some((key.to_vec(), d.clone()));
        d
    }
}

/// Giorni del PC già letti in questo processo: percorso → (dimensione e modifica del file, contenuto).
/// La chiave del vault non cambia il contenuto: un file uguale si decifra uguale.
type DayCache = HashMap<std::path::PathBuf, (Option<(u64, std::time::SystemTime)>, std::sync::Arc<DayEntry>)>;
static DAY_CACHE: std::sync::LazyLock<std::sync::Mutex<DayCache>> = std::sync::LazyLock::new(Default::default);

pub fn load(vault: &Vault, sk: &SecretKey, today: NaiveDate) -> Result<PcData> {
    let mut days: BTreeMap<NaiveDate, Day> = BTreeMap::new();
    let mut cats: HashMap<String, CatEntry> = HashMap::new();
    let (day_dir, cat_dir) = (format!("/{SOURCE}/"), format!("/{CATEGORIES}/"));
    let rels = vault.list()?;
    // Giorni già letti e non cambiati: dalla cache (si decifrano solo quelli nuovi, di solito oggi);
    // i nuovi si decifrano in parallelo.
    let day_rels: Vec<&String> = rels.iter().filter(|r| r.contains(&day_dir)).collect();
    let entries: Vec<std::sync::Arc<DayEntry>> = crate::par_map(&day_rels, |rel| {
        let path = vault.root.join(rel);
        let stamp = crate::file_stamp(&path);
        if let Some((st, e)) = DAY_CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&path) && stamp.is_some() && *st == stamp {
            return Some(e.clone());
        }
        // Un file illeggibile (es. ancora in sincronizzazione) non blocca gli altri.
        let plain = vault.read_sealed(sk, rel).ok()?;
        let doc = serde_json::from_slice::<DayFile>(&plain).ok()?;
        let e = std::sync::Arc::new(DayEntry::new(doc));
        DAY_CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(path, (stamp, e.clone()));
        Some(e)
    })
    .into_iter()
    .flatten()
    .collect();
    for rel in rels.iter().filter(|r| r.contains(&cat_dir) && !r.contains(&day_dir)) {
        let Ok(plain) = vault.read_sealed(sk, rel) else { continue };
        if let Ok(f) = serde_json::from_slice::<CatFile>(&plain) {
            for (app, e) in f.apps {
                if cats.get(&app).is_none_or(|old| old.t <= e.t) {
                    cats.insert(app, e);
                }
            }
        }
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0;
    for e in &entries {
        total += e.profile_total;
        for (p, c) in &e.profile_counts {
            *counts.entry(p.clone()).or_insert(0) += c;
        }
    }
    let profiles = profiles_of(counts, total);
    let mut key: Vec<String> = profiles.iter().cloned().collect();
    key.sort();
    // Il giorno di ogni file si calcola in parallelo (a freddo sono centinaia di migliaia di
    // intervalli); l'unione resta nell'ordine dei file.
    let per_file = crate::par_map(&entries, |e| e.day(&profiles, &key));
    for (e, d) in entries.iter().zip(&per_file) {
        merge_day(days.entry(e.doc.date).or_default(), d);
    }
    let cat_of = |key: &str| cats.get(key).map(|e| e.c.clone());
    Ok(build(days, today, &cat_of))
}

/// Salva la categoria di un'app per questo dispositivo. Serve la chiave privata: il file del
/// dispositivo contiene tutte le sue scelte e va riletto prima di riscriverlo.
pub fn set_category(vault: &Vault, sk: &SecretKey, pk: &PublicKey, device: &str, app: &str, cat: &str, now: i64) -> Result<()> {
    if !CATS.contains(&cat) {
        bail!("categoria non valida: {cat}");
    }
    if app.is_empty() || app.len() > 200 {
        bail!("app non valida");
    }
    let rel = Vault::rel_path(device, CATEGORIES, "map")?;
    // Lettura e riscrittura dello stesso file: due scelte in parallelo non si devono perdere.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Mappa vuota solo se il file non c'è ancora: uno illeggibile non va sostituito (B-11).
    let mut f: CatFile = match vault.read_sealed(sk, &rel) {
        Ok(p) => serde_json::from_slice(&p).with_context(|| format!("mappa delle categorie illeggibile: {rel}"))?,
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => CatFile::default(),
        Err(e) => return Err(e.context("mappa delle categorie illeggibile")),
    };
    f.apps.insert(app.to_string(), CatEntry { c: cat.into(), t: now });
    vault.write_sealed(pk, &rel, &serde_json::to_vec(&f)?)
}

/// Il giorno di un solo file del tracker.
fn day_of(doc: &DayFile, profiles: &HashSet<String>) -> Day {
    let off = i64::from(doc.utc_offset_min) * 60;
    let mut day = Day::default();
    for s in doc.spans.iter().filter(|s| s.k == "app" && s.e > s.s) {
        let d = s.e - s.s;
        day.active += d;
        let site = if is_browser(&s.app) { site_of(&s.title, profiles) } else { None };
        *day.by_app.entry((app_key(&s.app), site)).or_insert(0) += d;
        // Secondi dalla mezzanotte locale del giorno del file.
        let start = (s.s + s.o.map_or(off, |o| i64::from(o) * 60)).rem_euclid(86_400);
        let end = start + d;
        day.first = Some(day.first.map_or(start, |f| f.min(start)));
        day.last = Some(day.last.map_or(end, |l| l.max(end)));
    }
    day
}

/// Somma il giorno di un file (più sessioni o dispositivi nello stesso giorno).
fn merge_day(into: &mut Day, d: &Day) {
    into.active += d.active;
    into.first = match (into.first, d.first) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    into.last = match (into.last, d.last) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    for (k, v) in &d.by_app {
        *into.by_app.entry(k.clone()).or_insert(0) += v;
    }
}

#[cfg(test)]
fn add_day(days: &mut BTreeMap<NaiveDate, Day>, doc: DayFile, profiles: &HashSet<String>) {
    merge_day(days.entry(doc.date).or_default(), &day_of(&doc, profiles));
}

const BROWSERS: [&str; 12] =
    ["firefox", "chrom", "brave", "zen", "librewolf", "vivaldi", "opera", "edge", "falkon", "epiphany", "qutebrowser", "floorp"];

fn is_browser(app: &str) -> bool {
    let a = app.to_lowercase();
    BROWSERS.iter().any(|b| a.contains(b))
}

/// Nomi dei browser in coda al titolo ("Mozilla Firefox", "Chromium", "Zen Browser"…).
const NAMES: [&str; 14] = [
    "mozilla firefox", "firefox", "chromium", "google chrome", "chrome", "brave", "zen browser", "zen",
    "librewolf", "vivaldi", "opera", "microsoft edge", "falkon", "floorp",
];

fn is_browser_name(p: &str) -> bool {
    let p = p.trim().to_lowercase();
    NAMES.iter().any(|n| p == *n || p.starts_with(&format!("{n} ")))
}

/// Nomi dei profili del browser: con più profili Firefox scrive "Pagina — Profilo — Mozilla Firefox".
/// Il profilo è la parte accanto al nome del browser che si ripete in molti titoli
/// (almeno 3 volte e in un quarto dei titoli col nome del browser); un sito non lo fa,
/// perché sta prima, separato dal titolo della pagina.
#[cfg(test)]
fn browser_profiles<'a>(titles: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let (count, total) = profile_candidates(titles);
    profiles_of(count, total)
}

/// Candidati profilo (la parte accanto al nome del browser) con quante volte compaiono, e quanti
/// titoli hanno il nome del browser: si sommano fra i file prima di decidere ([`profiles_of`]).
fn profile_candidates<'a>(titles: impl Iterator<Item = &'a str>) -> (HashMap<String, usize>, usize) {
    let mut count: HashMap<String, usize> = HashMap::new();
    let mut total = 0usize;
    for t in titles {
        let parts: Vec<&str> = t.split(" — ").collect();
        let n = parts.len();
        if n < 2 {
            continue;
        }
        let cand = if is_browser_name(parts[n - 1]) {
            total += 1;
            (n >= 3).then(|| parts[n - 2])
        } else if n >= 3 && is_browser_name(parts[n - 2]) {
            total += 1;
            Some(parts[n - 1])
        } else {
            None
        };
        if let Some(c) = cand {
            *count.entry(c.trim().to_lowercase()).or_insert(0) += 1;
        }
    }
    (count, total)
}

fn profiles_of(count: HashMap<String, usize>, total: usize) -> HashSet<String> {
    count.into_iter().filter(|(_, c)| *c >= 3 && c * 4 >= total).map(|(p, _)| p).collect()
}

/// Sito di una finestra del browser dal titolo: si tolgono in coda il nome del browser e il
/// profilo ([`browser_profiles`]) e resta l'ultima parte ("Video - YouTube" → "YouTube").
/// Senza separatori il titolo intero è il sito (es. "YouTube" in home).
pub fn site_of(title: &str, profiles: &HashSet<String>) -> Option<String> {
    // Separatori comuni dei titoli delle pagine.
    let seps = [" — ", " – ", " - ", " | ", " · ", " :: "];
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = title.trim();
    loop {
        let cut = seps.iter().filter_map(|sp| rest.find(sp).map(|i| (i, sp.len()))).min();
        match cut {
            Some((i, l)) => {
                parts.push(&rest[..i]);
                rest = &rest[i + l..];
            }
            None => {
                parts.push(rest);
                break;
            }
        }
    }
    while parts.last().is_some_and(|p| {
        let p = p.trim().to_lowercase();
        p.is_empty()
            || is_browser_name(&p)
            || profiles.contains(&p)
            || p.contains("private browsing")
            || p.contains("navigazione anonima")
            || p.contains("incognito")
    }) {
        parts.pop();
    }
    let site = parts.last()?.trim();
    if site.is_empty() {
        return None;
    }
    Some(site.chars().take(60).collect())
}

fn build(days: BTreeMap<NaiveDate, Day>, today: NaiveDate, cat_of: &dyn Fn(&str) -> Option<String>) -> PcData {
    let mut active = Metric::new("pc.active", "Uso del PC", "h", "PC", 1);
    let mut good = Metric::new("pc.good", "PC: tempo positivo", "h", "PC", 1).with_better("higher");
    let mut bad = Metric::new("pc.bad", "PC: tempo negativo", "h", "PC", 1).with_better("lower");
    let mut neutral = Metric::new("pc.neutral", "PC: tempo neutro", "h", "PC", 1);
    let mut first = Metric::new("pc.first", "Prima attività al PC", "ora", "PC", 1);
    let mut last = Metric::new("pc.last", "Ultima attività al PC", "ora", "PC", 1);
    let mut recent: HashMap<String, i64> = HashMap::new();
    let mut recent_sites: HashMap<String, i64> = HashMap::new();
    let since = today - chrono::Days::new(29);
    for (d, v) in days {
        if d > today {
            continue;
        }
        active.days.insert(d, v.active as f64 / 3600.0);
        let (mut g, mut b, mut n) = (0i64, 0i64, 0i64);
        for ((app, site), secs) in &v.by_app {
            let web = site.as_ref().map(|s| format!("web:{s}"));
            let cat = web.as_deref().and_then(cat_of).or_else(|| cat_of(app));
            match cat.as_deref() {
                Some("good") => g += secs,
                Some("bad") => b += secs,
                _ => n += secs,
            }
            if d >= since {
                *recent.entry(app.clone()).or_insert(0) += secs;
                if let Some(w) = web {
                    *recent_sites.entry(w).or_insert(0) += secs;
                }
            }
        }
        good.days.insert(d, g as f64 / 3600.0);
        bad.days.insert(d, b as f64 / 3600.0);
        neutral.days.insert(d, n as f64 / 3600.0);
        if let Some(f) = v.first {
            first.days.insert(d, f as f64 / 3600.0);
        }
        if let Some(l) = v.last {
            last.days.insert(d, l as f64 / 3600.0);
        }
    }
    for m in [&mut active, &mut good, &mut bad, &mut neutral] {
        m.zero_fill(today);
    }
    let row = |(app, secs): (String, i64)| PcApp { category: cat_of(&app).unwrap_or_else(|| "neutral".into()), app, hours: secs as f64 / 3600.0 };
    let mut apps: Vec<PcApp> = recent.into_iter().map(row).collect();
    apps.sort_by(|a, b| b.hours.total_cmp(&a.hours).then_with(|| a.app.cmp(&b.app)));
    // Siti: i 40 più visti (almeno 10 minuti in 30 giorni), più quelli già categorizzati.
    let mut sites: Vec<PcApp> = recent_sites.into_iter().map(row).collect();
    sites.sort_by(|a, b| b.hours.total_cmp(&a.hours).then_with(|| a.app.cmp(&b.app)));
    let sites = sites.into_iter().enumerate().filter(|(i, s)| (*i < 40 && s.hours >= 1.0 / 6.0) || cat_of(&s.app).is_some()).map(|(_, s)| s);
    apps.extend(sites);
    PcData { metrics: vec![active, good, bad, neutral, first, last], apps }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> DayFile {
        // 2026-11-13 09:00 e 10:00 ora italiana (UTC+1).
        let nove = 1_794_524_400 + 9 * 3600;
        let json = format!(
            r#"{{"date":"2026-11-13","utc_offset_min":60,"spans":[
                {{"s":{a},"e":{b},"k":"app","app":"anki"}},
                {{"s":{b},"e":{c},"k":"idle"}},
                {{"s":{c},"e":{d},"k":"app","app":"firefox"}}]}}"#,
            a = nove,
            b = nove + 1800,
            c = nove + 3600,
            d = nove + 5400
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn ore_orari_e_categorie() {
        let mut days = BTreeMap::new();
        add_day(&mut days, doc(), &HashSet::new());
        let cat = |a: &str| if a == "anki" { Some("good".to_string()) } else if a == "firefox" { Some("bad".into()) } else { None };
        let pc = build(days, "2026-11-14".parse().unwrap(), &cat);
        let d: NaiveDate = "2026-11-13".parse().unwrap();
        let get = |id: &str| pc.metrics.iter().find(|m| m.id == id).unwrap();
        assert_eq!(get("pc.active").days[&d], 1.0);
        assert_eq!(get("pc.good").days[&d], 0.5);
        assert_eq!(get("pc.bad").days[&d], 0.5);
        assert_eq!(get("pc.neutral").days[&d], 0.0);
        assert_eq!(get("pc.first").days[&d], 9.0);
        assert_eq!(get("pc.last").days[&d], 10.5);
        assert_eq!(get("pc.active").days.len(), 2, "giorno dopo riempito con zero");
        assert_eq!(pc.apps.len(), 2);
        assert_eq!(pc.apps.iter().find(|a| a.app == "anki").unwrap().category, "good");
    }

    #[test]
    fn categoria_salvata_e_riletta() {
        let (_d, v, pk, sk) = crate::test_vault();
        set_category(&v, &sk, &pk, "tel-a", "anki", "good", 10).unwrap();
        set_category(&v, &sk, &pk, "tel-a", "firefox", "bad", 11).unwrap();
        set_category(&v, &sk, &pk, "pc-b", "anki", "bad", 5).unwrap(); // più vecchia: perde
        assert!(set_category(&v, &sk, &pk, "tel-a", "x", "boh", 12).is_err());
        let pc = load(&v, &sk, "2026-11-14".parse().unwrap()).unwrap();
        assert!(pc.apps.is_empty(), "nessuna attività registrata");
        // Le categorie valgono comunque: controllo diretto sul file del dispositivo.
        let rel = Vault::rel_path("tel-a", CATEGORIES, "map").unwrap();
        let f: CatFile = serde_json::from_slice(&v.read_sealed(&sk, &rel).unwrap()).unwrap();
        assert_eq!(f.apps["anki"].c, "good");
        assert_eq!(f.apps["firefox"].c, "bad");
    }
}

#[cfg(test)]
mod siti {
    use super::*;

    #[test]
    fn sito_dal_titolo() {
        let none = HashSet::new();
        assert_eq!(site_of("Gatti buffi - YouTube — Mozilla Firefox", &none).as_deref(), Some("YouTube"));
        assert_eq!(site_of("YouTube — Mozilla Firefox", &none).as_deref(), Some("YouTube"));
        assert_eq!(site_of("Posta in arrivo (3) - me@x.it - Gmail - Chromium", &none).as_deref(), Some("Gmail"));
        assert_eq!(site_of("r/rust | Reddit — Mozilla Firefox Private Browsing", &none).as_deref(), Some("Reddit"));
        assert_eq!(site_of("Knowledge - Wikipedia — Zen Browser", &none).as_deref(), Some("Wikipedia"));
        assert_eq!(site_of("Mozilla Firefox", &none), None);
        assert_eq!(site_of("", &none), None);
        assert!(is_browser("firefox") && is_browser("org.chromium.Chromium") && !is_browser("org.kde.dolphin"));
    }

    #[test]
    fn profilo_di_firefox_riconosciuto() {
        // Titoli veri: "Pagina — Profilo — Mozilla Firefox".
        let titles = [
            "ASUS BW-16D1HT 4K - Claude — Original profile — Mozilla Firefox",
            "Gatti - YouTube — Original profile — Mozilla Firefox",
            "r/rust | Reddit — Original profile — Mozilla Firefox",
            "Nuova scheda — Original profile — Mozilla Firefox",
            "Pagina — con trattino — Original profile — Mozilla Firefox",
        ];
        let p = browser_profiles(titles.iter().copied());
        assert_eq!(p, HashSet::from(["original profile".to_string()]));
        assert_eq!(site_of(titles[0], &p).as_deref(), Some("Claude"));
        assert_eq!(site_of(titles[1], &p).as_deref(), Some("YouTube"));
        assert_eq!(site_of(titles[2], &p).as_deref(), Some("Reddit"));
        // Senza profili (Firefox con un solo profilo): niente da togliere oltre al browser.
        let solo = ["Gatti - YouTube — Mozilla Firefox", "Lezione — Coursera — Mozilla Firefox", "Altro — Mozilla Firefox"];
        let p = browser_profiles(solo.iter().copied());
        assert!(p.is_empty());
        assert_eq!(site_of(solo[1], &p).as_deref(), Some("Coursera"));
    }

    #[test]
    fn categoria_del_sito_vince_su_quella_del_browser() {
        let json = r#"{"date":"2026-11-13","utc_offset_min":60,"spans":[
            {"s":1000,"e":4600,"k":"app","app":"firefox","title":"Video - YouTube — Mozilla Firefox"},
            {"s":4600,"e":6400,"k":"app","app":"firefox","title":"Anki manual — Mozilla Firefox"},
            {"s":6400,"e":8200,"k":"app","app":"firefox","title":"Lezione - Coursera — Mozilla Firefox"}]}"#;
        let mut days = BTreeMap::new();
        add_day(&mut days, serde_json::from_str(json).unwrap(), &HashSet::new());
        let cat = |k: &str| match k {
            "web:YouTube" => Some("bad".to_string()),
            "web:Coursera" => Some("neutral".to_string()),
            "firefox" => Some("good".to_string()),
            _ => None,
        };
        let pc = build(days, "2026-11-13".parse().unwrap(), &cat);
        let d: NaiveDate = "2026-11-13".parse().unwrap();
        let get = |id: &str| pc.metrics.iter().find(|m| m.id == id).unwrap().days[&d];
        assert_eq!(get("pc.bad"), 1.0);
        assert_eq!(get("pc.good"), 0.5, "sito senza categoria: vale quella del browser");
        assert_eq!(get("pc.neutral"), 0.5, "neutra scelta per il sito vince sul browser");
        let site = pc.apps.iter().find(|a| a.app == "web:YouTube").unwrap();
        assert_eq!((site.hours, site.category.as_str()), (1.0, "bad"));
        assert_eq!(pc.apps.iter().find(|a| a.app == "firefox").unwrap().hours, 2.0);
    }
}
