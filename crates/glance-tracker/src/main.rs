//! glance-tracker: registra l'uso del PC (app attiva, inattività, blocco) nella cartella
//! di Glance sincronizzata con Syncthing, cifrato con la chiave pubblica del vault.

mod config;
mod idle;
mod kwin;
mod recorder;
#[cfg(test)]
mod recorder_stateful;

use glance_core::{t, tf};
use anyhow::{Context, Result, bail};
use chrono::{Local, NaiveDate, Offset, TimeZone};
use config::Config;
use glance_core::Vault;
use recorder::{Inputs, Recorder, Span, State};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SOURCE: &str = "pc-activity";
const TICK: Duration = Duration::from_secs(5);
const FLUSH_EVERY: i64 = 60;
const SCRIPT_CHECK_EVERY: i64 = 30;
/// Un salto dell'orologio oltre questa soglia tra due giri = PC sospeso.
const GAP: i64 = 30;

const USAGE_IT: &str = "\
glance-tracker — tracciamento dell'uso del PC per Glance

  glance-tracker init [CARTELLA]   crea o collega il vault (predefinita ~/share/glance)
  glance-tracker run               registra (lo avvia il servizio systemd)
  glance-tracker report [DATA]     riepilogo di un giorno (AAAA-MM-GG, predefinito oggi); chiede la password
  glance-tracker dump [DATA]       come report, ma stampa gli intervalli in JSON";

const USAGE_EN: &str = "\
glance-tracker — PC usage tracking for Glance

  glance-tracker init [FOLDER]     create or connect the vault (default ~/share/glance)
  glance-tracker run               record (started by the systemd service)
  glance-tracker report [DATE]     summary of a day (YYYY-MM-DD, default today); asks for the password
  glance-tracker dump [DATE]       like report, but prints the intervals as JSON";

fn main() {
    glance_core::lang::init(&config::language());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("init") => init(args.get(1).map(PathBuf::from)),
        Some("run") => run(),
        Some("report") => report(args.get(1), false),
        Some("dump") => report(args.get(1), true),
        _ => {
            println!("{}", t!(USAGE_IT, USAGE_EN));
            return;
        }
    };
    if let Err(e) = r {
        eprintln!("{}: {e:#}", t!("errore", "error"));
        std::process::exit(1);
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn random_hex(bytes: usize) -> Result<String> {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("generatore casuale: {e}"))?;
    Ok(hex::encode(b))
}

/// Password da terminale. `GLANCE_PASSWORD` esiste solo per le prove automatiche.
fn ask_password(prompt: &str) -> Result<String> {
    if let Ok(p) = std::env::var("GLANCE_PASSWORD") {
        return Ok(p);
    }
    Ok(rpassword::prompt_password(prompt)?)
}

// ---------------------------------------------------------------- init

fn init(root: Option<PathBuf>) -> Result<()> {
    let root = root.unwrap_or_else(|| glance_core::vault::default_share().join("glance"));
    if !root.is_dir() {
        bail!(tf!("la cartella {} non esiste", "the folder {} does not exist", root.display()));
    }
    let vault = Vault::new(&root);
    let pk = if vault.exists() {
        let pk = vault.public_key()?;
        println!("{}", tf!("Vault esistente trovato in {}.", "Existing vault found in {}.", root.display()));
        pk
    } else {
        println!("{}", tf!("Nessun vault in {}: ne creo uno nuovo.", "No vault in {}: creating a new one.", root.display()));
        println!("{}", tf!("La password serve solo per LEGGERE i dati (app, dashboard, report).", "The password is only needed to READ the data (app, dashboard, report)."));
        println!("{}", tf!("Se la perdi, i dati non si recuperano.", "If you lose it, the data cannot be recovered."));
        let p1 = ask_password("Nuova password: ")?;
        if p1.chars().count() < 8 {
            bail!(t!("password troppo corta (minimo 8 caratteri)", "password too short (at least 8 characters)"));
        }
        let p2 = ask_password("Ripeti la password: ")?;
        if p1 != p2 {
            bail!(t!("le password non coincidono", "the passwords do not match"));
        }
        vault.create(&p1)?
    };
    let device = match Config::load() {
        Ok(old) if old.root == root => old.device,
        _ => format!("pc-{}", random_hex(3)?),
    };
    let cfg = Config {
        root: root.clone(),
        device: device.clone(),
        public_key: pk.to_hex(),
        idle_seconds: 180,
        record_titles: true,
        hide_titles_for: vec!["org.keepassxc.KeePassXC".into()],
    };
    cfg.save()?;
    println!("{}", tf!("Impronta della chiave: {}", "Key fingerprint: {}", pk.fingerprint()));
    println!("{}", tf!("Dispositivo: {device}", "Device: {device}"));
    println!("{}", tf!("Configurazione: {}", "Configuration: {}", config::path()?.display()));
    Ok(())
}

// ---------------------------------------------------------------- run

#[derive(Serialize, Deserialize)]
struct DayFile {
    format: u32,
    source: String,
    device: String,
    run: String,
    date: NaiveDate,
    utc_offset_min: i32,
    idle_seconds: u32,
    spans: Vec<FileSpan>,
}

/// Un intervallo nel file del giorno. `o` = minuti di scostamento da UTC quando è diverso da
/// `utc_offset_min` del file: succede solo nei giorni del cambio d'ora (es. prima delle 3:00).
#[derive(Serialize, Deserialize)]
struct FileSpan {
    #[serde(flatten)]
    span: Span,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    o: Option<i32>,
}

/// Gli intervalli del giorno con l'offset proprio (`offset_at`, in minuti) dove differisce da quello del file.
fn file_spans(spans: Vec<Span>, file_offset: i32, offset_at: impl Fn(i64) -> i32) -> Vec<FileSpan> {
    spans
        .into_iter()
        .map(|span| {
            let o = offset_at(span.s);
            FileSpan { o: (o != file_offset).then_some(o), span }
        })
        .collect()
}

fn local_offset_min(t: i64) -> i32 {
    Local.timestamp_opt(t, 0).earliest().map(|d| d.offset().fix().local_minus_utc() / 60).unwrap_or(0)
}

struct Core {
    inputs: Inputs,
    rec: Recorder<Local>,
    /// Ultimo istante in cui il processo era sicuramente sveglio (giro del ciclo o callback).
    last_tick: i64,
}

impl Core {
    fn apply(&mut self, at: i64) {
        let st = self.inputs.state();
        self.rec.set(Some(st), at);
    }

    /// Sospensione (o orologio spostato): se dall'ultimo segno di vita è passato più di `GAP`,
    /// tra quel momento e adesso resta un buco. Va chiamato prima di ogni cambio di stato, sia
    /// dal ciclo sia dai callback: al risveglio un callback può arrivare prima del giro.
    fn awake(&mut self, t: i64) {
        if t - self.last_tick > GAP || self.last_tick - t > GAP {
            self.rec.set(None, self.last_tick);
            eprintln!("pausa di {} s (sospensione?)", t - self.last_tick);
            self.last_tick = t;
        } else {
            self.last_tick = self.last_tick.max(t);
        }
    }

    /// Un giro del ciclo principale.
    fn tick(&mut self, t: i64, locked: bool) {
        self.awake(t);
        self.inputs.locked = locked;
        self.apply(t);
        self.rec.roll(t);
    }
}

fn run() -> Result<()> {
    let cfg = Arc::new(Config::load()?);
    let pk = cfg.public_key()?;
    let vault = Vault::new(&cfg.root);
    match vault.public_key() {
        Ok(v) if v == pk => {}
        Ok(_) => eprintln!("ATTENZIONE: la chiave del vault nella cartella è cambiata; uso quella fissata in configurazione"),
        Err(e) => eprintln!("ATTENZIONE: vault non leggibile ({e:#}); uso la chiave fissata in configurazione"),
    }
    let run_id = random_hex(4)?;
    let core = Arc::new(Mutex::new(Core { inputs: Inputs::default(), rec: Recorder::new(Local), last_tick: now() }));

    // Stato iniziale: attivo, app sconosciuta finché KWin non risponde.
    core.lock().unwrap().apply(now());

    let c = core.clone();
    let cf = cfg.clone();
    let session = kwin::Session::connect(Arc::new(move |app: String, title: String| {
        let title = cf.filter_title(&app, &title);
        let t = now();
        let mut g = c.lock().unwrap();
        g.awake(t);
        g.inputs.window = Some((app, title));
        g.apply(t);
    }))?;
    if let Err(e) = session.load_script() {
        eprintln!("KWin: {e:#} (riprovo più tardi)");
    }

    let c = core.clone();
    let idle_s = i64::from(cfg.idle_seconds);
    idle::spawn(
        Duration::from_secs(u64::from(cfg.idle_seconds)),
        Box::new(move |sig| {
            let t = now();
            let mut g = c.lock().unwrap();
            g.awake(t);
            match sig {
                idle::Signal::Idle(true) => {
                    let since = t - idle_s;
                    g.inputs.idle_since = Some(since);
                    g.apply(since);
                }
                idle::Signal::Idle(false) => {
                    if g.inputs.idle_since.take().is_some() {
                        g.apply(t);
                    }
                }
                idle::Signal::ScreenOff(off) => {
                    g.inputs.screen_off = off;
                    g.apply(t);
                }
            }
        }),
    );

    let term = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT, signal_hook::consts::SIGHUP] {
        signal_hook::flag::register(sig, term.clone())?;
    }

    eprintln!("glance-tracker avviato: dispositivo {}, sessione {run_id}, cartella {}", cfg.device, cfg.root.display());
    let mut last = now();
    let mut last_flush = last;
    let mut last_script_check = last;
    while !term.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(500));
        let t = now();
        if t - last < TICK.as_secs() as i64 && t >= last {
            continue;
        }
        let locked = session.screen_locked().unwrap_or(false);
        core.lock().unwrap().tick(t, locked);
        last = t;
        if t - last_script_check >= SCRIPT_CHECK_EVERY {
            last_script_check = t;
            if !session.script_loaded().unwrap_or(false) {
                eprintln!("script KWin non caricato: lo ricarico");
                if let Err(e) = session.load_script() {
                    eprintln!("KWin: {e:#}");
                }
            }
        }
        if t - last_flush >= FLUSH_EVERY || locked {
            if let Err(e) = flush(&core, &vault, &cfg, &pk, &run_id, t) {
                eprintln!("salvataggio: {e:#}");
            } else {
                last_flush = t;
            }
        }
    }
    eprintln!("uscita: salvo");
    session.unload_script();
    let t = now();
    core.lock().unwrap().rec.set(None, t);
    flush(&core, &vault, &cfg, &pk, &run_id, t)
}

fn flush(core: &Mutex<Core>, vault: &Vault, cfg: &Config, pk: &glance_core::PublicKey, run_id: &str, t: i64) -> Result<()> {
    // Il lucchetto resta preso durante la scrittura: un giorno si segna come salvato solo se
    // il file è stato scritto, e intanto i callback non lo cambiano.
    let mut g = core.lock().unwrap();
    for (date, spans) in g.rec.flush(t) {
        let offset = Local
            .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
            .earliest()
            .map(|d| d.offset().fix().local_minus_utc() / 60)
            .unwrap_or(0);
        let doc = DayFile {
            format: 1,
            source: SOURCE.into(),
            device: cfg.device.clone(),
            run: run_id.into(),
            date,
            utc_offset_min: offset,
            idle_seconds: cfg.idle_seconds,
            spans: file_spans(spans, offset, local_offset_min),
        };
        let rel = Vault::rel_path(&cfg.device, SOURCE, &format!("{date}_{run_id}"))?;
        vault.write_sealed(pk, &rel, &serde_json::to_vec(&doc)?)?;
        g.rec.saved(date, t);
    }
    Ok(())
}

// ---------------------------------------------------------------- report

fn report(date: Option<&String>, json: bool) -> Result<()> {
    let date: NaiveDate = match date {
        Some(d) => d.parse().with_context(|| tf!("data non valida: {d}", "invalid date: {d}"))?,
        None => Local::now().date_naive(),
    };
    let root = match Config::load() {
        Ok(c) => c.root,
        Err(_) => glance_core::vault::default_share().join("glance"),
    };
    let vault = Vault::new(&root);
    let sk = vault.unlock(&ask_password("Password: ")?)?;
    let suffix = format!("/{SOURCE}/{date}_");
    let mut spans: Vec<(String, Span)> = Vec::new();
    for rel in vault.list()? {
        if !rel.contains(&suffix) {
            continue;
        }
        // Un file illeggibile (es. ancora in sincronizzazione) non blocca il riepilogo degli altri.
        let doc: DayFile = match vault.read_sealed(&sk, &rel).and_then(|p| Ok(serde_json::from_slice(&p)?)) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("saltato {rel}: {e:#}");
                continue;
            }
        };
        spans.extend(doc.spans.into_iter().map(|s| (doc.device.clone(), s.span)));
    }
    spans.sort_by_key(|(_, s)| s.s);
    if json {
        let v: Vec<_> = spans.iter().map(|(d, s)| serde_json::json!({"device": d, "span": s})).collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if spans.is_empty() {
        println!("{}", tf!("Nessun dato per il {date}.", "No data for {date}."));
        return Ok(());
    }
    let mut by_app: BTreeMap<String, i64> = BTreeMap::new();
    let (mut active, mut idle, mut locked) = (0, 0, 0);
    for (_, s) in &spans {
        let d = s.e - s.s;
        match &s.state {
            State::App { app, .. } => {
                active += d;
                *by_app.entry(if app.is_empty() { "(nessuna finestra)".into() } else { app.clone() }).or_default() += d;
            }
            State::Idle => idle += d,
            State::Locked => locked += d,
        }
    }
    let first = Local.timestamp_opt(spans[0].1.s, 0).unwrap().format("%H:%M");
    let lastt = Local.timestamp_opt(spans.last().unwrap().1.e, 0).unwrap().format("%H:%M");
    println!("{}", tf!("{date}  ({first} – {lastt}, {} intervalli)", "{date}  ({first} – {lastt}, {} intervals)", spans.len()));
    println!("{}", tf!("  attivo   {}", "  active   {}", hm(active)));
    println!("{}", tf!("  inattivo {}", "  idle     {}", hm(idle)));
    println!("{}", tf!("  bloccato {}", "  locked   {}", hm(locked)));
    let mut apps: Vec<_> = by_app.into_iter().collect();
    apps.sort_by_key(|(_, d)| -d);
    println!();
    for (app, d) in apps.iter().take(20) {
        println!("  {:>6}  {app}", hm(*d));
    }
    Ok(())
}

fn hm(s: i64) -> String {
    format!("{}h{:02}", s / 3600, (s % 3600) / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D-01: giorno del passaggio all'ora legale (2026-03-29, alle 2:00 da UTC+1 a UTC+2): l'intervallo
    /// delle 01:30 porta `o: 60`, quelli dopo il cambio no (uguali all'offset del file, +120).
    #[test]
    fn offset_per_intervallo_nel_giorno_del_cambio() {
        let cambio = 1_774_746_000; // 2026-03-29 01:00 UTC = 03:00 ora legale
        let at = |t: i64| if t < cambio { 60 } else { 120 };
        let app = || State::App { app: "anki".into(), title: String::new() };
        let spans = vec![Span { s: cambio - 1800, e: cambio - 600, state: app() }, Span { s: cambio + 3600, e: cambio + 7200, state: app() }];
        let out = file_spans(spans, 120, at);
        assert_eq!(out[0].o, Some(60));
        assert_eq!(out[1].o, None);
        let json = serde_json::to_string(&out).unwrap();
        assert!(json.contains(r#""o":60"#) && json.matches(r#""o""#).count() == 1, "{json}");
        let back: Vec<FileSpan> = serde_json::from_str(r#"[{"s":1,"e":2,"k":"idle"}]"#).unwrap();
        assert_eq!(back[0].o, None, "file vecchi senza o");
    }
}
