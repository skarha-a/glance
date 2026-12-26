//! Lingua dei programmi del PC: inglese o italiano. Segue il sistema (`LC_ALL`, `LC_MESSAGES`, `LANG`) se la
//! dashboard non ne ha scelta una (`language` in `dashboard.toml`). Senza `init` (app Android) resta l'italiano.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);
thread_local!(static HERE: Cell<Option<bool>> = const { Cell::new(None) });

pub fn en() -> bool {
    HERE.get().unwrap_or_else(|| ENGLISH.load(Relaxed))
}

/// `choice`: "it", "en" o altro (= quella del sistema).
pub fn init(choice: &str) {
    let english = match choice {
        "it" => false,
        "en" => true,
        _ => !system(|k| std::env::var(k).ok()).starts_with("it"),
    };
    if HERE.get().is_some() {
        return set_here(english);
    }
    ENGLISH.store(english, Relaxed);
}

/// Solo per questo thread (nei test girano insieme prove in lingue diverse).
pub fn set_here(english: bool) {
    HERE.set(Some(english));
}

/// Esegue `f` in una lingua precisa (la voce dell'esercizio può averne una diversa dall'interfaccia).
pub fn with<T>(english: bool, f: impl FnOnce() -> T) -> T {
    let before = HERE.replace(Some(english));
    let r = f();
    HERE.set(before);
    r
}

fn system(var: impl Fn(&str) -> Option<String>) -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| var(k)).find(|v| !v.is_empty()).unwrap_or_default()
}

/// Testo nella lingua scelta: `t!("italiano", "english")`.
#[macro_export]
macro_rules! t {
    ($it:expr, $en:expr $(,)?) => {
        if $crate::lang::en() { $en } else { $it }
    };
}

/// Come `format!`, con i due testi: `tf!("ciao {}", "hello {}", nome)`.
#[macro_export]
macro_rules! tf {
    ($it:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::lang::en() { format!($en $(, $a)*) } else { format!($it $(, $a)*) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn lingua_del_sistema() {
        let s = |v: &[(&str, &str)]| super::system(|k| v.iter().find(|x| x.0 == k).map(|x| x.1.to_string()));
        assert_eq!(s(&[("LANG", "it_IT.UTF-8")]), "it_IT.UTF-8");
        assert_eq!(s(&[("LANG", "it_IT.UTF-8"), ("LC_ALL", ""), ("LC_MESSAGES", "en_US.UTF-8")]), "en_US.UTF-8");
        assert_eq!(s(&[]), "");
        let n = 3;
        super::set_here(true);
        assert_eq!((t!("sì", "yes"), tf!("{n} giorni {}", "{n} days {}", 1)), ("yes", "3 days 1".to_string()));
        super::set_here(false);
        assert_eq!(t!("sì", "yes"), "sì");
        assert_eq!((super::with(true, || t!("sì", "yes")), t!("sì", "yes")), ("yes", "sì"));
    }
}
