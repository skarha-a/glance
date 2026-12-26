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
  glance boot            il vault si apre da solo a ogni accensione: chiave in /etc/cryptsetup-keys.d (chiede sudo)
  glance boot --remove   torna a chiedere la password

Dentro: ? mostra tutti i tasti, F2 cambia lingua, q esce.";

const USAGE_EN: &str = "\
glance — terminal dashboard

  glance [FOLDER]        FOLDER = shared folder (with glance/, macrofalco/, ankidata/, gadgetbridge/);
                         default: the one used by glance-tracker, otherwise ~/share

  glance sessions        attention training sessions; with a number, everything about that one (1 = the latest)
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
    let arg = arg.filter(|_| !auto && !sessions);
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
        let sk = match vault.public_key().ok().and_then(|pk| keys::recall(&pk)) {
            Some(k) => k,
            None => {
                let pw = std::env::var("GLANCE_PASSWORD").or_else(|_| rpassword::prompt_password(t!("Password del vault: ", "Vault password: ")))?;
                vault.unlock(&pw)?
            }
        };
        return registro::print(&vault, &sk, which);
    }
    // Si scrive solo nella cartella per cui il tracker è configurato.
    let tracker = tracker.filter(|t| t.root == base.join("glance"));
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
