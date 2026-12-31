//! glance: dashboard da terminale. Legge i dati condivisi (cifrati e non) e li mostra; si usa tutta
//! con la tastiera o con il mouse. Niente rete.

mod app;
mod avvio;
mod config;
mod data;
mod emotions;
mod calma;
mod esercizi;
mod keys;
mod nomi;
mod quest;
mod series;
#[cfg(test)]
mod tests;
mod ui;

use glance_att::{att, audio, registro, sessione, spazio};
use anyhow::{Context, Result, bail};
use glance_core::{t, tf};
use ratatui::crossterm::event::{self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture};
use ratatui::crossterm::execute;
use std::io::stdout;
use std::path::PathBuf;
use std::time::Duration;

const USAGE_IT: &str = "\
glance — dashboard da terminale

  glance [CARTELLA]   CARTELLA = cartella condivisa (con glance/, macrofalco/, ankidata/, gadgetbridge/);
                      predefinita: quella di glance-tracker, altrimenti ~/share

  glance sessions        sessioni di attention training fatte; con un numero, tutto di quella (1 = l'ultima)
  glance quest export    la Main Quest come testo TOML (in chiaro): `glance quest export > quest.toml`
  glance quest import FILE [--replace]   la rimette nel vault; --replace se ce n'è già una
                      name, unit e tante [[steps]] con name e, se servono, group, weight, done, date, result
  glance boot            il vault si apre da solo a ogni accensione: chiave in /etc/cryptsetup-keys.d (chiede sudo)
  glance boot --remove   torna a chiedere la password

Dentro: ? mostra tutti i tasti, F2 cambia lingua, q esce.";

const USAGE_EN: &str = "\
glance — terminal dashboard

  glance [FOLDER]        FOLDER = shared folder (with glance/, macrofalco/, ankidata/, gadgetbridge/);
                         default: the one used by glance-tracker, otherwise ~/share

  glance sessions        attention training sessions; with a number, everything about that one (1 = the latest)
  glance quest export    the Main Quest as TOML text (not encrypted): `glance quest export > quest.toml`
  glance quest import FILE [--replace]   puts it back in the vault; --replace if there is one already
                         name, unit and many [[steps]] with name and, if needed, group, weight, done, date, result
  glance boot            the vault opens by itself at every boot: key in /etc/cryptsetup-keys.d (asks for sudo)
  glance boot --remove   go back to asking for the password

Inside: ? shows all the keys, F2 switches language, q quits.";

fn main() {
    if let Err(e) = start() {
        eprintln!("{}: {e:#}", t!("errore", "error"));
        std::process::exit(1);
    }
}

fn start() -> Result<()> {
    let prefs = config::Prefs::load();
    glance_core::lang::init(prefs.as_ref().map_or("", |p| &p.language));
    let arg = std::env::args().nth(1);
    let auto = matches!(arg.as_deref(), Some("boot" | "avvio"));
    let sessions = arg.as_deref() == Some("sessions");
    let quest = arg.as_deref() == Some("quest");
    let arg = arg.filter(|_| !auto && !sessions && !quest);
    if arg.as_deref().is_some_and(|a| a.starts_with('-')) {
        println!("{}", t!(USAGE_IT, USAGE_EN));
        return Ok(());
    }
    let tracker = config::tracker()?;
    let base = match (arg, &tracker) {
        (Some(a), _) => PathBuf::from(a),
        (None, Some(t)) => t.root.parent().map(PathBuf::from).unwrap_or_else(|| t.root.clone()),
        (None, None) => glance_core::vault::default_share(),
    };
    if !base.is_dir() {
        bail!(tf!("la cartella {} non esiste", "the folder {} does not exist", base.display()));
    }
    if auto {
        return avvio::run(&base, std::env::args().nth(2).as_deref() .is_some_and(|a| a == "--remove" || a == "--togli"));
    }
    if sessions {
        let which = std::env::args().nth(2).map(|a| a.parse().context(t!("serve un numero", "a number is needed"))).transpose()?;
        let vault = glance_core::Vault::new(base.join("glance"));
        let sk = secret(&vault)?;
        return registro::print(&vault, &sk, which);
    }
    // Si scrive solo nella cartella per cui il tracker è configurato.
    let tracker = tracker.filter(|t| t.root == base.join("glance"));
    if quest {
        return quest_file(&glance_core::Vault::new(base.join("glance")), tracker, std::env::args().skip(2).collect());
    }
    let (prefs, bad_prefs) = match prefs {
        Ok(p) => (p, None),
        Err(e) => (config::Prefs::default(), Some(e)),
    };
    // Vault già aperto da quando il PC è acceso: niente password.
    let sk = glance_core::Vault::new(base.join("glance")).public_key().ok().and_then(|pk| keys::recall(&pk));
    let open = sk.as_ref().map(|k| k.public());
    let (tx, rx) = data::spawn(base.clone(), sk, true);
    let mut app = app::App::new(base, tracker, prefs, bad_prefs.is_none(), tx, open);
    if let Some(e) = bad_prefs {
        app.say(&tf!("preferenze ignorate: {e:#}", "preferences ignored: {e:#}"), true);
    }
    // Solo per le prove, come in glance-tracker.
    if app.lock == app::Lock::Asking && let Ok(p) = std::env::var("GLANCE_PASSWORD") {
        app.unlock(p);
    }

    // `init` ripristina il terminale anche in caso di panic; il mouse va spento a parte.
    let mut term = ratatui::init();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
        hook(i);
    }));
    let r = execute!(stdout(), EnableMouseCapture, EnableBracketedPaste).map_err(Into::into).and_then(|_| run(&mut term, &mut app, &rx));
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
    r
}

/// La chiave del vault: quella ricordata, o dalla password.
fn secret(vault: &glance_core::Vault) -> Result<glance_core::SecretKey> {
    if let Some(k) = vault.public_key().ok().and_then(|pk| keys::recall(&pk)) {
        return Ok(k);
    }
    let pw = std::env::var("GLANCE_PASSWORD").or_else(|_| rpassword::prompt_password(t!("Password del vault: ", "Vault password: ")))?;
    vault.unlock(&pw)
}

/// `glance quest export` e `glance quest import FILE [--replace]`.
fn quest_file(vault: &glance_core::Vault, tracker: Option<config::Tracker>, args: Vec<String>) -> Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (file, replace) = match args[..] {
        ["export"] => {
            let q = glance_data::quest::load(vault, &secret(vault)?)?.unwrap_or_else(glance_data::quest::Quest::new);
            print!("{}", quest::to_text(&q)?);
            return Ok(());
        }
        ["import", file] => (file, false),
        ["import", file, "--replace"] | ["import", "--replace", file] => (file, true),
        _ => bail!(t!("uso: glance quest export | glance quest import FILE [--replace]", "usage: glance quest export | glance quest import FILE [--replace]")),
    };
    let mut q = quest::from_text(&std::fs::read_to_string(file).with_context(|| file.to_string())?)?;
    let t = tracker.context(t!("per scrivere serve il dispositivo: esegui `glance-tracker init`", "writing needs a device: run `glance-tracker init`"))?;
    let pk = vault.public_key()?;
    if t.public_key != pk.to_hex() {
        bail!(t!("la chiave del vault non è quella configurata sul PC: non scrivo", "the vault key is not the one configured on this PC: not writing"));
    }
    let old = glance_data::quest::load(vault, &secret(vault)?)?;
    if !replace && old.as_ref().is_some_and(|o| !o.is_empty()) {
        bail!(t!("c'è già una Main Quest: per sostituirla aggiungi --replace", "there is a Main Quest already: add --replace to overwrite it"));
    }
    q.updated = app::quest_stamp(old.map_or(0, |o| o.updated));
    glance_data::quest::save(vault, &pk, &t.device, &q)?;
    println!("{}", tf!("Main Quest salvata: {} tappe", "Main Quest saved: {} steps", q.steps.len()));
    Ok(())
}

fn run(term: &mut ratatui::DefaultTerminal, app: &mut app::App, rx: &std::sync::mpsc::Receiver<data::Msg>) -> Result<()> {
    let mut dirty = true;
    while !app.quit {
        while let Ok(m) = rx.try_recv() {
            app.on_msg(m);
            dirty = true;
        }
        dirty |= app.tick();
        if dirty {
            term.draw(|f| ui::draw(f, app))?;
            dirty = false;
        }
        // In attesa di dati si controlla spesso, a riposo quasi mai.
        if event::poll(Duration::from_millis(if app.loading { 20 } else if app.ex.active() { 100 } else { 500 }))? {
            dirty |= app.on_event(event::read()?);
            // Eventi già in coda (rotella, trascinamento): un solo ridisegno per tutti.
            while !app.quit && event::poll(Duration::ZERO)? {
                dirty |= app.on_event(event::read()?);
            }
        }
    }
    Ok(())
}
