//! Logica pura: trasforma i cambi di stato (finestra attiva, inattività, blocco) in
//! intervalli `[s, e)` raggruppati per giorno locale. Nessun I/O: si prova con orari finti.

use chrono::{DateTime, Days, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum State {
    /// Al PC e attivo. `app` = desktop file (o classe della finestra); vuoto = nessuna finestra.
    App { app: String, #[serde(default, skip_serializing_if = "String::is_empty")] title: String },
    /// Nessun input da `idle_seconds` (un video in riproduzione con inibizione conta come attivo).
    Idle,
    /// Schermo bloccato.
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub s: i64,
    pub e: i64,
    #[serde(flatten)]
    pub state: State,
}

/// Ingressi correnti; lo stato registrato si calcola da questi.
#[derive(Default, Debug, Clone)]
pub struct Inputs {
    pub window: Option<(String, String)>,
    pub idle_since: Option<i64>,
    pub locked: bool,
    /// Tutti gli schermi spenti: AFK subito, senza aspettare il timeout di inattività.
    pub screen_off: bool,
}

impl Inputs {
    pub fn state(&self) -> State {
        if self.locked {
            State::Locked
        } else if self.idle_since.is_some() || self.screen_off {
            State::Idle
        } else {
            let (app, title) = self.window.clone().unwrap_or_default();
            State::App { app, title }
        }
    }
}

pub struct Recorder<Tz: TimeZone> {
    tz: Tz,
    current: Option<(State, i64)>,
    days: BTreeMap<NaiveDate, Vec<Span>>,
    dirty: BTreeSet<NaiveDate>,
}

impl<Tz: TimeZone> Recorder<Tz> {
    pub fn new(tz: Tz) -> Self {
        Self { tz, current: None, days: BTreeMap::new(), dirty: BTreeSet::new() }
    }

    pub fn date_of(&self, t: i64) -> NaiveDate {
        self.local(t).date_naive()
    }

    fn local(&self, t: i64) -> DateTime<Tz> {
        self.tz.timestamp_opt(t, 0).earliest().expect("timestamp valido")
    }

    /// Primo istante del giorno locale successivo a quello di `t`.
    fn next_midnight(&self, t: i64) -> i64 {
        let next = self.date_of(t).checked_add_days(Days::new(1)).unwrap();
        let naive = next.and_hms_opt(0, 0, 0).unwrap();
        // Con l'ora legale la mezzanotte esiste sempre in Italia; `earliest` copre i casi strani.
        match self.tz.from_local_datetime(&naive).earliest() {
            Some(d) => d.timestamp(),
            None => t + 3600, // mezzanotte inesistente: si riprova un'ora dopo
        }
    }

    /// Nuovo stato a partire da `at`. `None` = non si registra (PC sospeso, tracker fermo).
    /// `at` viene limitato all'inizio dell'intervallo aperto: il passato già chiuso non cambia.
    pub fn set(&mut self, state: Option<State>, at: i64) {
        if self.current.as_ref().map(|c| &c.0) == state.as_ref() {
            return;
        }
        let at = match &self.current {
            Some((_, start)) => at.max(*start),
            None => at,
        };
        self.close(at);
        self.current = state.map(|s| (s, at));
    }

    fn close(&mut self, end: i64) {
        if let Some((state, start)) = self.current.take() {
            self.push_split(state, start, end);
        }
    }

    fn push_split(&mut self, state: State, mut s: i64, e: i64) {
        while s < e {
            let cut = self.next_midnight(s).min(e);
            let day = self.date_of(s);
            let v = self.days.entry(day).or_default();
            match v.last_mut() {
                Some(last) if last.e == s && last.state == state => last.e = cut,
                _ => v.push(Span { s, e: cut, state: state.clone() }),
            }
            self.dirty.insert(day);
            s = cut;
        }
    }

    /// Se l'intervallo aperto è iniziato in un giorno precedente, lo chiude a mezzanotte
    /// e lo riapre: così l'intervallo aperto sta sempre nel giorno di `now`.
    pub fn roll(&mut self, now: i64) {
        while let Some((state, start)) = self.current.clone() {
            let mid = self.next_midnight(start);
            if mid > now {
                break;
            }
            self.close(mid);
            self.current = Some((state, mid));
        }
    }

    /// Giorni da scrivere, con l'intervallo aperto troncato a `now`. Restano da scrivere finché
    /// non si chiama [`Recorder::saved`]: una scrittura fallita non perde niente.
    pub fn flush(&mut self, now: i64) -> Vec<(NaiveDate, Vec<Span>)> {
        self.roll(now);
        if let Some((_, start)) = &self.current && *start < now {
            self.dirty.insert(self.date_of(*start));
        }
        let mut out = Vec::new();
        for day in self.dirty.clone() {
            let mut spans = self.days.get(&day).cloned().unwrap_or_default();
            if let Some((state, start)) = &self.current && *start < now && self.date_of(*start) == day {
                match spans.last_mut() {
                    Some(last) if last.e == *start && last.state == *state => last.e = now,
                    _ => spans.push(Span { s: *start, e: now, state: state.clone() }),
                }
            }
            if spans.is_empty() {
                self.dirty.remove(&day);
            } else {
                out.push((day, spans));
            }
        }
        out
    }

    /// Il giorno `day` restituito da `flush(now)` è stato scritto: non va più riscritto finché
    /// non cambia, e se è passato si dimentica (non cambierà più).
    pub fn saved(&mut self, day: NaiveDate, now: i64) {
        self.dirty.remove(&day);
        if day < self.date_of(now) {
            self.days.remove(&day);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn app(a: &str) -> Option<State> {
        Some(State::App { app: a.into(), title: String::new() })
    }

    // 2026-11-13 00:00 UTC+1
    const D13: i64 = 1_794_524_400;

    fn rec() -> Recorder<FixedOffset> {
        Recorder::new(FixedOffset::east_opt(3600).unwrap())
    }

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn mezzanotte_corretta() {
        let r = rec();
        assert_eq!(r.date_of(D13), d("2026-11-13"));
        assert_eq!(r.date_of(D13 - 1), d("2026-11-12"));
        assert_eq!(r.next_midnight(D13 - 10), D13);
    }

    #[test]
    fn intervalli_base_e_unione() {
        let mut r = rec();
        let t = D13 + 3600;
        r.set(app("firefox"), t);
        r.set(app("firefox"), t + 10); // uguale: nessun nuovo intervallo
        r.set(app("anki"), t + 100);
        r.set(Some(State::Idle), t + 50); // inattivo "dal passato": limitato all'inizio di anki
        let out = r.flush(t + 200);
        assert_eq!(out.len(), 1);
        let spans = &out[0].1;
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!((spans[0].s, spans[0].e), (t, t + 100));
        assert_eq!(spans[1].state, State::Idle);
        assert_eq!((spans[1].s, spans[1].e), (t + 100, t + 200));
    }

    #[test]
    fn inattivo_retroattivo_accorcia_app() {
        let mut r = rec();
        let t = D13 + 3600;
        r.set(app("firefox"), t);
        r.set(Some(State::Idle), t + 400 - 180); // evento a t+400, timeout 180 s
        let spans = &r.flush(t + 400)[0].1;
        assert_eq!(spans[0].e, t + 220);
        assert_eq!(spans[1].state, State::Idle);
    }

    #[test]
    fn divisione_a_mezzanotte() {
        let mut r = rec();
        r.set(app("mpv"), D13 - 600);
        r.set(None, D13 + 600);
        let out = r.flush(D13 + 700);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, d("2026-11-12"));
        assert_eq!((out[0].1[0].s, out[0].1[0].e), (D13 - 600, D13));
        assert_eq!(out[1].0, d("2026-11-13"));
        assert_eq!((out[1].1[0].s, out[1].1[0].e), (D13, D13 + 600));
    }

    #[test]
    fn flush_con_intervallo_aperto_e_roll() {
        let mut r = rec();
        r.set(app("code"), D13 - 100);
        let a = r.flush(D13 - 50);
        assert_eq!(a, vec![(d("2026-11-12"), vec![Span { s: D13 - 100, e: D13 - 50, state: app("code").unwrap() }])]);
        a.iter().for_each(|(day, _)| r.saved(*day, D13 - 50));
        // Passa la mezzanotte senza eventi: il flush scrive la fine di ieri e l'inizio di oggi.
        let b = r.flush(D13 + 30);
        b.iter().for_each(|(day, _)| r.saved(*day, D13 + 30));
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].1, vec![Span { s: D13 - 100, e: D13, state: app("code").unwrap() }]);
        assert_eq!(b[1].1, vec![Span { s: D13, e: D13 + 30, state: app("code").unwrap() }]);
        // Ieri non viene più riscritto.
        let c = r.flush(D13 + 90);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0, d("2026-11-13"));
        assert_eq!(c[0].1[0].e, D13 + 90);
    }

    #[test]
    fn pausa_per_sospensione() {
        let mut r = rec();
        let t = D13 + 3600;
        r.set(app("a"), t);
        r.set(None, t + 60); // sospeso
        r.set(app("a"), t + 3600); // ripreso
        let spans = &r.flush(t + 3700)[0].1;
        assert_eq!(spans.len(), 2, "il buco resta: {spans:?}");
        assert_eq!(spans[0].e, t + 60);
        assert_eq!(spans[1].s, t + 3600);
    }

    #[test]
    fn stato_dagli_ingressi() {
        let mut i = Inputs { window: Some(("a".into(), "t".into())), ..Default::default() };
        assert_eq!(i.state(), State::App { app: "a".into(), title: "t".into() });
        i.screen_off = true;
        assert_eq!(i.state(), State::Idle, "schermo spento = AFK");
        i.screen_off = false;
        i.idle_since = Some(1);
        assert_eq!(i.state(), State::Idle);
        i.locked = true;
        assert_eq!(i.state(), State::Locked);
    }

    #[test]
    fn json_compatto() {
        let s = Span { s: 1, e: 2, state: State::App { app: "x".into(), title: String::new() } };
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"s":1,"e":2,"k":"app","app":"x"}"#);
        let s = Span { s: 1, e: 2, state: State::Locked };
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"s":1,"e":2,"k":"locked"}"#);
    }
}
