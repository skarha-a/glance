//! Stato della dashboard e comandi. Tastiera e mouse passano dalle stesse azioni ([`Act`]): il disegno
//! registra le zone cliccabili, un clic esegue l'azione della zona.

use crate::nomi;
use glance_core::{t, tf};
use crate::config::{Prefs, Tracker};
use crate::data::{Msg, Req, Snap};
use crate::esercizi::{self, ExAct, Exercises};
use crate::quest::{self, QAct};
use crate::series::{Period, back, day_name, format_day};
use chrono::{Days, NaiveDate};
use glance_core::{PublicKey, Vault};
use glance_data::Metric;
use glance_data::charts::{self, Chart};
use glance_data::custom::{self, Def, Value};
use glance_data::quest::Quest;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Metriche insieme nel grafico: quanti sono i colori distinguibili.
pub const MAX_CHART: usize = 6;
/// Lunghezza massima del nome di un grafico.
const MAX_NAME: usize = 40;
const RELOAD_EVERY: Duration = Duration::from_secs(60);
const STATUS_FOR: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Quest,
    Today,
    Charts,
    Values,
    Diary,
    Exercises,
}

impl Tab {
    pub const ALL: [(Tab, char); 6] =
        [(Tab::Quest, 'm'), (Tab::Today, 'o'), (Tab::Charts, 'g'), (Tab::Values, 'v'), (Tab::Diary, 'd'), (Tab::Exercises, 'e')];

    /// Comincia con la lettera del tasto in tutte e due le lingue.
    pub fn name(self) -> &'static str {
        match self {
            Tab::Quest => "Main Quest",
            Tab::Today => t!("Oggi", "Overview"),
            Tab::Charts => t!("Grafici", "Graphs"),
            Tab::Values => t!("Valori", "Values"),
            Tab::Diary => t!("Diario", "Diary"),
            Tab::Exercises => t!("Esercizi", "Exercises"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Tab(Tab),
    Period(Period),
    Quit,
    Help,
    /// Passa dall'italiano all'inglese e viceversa.
    Language,
    Reload,
    /// Mostra la richiesta della password.
    AskPassword,
    SkipPassword,
    SendPassword,
    /// Chiude il vault: la prossima volta serve di nuovo la password.
    CloseVault,
    /// Riquadro: il suo grafico si vede a destra.
    Tile(usize),
    /// Apre quel grafico nella scheda Grafici, dove si modifica.
    OpenTile(usize),
    /// Grafico prima o dopo, fra i riquadri di Oggi.
    NextChart(isize),
    /// Chiede il nome di un grafico nuovo.
    NewChart,
    /// Chiede il nuovo nome del grafico scelto.
    Rename,
    SaveName,
    CancelName,
    /// Elimina il grafico scelto (o toglie la ★): la prima volta chiede conferma.
    DeleteChart,
    /// Quel grafico del telefono.
    GoChart(usize),
    /// Riga dell'elenco dei grafici: mette/toglie la metrica o apre/chiude la categoria.
    Row(usize),
    Favorite(usize),
    Search,
    /// Giorno evidenziato, dalla colonna toccata.
    Chart(Rect),
    EntryDay(i64),
    /// Valore toccato (metrica, valore): salva; ritoccare quello già scelto lo toglie.
    Pick(usize, f64),
    Step(usize, f64),
    Edit(usize),
    Save(usize),
    Remove(usize),
    Undo,
    Ex(ExAct),
    Quest(QAct),
    /// Zona che copre quelle sotto senza fare niente.
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Row {
    Group { name: String, open: bool, count: usize },
    Metric(usize),
}

/// Un grafico: un riquadro della scheda Oggi, e quello che si modifica in Grafici.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Id del grafico condiviso o della metrica preferita.
    pub key: String,
    pub title: String,
    /// Id delle metriche, anche di quelle che ora non hanno dati.
    pub ids: Vec<String>,
    pub from: From,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    /// Posto fra i grafici condivisi col telefono.
    Phone(usize),
    /// Posto fra quelli fatti su questo PC.
    Here(usize),
    /// Metrica preferita (★).
    Star,
}

/// Nome che si sta scrivendo.
pub struct Naming {
    /// Riquadro da rinominare; `None` = grafico nuovo.
    pub key: Option<String>,
    pub text: String,
}

#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Lock {
    NoVault,
    Asking,
    Opening,
    Skipped,
    Open,
}

/// Ultima modifica ai valori, per annullarla.
struct Undo {
    def: Def,
    date: NaiveDate,
    old: Option<f64>,
}

pub struct App {
    pub base: PathBuf,
    tracker: Option<Tracker>,
    pub prefs: Prefs,
    /// Falso se le preferenze non si sono lette: non si sovrascrive un file rovinato.
    save_prefs: bool,
    tx: Sender<Req>,
    request: u64,
    pub loading: bool,
    last_load: Instant,

    pub snap: Option<Snap>,
    pub lock: Lock,
    pub password: String,
    pub password_error: String,
    pk: Option<PublicKey>,

    pub tab: Tab,
    pub tile: usize,
    pub row: usize,
    pub filter: String,
    pub searching: bool,
    /// Giorno evidenziato nel grafico (`None` = oggi).
    pub cursor: Option<NaiveDate>,
    /// Giorni indietro del giorno d'inserimento.
    pub entry_back: i64,
    pub value: usize,
    /// Valore scelto con le frecce ma non ancora salvato.
    pub pending: Option<f64>,
    /// Numero che si sta scrivendo.
    pub edit: Option<String>,
    undo: Option<Undo>,
    pub diary: usize,
    pub ex: Exercises,
    pub quest: quest::State,
    pub help: bool,
    pub naming: Option<Naming>,
    /// Riquadro di cui si è chiesta l'eliminazione: un altro canc subito dopo la conferma.
    deleting: Option<String>,
    pub status: Option<(String, bool, Instant)>,
    pub hits: Vec<(Rect, Act)>,
    pub quit: bool,
}

impl App {
    /// `open`: chiave pubblica del vault, se la sua chiave privata è già nel thread dei dati.
    pub fn new(base: PathBuf, tracker: Option<Tracker>, prefs: Prefs, save_prefs: bool, tx: Sender<Req>, open: Option<PublicKey>) -> Self {
        let lock = if open.is_some() { Lock::Open } else if Vault::new(base.join("glance")).exists() { Lock::Asking } else { Lock::NoVault };
        let mut a = Self {
            base, tracker, prefs, save_prefs, tx, lock,
            request: 0, loading: false, last_load: Instant::now(),
            snap: None, password: String::new(), password_error: String::new(), pk: open,
            tab: Tab::Quest, tile: 0, row: 0, filter: String::new(), searching: false, cursor: None,
            entry_back: 0, value: 0, pending: None, edit: None, undo: None, diary: 0, ex: Exercises::default(), quest: Default::default(), help: false, naming: None, deleting: None, status: None, hits: vec![], quit: false,
        };
        a.ex.vault = a.base.join("glance");
        a.ex.sink = a.tracker.as_ref().map(|t| crate::registro::Sink { root: t.root.clone(), device: t.device.clone(), public_key: t.public_key.clone() });
        a.reload();
        a
    }

    // ------------------------------------------------------------ dati

    pub fn reload(&mut self) {
        self.request += 1;
        self.last_load = Instant::now();
        self.loading = self.tx.send(Req::Load(self.request)).is_ok();
        if !self.loading {
            self.say(t!("la lettura dei dati si è interrotta: riavvia glance", "reading the data stopped: restart glance"), true);
        }
    }

    pub fn unlock(&mut self, password: String) {
        if password.is_empty() {
            return;
        }
        self.request += 1;
        self.password_error.clear();
        self.lock = Lock::Opening;
        self.loading = self.tx.send(Req::Unlock(password, self.request)).is_ok();
    }

    pub fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::LockFailed(e) => self.say(&tf!("vault chiuso, ma la chiave è ancora in memoria: {e}", "vault closed, but the key is still in memory: {e}"), true),
            Msg::Unlocked(pk, warn) => {
                if let Some(e) = warn {
                    self.say(&tf!("la password servirà anche la prossima volta: {e}", "the password will be needed next time too: {e}"), true);
                }
                self.lock = Lock::Open;
                self.pk = Some(pk);
            }
            Msg::WrongPassword(e) => {
                self.loading = false;
                self.lock = Lock::Asking;
                self.password_error = e;
            }
            // Una risposta superata (nel frattempo si è salvato un valore) farebbe ricomparire il dato vecchio.
            Msg::Data(n, s) if n == self.request => {
                self.loading = false;
                if let Some(e) = s.errors.first() {
                    self.say(&tf!("non letto: {e}", "not read: {e}"), true);
                }
                let before = self.current();
                // Appena letta, la quest parte dalla prossima tappa.
                let fresh = self.snap.as_ref().is_none_or(|s| s.quest.is_none());
                if let Some(i) = s.quest.as_ref().filter(|_| fresh).and_then(quest::next) {
                    self.quest.sel = i;
                }
                self.snap = Some(*s);
                self.keep_tile(before);
            }
            Msg::Data(..) => {}
        }
    }

    /// Da chiamare a ogni giro; vero se serve ridisegnare.
    pub fn tick(&mut self) -> bool {
        if !self.loading && self.lock != Lock::Opening && self.last_load.elapsed() > RELOAD_EVERY {
            self.reload();
        }
        if self.status.as_ref().is_some_and(|s| s.2.elapsed() > STATUS_FOR) {
            self.status = None;
            return true;
        }
        if self.ex.active() {
            if let Some((s, error)) = self.ex.tick(self.prefs.att.volume) {
                self.say(&s, error);
                // I minuti appena fatti si vedono subito.
                self.reload();
            }
            return true;
        }
        false
    }

    pub fn say(&mut self, s: &str, error: bool) {
        self.status = Some((s.into(), error, Instant::now()));
    }

    pub fn today(&self) -> NaiveDate {
        self.snap.as_ref().map_or_else(glance_data::today, |s| s.today)
    }

    pub fn metrics(&self) -> &[Metric] {
        self.snap.as_ref().map_or(&[], |s| &s.metrics)
    }

    pub fn defs(&self) -> &[Def] {
        self.snap.as_ref().map_or(&[], |s| &s.defs)
    }

    pub fn find(&self, id: &str) -> Option<&Metric> {
        self.metrics().iter().find(|m| m.id == id)
    }

    /// Riquadri della scheda Oggi: i grafici del telefono (se condivisi), quelli di questo PC, poi le metriche preferite che non ci sono già,
    /// ognuna con quelle che le si sono aggiunte.
    pub fn tiles(&self) -> Vec<Tile> {
        let shared = self.shared();
        let own = &self.prefs.charts;
        let tile = |c: &Chart, from| Tile { key: c.id.clone(), title: c.name.clone(), ids: c.metrics.clone(), from };
        let mut out: Vec<Tile> = shared.iter().enumerate().map(|(i, c)| tile(c, From::Phone(i))).collect();
        out.extend(own.iter().enumerate().map(|(i, c)| tile(c, From::Here(i))));
        for id in self.prefs.favorites.iter().filter(|id| !shared.iter().chain(own).any(|c| c.metrics.contains(id))) {
            if let Some(m) = self.find(id).filter(|m| !m.days.is_empty()) {
                let ids = self.prefs.tiles.get(id).cloned().unwrap_or_else(|| vec![id.clone()]);
                let title = self.prefs.names.get(id).cloned().unwrap_or_else(|| nomi::metric(m));
                out.push(Tile { key: id.clone(), title, ids, from: From::Star });
            }
        }
        out
    }

    /// Metriche di un riquadro (gli id senza dati, es. a vault chiuso, si saltano ma restano scelti).
    pub fn metrics_of(&self, ids: &[String]) -> Vec<&Metric> {
        ids.iter().filter_map(|id| self.find(id)).filter(|m| !m.days.is_empty()).take(MAX_CHART).collect()
    }

    /// Il riquadro scelto in Oggi, che è anche il grafico aperto in Grafici.
    pub fn current(&self) -> Option<Tile> {
        self.tiles().into_iter().nth(self.tile)
    }

    /// Dopo un cambio dell'elenco dei riquadri: lo stesso di prima, se c'è ancora.
    fn keep_tile(&mut self, before: Option<Tile>) {
        if let Some(i) = before.and_then(|b| self.tiles().iter().position(|t| t.key == b.key)) {
            self.tile = i;
        }
        self.clamp();
    }

    /// Metriche del grafico aperto.
    pub fn charted(&self) -> Vec<&Metric> {
        self.metrics_of(&self.chart_ids())
    }

    /// Grafici condivisi col telefono (vuoto se l'opzione è spenta).
    pub fn shared(&self) -> &[Chart] {
        self.snap.as_ref().and_then(|s| s.charts.as_ref()).map_or(&[], |d| &d.charts)
    }

    fn chart_ids(&self) -> Vec<String> {
        self.current().map_or_else(|| self.prefs.chart.clone(), |t| t.ids)
    }

    /// Cambia le metriche del grafico aperto.
    fn edit_chart(&mut self, f: impl FnOnce(&mut Vec<String>)) {
        match self.current() {
            Some(t) => self.edit_tile(t, |_, ids| f(ids)),
            None => {
                // Nessun riquadro: un grafico libero.
                f(&mut self.prefs.chart);
                self.store_prefs();
            }
        }
    }

    /// Cambia nome e metriche di un riquadro, dove sono scritti: telefono, questo PC o metrica preferita.
    fn edit_tile(&mut self, mut t: Tile, f: impl FnOnce(&mut String, &mut Vec<String>)) {
        match t.from {
            From::Phone(i) => {
                self.edit_shared(|c| {
                    if let Some(c) = c.get_mut(i) {
                        f(&mut c.name, &mut c.metrics);
                    }
                });
                return;
            }
            From::Here(i) => {
                if let Some(c) = self.prefs.charts.get_mut(i) {
                    f(&mut c.name, &mut c.metrics);
                }
            }
            From::Star => {
                let original = self.find(&t.key).map(nomi::metric);
                f(&mut t.title, &mut t.ids);
                if original.as_ref() == Some(&t.title) {
                    self.prefs.names.remove(&t.key);
                } else {
                    self.prefs.names.insert(t.key.clone(), t.title.clone());
                }
                // La metrica del riquadro resta.
                if !t.ids.contains(&t.key) {
                    t.ids.insert(0, t.key.clone());
                    self.say(&tf!("{} resta: per togliere il riquadro usa f", "{} stays: use f to remove the tile", t.title), false);
                }
                if t.ids.len() == 1 {
                    self.prefs.tiles.remove(&t.key);
                } else {
                    self.prefs.tiles.insert(t.key, t.ids);
                }
            }
        }
        self.store_prefs();
    }

    /// Cambia i grafici condivisi: si scrivono nel vault e il telefono si allinea. Falso se non si è potuto.
    fn edit_shared(&mut self, f: impl FnOnce(&mut Vec<Chart>)) -> bool {
        let Some(mut d) = self.snap.as_ref().and_then(|s| s.charts.clone()) else { return false };
        f(&mut d.charts);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        d.updated = now.max(d.updated + 1);
        let saved = self.writer().and_then(|(v, pk, dev)| charts::save(&v, &pk, &dev, &d).map_err(|e| format!("{e:#}")));
        match saved {
            Ok(()) => {
                if let Some(s) = &mut self.snap {
                    s.charts = Some(d);
                }
                self.reload();
                true
            }
            Err(e) => {
                self.say(&tf!("grafico non salvato: {e}", "graph not saved: {e}"), true);
                false
            }
        }
    }

    /// Scrive la Main Quest nel vault; si vede subito. Falso se non si è potuto.
    pub fn save_quest(&mut self, mut q: Quest) -> bool {
        let seen = self.snap.as_ref().and_then(|s| s.quest.as_ref()).map_or(0, |q| q.updated);
        q.updated = quest_stamp(seen);
        let known = self.snap.as_ref().map(|s| s.quest_stamp.clone()).unwrap_or_default();
        let saved = self.writer().and_then(|(v, pk, dev)| {
            let err = |e: anyhow::Error| format!("{e:#}");
            // Cambiata intanto dal telefono: scrivere adesso cancellerebbe quella modifica.
            if glance_data::quest::stamp(&v).map_err(err)? != known {
                self.reload();
                return Err(t!("è appena cambiata su un altro dispositivo, l'ho riletta: riprova", "it has just changed on another device and was read again: try once more").into());
            }
            glance_data::quest::save(&v, &pk, &dev, &q).map_err(err)?;
            glance_data::quest::stamp(&v).map_err(err)
        });
        match saved {
            Ok(stamp) => {
                if let Some(s) = &mut self.snap {
                    (s.quest, s.quest_stamp) = (Some(q), stamp);
                }
                self.reload();
                true
            }
            Err(e) => {
                self.say(&tf!("non salvato: {e}", "not saved: {e}"), true);
                false
            }
        }
    }

    /// Nome confermato: rinomina, o crea il grafico e lo apre in Grafici per metterci le metriche.
    fn save_name(&mut self, n: Naming) {
        let name = n.text.trim().to_string();
        if let Some(key) = n.key {
            let Some(t) = self.tiles().into_iter().find(|t| t.key == key) else { return };
            // Vuoto: una metrica torna al suo nome, un grafico tiene quello che ha.
            let original = if t.from == From::Star { self.find(&key).map(nomi::metric) } else { None };
            let name = if name.is_empty() { original.unwrap_or_else(|| t.title.clone()) } else { name };
            return self.edit_tile(t, |title, _| *title = name);
        }
        let tiles = self.tiles();
        let (phone, here) = (self.shared().len(), self.prefs.charts.len());
        let name = if name.is_empty() { tf!("Grafico {}", "Graph {}", phone + here + 1) } else { name };
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
        let id = loop {
            let id = format!("c{:06x}", seed & 0xff_ffff);
            if !tiles.iter().any(|t| t.key == id) {
                break id;
            }
            seed += 1;
        };
        let c = Chart { id: id.clone(), name, metrics: vec![] };
        // Con i grafici condivisi nasce anche sul telefono.
        if self.snap.as_ref().is_some_and(|s| s.charts.is_some()) {
            if !self.edit_shared(|all| all.push(c)) {
                return;
            }
        } else {
            self.prefs.charts.push(c);
            self.store_prefs();
        }
        if let Some(i) = self.tiles().iter().position(|t| t.key == id) {
            self.act(Act::OpenTile(i), Position::default());
        }
    }

    fn delete_chart(&mut self) {
        let Some(t) = self.current() else { return };
        if matches!(t.from, From::Phone(_)) && self.shared().len() == 1 {
            return self.say(t!("è l'unico grafico del telefono: non si può eliminare", "it is the phone's only graph: it can't be deleted"), true);
        }
        if self.deleting.take().as_ref() != Some(&t.key) {
            let s = match t.from {
                From::Phone(_) => tf!("elimino «{}» anche dal telefono? canc di nuovo per confermare", "delete \"{}\" from the phone too? del again to confirm", t.title),
                From::Here(_) => tf!("elimino «{}»? canc di nuovo per confermare", "delete \"{}\"? del again to confirm", t.title),
                From::Star => tf!("tolgo il riquadro «{}»? canc di nuovo per confermare", "remove the tile \"{}\"? del again to confirm", t.title),
            };
            self.say(&s, true);
            self.deleting = Some(t.key);
            return;
        }
        match t.from {
            From::Phone(i) => {
                if !self.edit_shared(|c| drop(c.remove(i))) {
                    return;
                }
            }
            From::Here(i) => drop(self.prefs.charts.remove(i)),
            From::Star => {
                self.prefs.favorites.retain(|f| *f != t.key);
                self.prefs.names.remove(&t.key);
                self.prefs.tiles.remove(&t.key);
            }
        }
        self.clamp();
        self.store_prefs();
        self.say(&tf!("«{}» eliminato", "\"{}\" deleted", t.title), false);
    }

    /// Righe dell'elenco: categorie con le loro metriche; con una ricerca tutte aperte e solo quelle trovate.
    pub fn rows(&self) -> Vec<Row> {
        let needle = self.filter.trim().to_lowercase();
        let mut groups: Vec<(&str, Vec<usize>)> = vec![];
        for (i, m) in self.metrics().iter().enumerate() {
            // Gli esercizi si possono mettere in un grafico anche prima di averli fatti.
            if m.days.is_empty() && m.group != "Esercizi" || !(needle.is_empty() || nomi::metric(m).to_lowercase().contains(&needle) || nomi::group(&m.group).to_lowercase().contains(&needle)) {
                continue;
            }
            match groups.iter_mut().find(|g| g.0 == m.group) {
                Some(g) => g.1.push(i),
                None => groups.push((&m.group, vec![i])),
            }
        }
        // Prima lo studio e le voci personali, poi il resto; i cibi (tantissimi) in fondo.
        const ORDER: [&str; 10] = ["Esercizi", "Sonno", "Salute", "Alimentazione", "PC", "Telefono", "Movimento", "Allenamento", "Corpo", "Emozioni"];
        groups.sort_by_key(|(name, ms)| match *name {
            "Studio" => 0,
            "Cibi" => 99,
            _ if ms.iter().any(|i| self.metrics()[*i].id.starts_with("custom.")) => 1,
            n => ORDER.iter().position(|o| *o == n).map_or(50, |i| i + 2),
        });
        let mut out = vec![];
        for (name, ms) in groups {
            let open = !needle.is_empty() || !self.prefs.closed.iter().any(|c| c == name);
            out.push(Row::Group { name: name.into(), open, count: ms.len() });
            if open {
                out.extend(ms.into_iter().map(Row::Metric));
            }
        }
        out
    }

    pub fn entry_day(&self) -> NaiveDate {
        back(self.today(), self.entry_back)
    }

    /// Giorno a cui si riferisce il valore inserito (alcune metriche valgono per il giorno prima).
    pub fn value_day(&self, d: &Def) -> NaiveDate {
        back(self.entry_day(), d.lag as i64)
    }

    pub fn stored(&self, d: &Def) -> Option<f64> {
        self.find(&format!("custom.{}", d.id))?.days.get(&self.value_day(d)).copied()
    }

    /// Valori personali che mancano per oggi.
    pub fn missing(&self) -> usize {
        let t = self.today();
        self.defs()
            .iter()
            .filter(|d| self.find(&format!("custom.{}", d.id)).is_none_or(|m| !m.days.contains_key(&back(t, d.lag as i64))))
            .count()
    }

    fn clamp(&mut self) {
        self.tile = self.tile.min(self.tiles().len().saturating_sub(1));
        self.row = self.row.min(self.rows().len().saturating_sub(1));
        let n = self.defs().len().saturating_sub(1);
        if self.value > n {
            self.value = n;
            self.pending = None;
            self.edit = None;
        }
        self.diary = self.diary.min(self.snap.as_ref().map_or(0, |s| s.events.len()).saturating_sub(1));
    }

    pub fn store_prefs(&mut self) {
        if self.save_prefs && let Err(e) = self.prefs.save() {
            self.say(&tf!("preferenze non salvate: {e:#}", "preferences not saved: {e:#}"), true);
        }
    }

    // ------------------------------------------------------------ valori

    /// Dove e con che chiave si scrive: solo la cartella di questo dispositivo e solo se il vault è quello giusto.
    fn writer(&self) -> Result<(Vault, PublicKey, String), String> {
        let (Some(t), Some(pk)) = (&self.tracker, &self.pk) else {
            return Err(t!("per scrivere serve il dispositivo: esegui `glance-tracker init`", "writing needs a device: run `glance-tracker init`").into());
        };
        if t.public_key != pk.to_hex() {
            return Err(t!("la chiave del vault non è quella configurata sul PC: non scrivo", "the vault key is not the one configured on this PC: not writing").into());
        }
        Ok((Vault::new(self.base.join("glance")), *pk, t.device.clone()))
    }

    /// Scrive (o toglie, con `None`) il valore di un giorno.
    fn write(&mut self, def: &Def, date: NaiveDate, v: Option<f64>) -> Result<(), String> {
        let (vault, pk, device) = self.writer()?;
        let r = match v {
            Some(value) => {
                let updated = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                custom::save_value(&vault, &pk, &device, def, &Value { metric: def.id.clone(), date, value, updated })
            }
            None => custom::delete_value(&vault, &def.id, date),
        };
        r.map_err(|e| format!("{e:#}"))?;
        // Si vede subito; la rilettura conferma.
        if let Some(m) = self.snap.as_mut().and_then(|s| s.metrics.iter_mut().find(|m| m.id == format!("custom.{}", def.id))) {
            match v {
                Some(v) => m.days.insert(date, v),
                None => m.days.remove(&date),
            };
        }
        self.reload();
        Ok(())
    }

    fn set(&mut self, i: usize, v: Option<f64>) {
        let Some(def) = self.defs().get(i).cloned() else { return };
        let (date, old) = (self.value_day(&def), self.stored(&def));
        (self.pending, self.edit) = (None, None);
        if v == old {
            return;
        }
        match self.write(&def, date, v) {
            Ok(()) => {
                let m = def.to_metric();
                let when = day_name(date, self.today());
                let text = match (v, old) {
                    (Some(v), _) => tf!("{} ({when}): {} salvato · u annulla", "{} ({when}): {} saved · u undo", nomi::metric(&m), format_day(&m, v)),
                    (None, Some(o)) => tf!("{} ({when}): tolto {} · u annulla", "{} ({when}): removed {} · u undo", nomi::metric(&m), format_day(&m, o)),
                    (None, None) => String::new(),
                };
                self.undo = Some(Undo { def, date, old });
                self.say(&text, false);
            }
            Err(e) => self.say(&tf!("non salvato: {e}", "not saved: {e}"), true),
        }
    }

    fn step_value(&mut self, i: usize, by: f64) {
        let Some(d) = self.defs().get(i).cloned() else { return };
        let step = match d.kind.as_str() {
            "percent" => 5.0,
            "number" => 10f64.powi(-(d.decimals as i32)),
            _ => 1.0,
        };
        // Si parte dal valore del giorno o, se manca, dall'ultimo inserito prima.
        let last = || self.find(&format!("custom.{}", d.id)).and_then(|m| m.days.range(..self.value_day(&d)).next_back()).map(|(_, v)| *v);
        let v = match self.pending.or_else(|| self.stored(&d)) {
            Some(v) => v + by * step,
            None => last().unwrap_or(if d.kind == "scale" { 5.0 } else { 0.0 }),
        };
        let v = match d.kind.as_str() {
            "scale" => v.round().clamp(1.0, 10.0),
            "yesno" => v.round().clamp(0.0, 1.0),
            "percent" => v.clamp(0.0, 100.0),
            _ => v.max(0.0),
        };
        // Via gli errori di arrotondamento di 0,1 + 0,2.
        self.pending = Some((v * 1e6).round() / 1e6);
    }

    fn save_current(&mut self) {
        if let Some(text) = self.edit.clone() {
            match text.replace(',', ".").parse::<f64>() {
                Ok(v) => match self.defs().get(self.value).map(|d| d.check(v)) {
                    Some(Err(e)) => self.say(&format!("{e:#}"), true),
                    _ => self.set(self.value, Some(v)),
                },
                Err(_) => self.say(t!("numero non valido", "invalid number"), true),
            }
        } else if let Some(v) = self.pending {
            self.set(self.value, Some(v));
        }
    }

    fn select_value(&mut self, i: usize) {
        if i != self.value {
            (self.value, self.pending, self.edit) = (i, None, None);
        }
    }

    // ------------------------------------------------------------ azioni

    pub fn act(&mut self, a: Act, at: Position) {
        match a {
            Act::Nothing => {}
            Act::Ex(a) => esercizi::act(self, a, at),
            Act::Quest(a) => quest::act(self, a, at),
            Act::Tab(t) => {
                if t == Tab::Charts && self.tab != t {
                    self.filter.clear();
                    // Pronti sulla prima metrica del grafico scelto in Oggi.
                    let id = self.chart_ids().first().cloned();
                    if let Some(r) = self.rows().iter().position(|r| matches!(r, Row::Metric(m) if Some(&self.metrics()[*m].id) == id.as_ref())) {
                        self.row = r;
                    }
                }
                self.tab = t;
                if t == Tab::Exercises && !self.ex.active() {
                    self.ex.scan();
                }
                (self.help, self.searching, self.pending, self.edit) = (false, false, None, None);
            }
            Act::Period(p) => {
                self.prefs.period = p;
                self.move_cursor(0);
                self.store_prefs();
            }
            Act::Quit => self.quit = true,
            Act::Help => self.help = !self.help,
            Act::Language => {
                self.prefs.language = t!("en", "it").into();
                glance_core::lang::init(&self.prefs.language);
                self.status = None;
                self.store_prefs();
            }
            Act::Reload => {
                self.reload();
                self.say(t!("dati riletti", "data reloaded"), false);
            }
            Act::AskPassword => {
                if self.lock == Lock::Skipped {
                    self.lock = Lock::Asking;
                }
            }
            Act::SkipPassword => {
                self.lock = Lock::Skipped;
                self.password.clear();
                self.password_error.clear();
            }
            Act::SendPassword => {
                let p = std::mem::take(&mut self.password);
                self.unlock(p);
            }
            Act::CloseVault => {
                if self.lock == Lock::Open {
                    self.request += 1;
                    self.loading = self.tx.send(Req::Lock(self.request)).is_ok();
                    self.lock = Lock::Skipped;
                    (self.pk, self.undo, self.pending, self.edit) = (None, None, None, None);
                    self.quest.forget();
                    if let Some(s) = &mut self.snap {
                        s.defs.clear();
                        s.events.clear();
                        s.quest = None;
                    }
                    self.say(t!("vault chiuso: la prossima volta servirà la password", "vault closed: the password will be needed next time"), false);
                }
            }
            Act::Tile(i) => self.tile = i,
            Act::OpenTile(i) => {
                self.tile = i;
                self.act(Act::Tab(Tab::Charts), at);
            }
            Act::Row(i) => {
                self.row = i;
                self.searching = false;
                match self.rows().get(i) {
                    Some(Row::Group { name, .. }) if self.filter.trim().is_empty() => toggle(&mut self.prefs.closed, name),
                    Some(Row::Metric(m)) => {
                        let id = self.metrics()[*m].id.clone();
                        if !self.chart_ids().contains(&id) && self.charted().len() >= MAX_CHART {
                            return self.say(&tf!("al massimo {MAX_CHART} metriche insieme", "at most {MAX_CHART} metrics together"), true);
                        }
                        // Il posto si conta sulle metriche visibili: quelle senza dati (vault chiuso) lasciano spazio.
                        let shown: Vec<String> = self.charted().iter().map(|m| m.id.clone()).collect();
                        self.edit_chart(|c| {
                            if c.len() >= MAX_CHART && !c.contains(&id) {
                                *c = shown;
                            }
                            toggle(c, &id);
                        });
                    }
                    _ => {}
                }
                self.store_prefs();
            }
            Act::Favorite(i) => {
                if let Some(Row::Metric(m)) = self.rows().get(i) {
                    let (id, name) = (self.metrics()[*m].id.clone(), nomi::metric(&self.metrics()[*m]));
                    let before = self.current();
                    toggle(&mut self.prefs.favorites, &id);
                    self.keep_tile(before);
                    let on = self.prefs.favorites.contains(&id);
                    self.say(&if on { tf!("{name}: si vede nella scheda Oggi", "{name}: added to Overview") } else { tf!("{name}: tolta dalla scheda Oggi", "{name}: removed from Overview") }, false);
                    self.store_prefs();
                }
            }
            Act::NewChart => self.naming = Some(Naming { key: None, text: String::new() }),
            Act::Rename => self.naming = self.current().map(|t| Naming { key: Some(t.key), text: t.title }),
            Act::CancelName => self.naming = None,
            Act::SaveName => {
                if let Some(n) = self.naming.take() {
                    self.save_name(n);
                }
            }
            Act::DeleteChart => self.delete_chart(),
            Act::NextChart(by) => {
                let n = self.tiles().len().max(1);
                self.tile = (self.tile as isize + by).rem_euclid(n as isize) as usize;
            }
            // I riquadri cominciano dai grafici del telefono, nello stesso ordine.
            Act::GoChart(i) if i < self.shared().len() => self.tile = i,
            Act::GoChart(_) => {
                if self.shared().is_empty() {
                    self.say(t!("nessun grafico dal telefono: accendi «Grafici sincronizzati con il PC» nelle Impostazioni dell'app", "no graphs from the phone: turn on \"Charts synced with the PC\" in the app's Settings"), true);
                }
            }
            Act::Search => self.searching = true,
            Act::Chart(r) => {
                let days = self.prefs.period.days();
                let col = at.x.clamp(r.x, r.right().saturating_sub(1)) - r.x;
                let off = ((col as f64 + 0.5) / r.width.max(1) as f64 * days as f64 - 0.5).round() as i64;
                self.cursor = Some(back(self.today(), days - 1 - off.clamp(0, days - 1)));
            }
            Act::EntryDay(by) => {
                self.entry_back = (self.entry_back + by).max(0);
                (self.pending, self.edit) = (None, None);
            }
            Act::Pick(i, v) => {
                self.select_value(i);
                let same = self.defs().get(i).and_then(|d| self.stored(d)) == Some(v);
                self.set(i, (!same).then_some(v));
            }
            Act::Step(i, by) => {
                self.select_value(i);
                self.edit = None;
                self.step_value(i, by);
            }
            Act::Edit(i) => {
                self.select_value(i);
                self.pending = None;
                self.edit = Some(String::new());
            }
            Act::Save(i) => {
                self.select_value(i);
                self.save_current();
            }
            Act::Remove(i) => {
                self.select_value(i);
                self.set(i, None);
            }
            Act::Undo => match self.undo.take() {
                Some(u) => match self.write(&u.def, u.date, u.old) {
                    Ok(()) => self.say(&tf!("{}: annullato", "{}: undone", nomi::def(&u.def)), false),
                    Err(e) => self.say(&tf!("non annullato: {e}", "not undone: {e}"), true),
                },
                None => self.say(t!("niente da annullare", "nothing to undo"), false),
            },
        }
    }

    /// Sposta il giorno evidenziato, restando nel periodo.
    fn move_cursor(&mut self, by: i64) {
        let today = self.today();
        let off = self.cursor.map_or(0, |c| (today - c).num_days());
        let off = (off - by).clamp(0, self.prefs.period.days() - 1);
        self.cursor = (off > 0).then(|| today.checked_sub_days(Days::new(off as u64)).unwrap_or(today));
    }

    /// Su/giù (frecce o rotella) nella scheda aperta.
    fn vertical(&mut self, by: isize) {
        let go = |cur: usize, len: usize, by: isize| cur.saturating_add_signed(by).min(len.saturating_sub(1));
        match self.tab {
            Tab::Quest => drop(quest::vertical(self, by)),
            Tab::Today => self.tile = go(self.tile, self.tiles().len(), by),
            Tab::Charts => self.row = go(self.row, self.rows().len(), by),
            Tab::Values => self.select_value(go(self.value, self.defs().len(), by)),
            Tab::Exercises if self.ex.busy() => {}
            Tab::Exercises => {
                let (row, n) = self.ex.cursor();
                *row = go(*row, n, by);
            }
            Tab::Diary => self.diary = go(self.diary, self.snap.as_ref().map_or(0, |s| s.events.len()), by),
        }
    }

    // ------------------------------------------------------------ ingressi

    /// Vero se serve ridisegnare.
    pub fn on_event(&mut self, e: Event) -> bool {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.on_key(k),
            Event::Paste(s) if self.lock == Lock::Asking => self.password.push_str(s.trim_end_matches(['\n', '\r'])),
            Event::Paste(s) if self.naming.is_some() => {
                if let Some(n) = &mut self.naming {
                    n.text.extend(s.chars().filter(|c| !c.is_control()));
                    n.text = n.text.chars().take(MAX_NAME).collect();
                }
            }
            Event::Paste(s) if self.quest.form.is_some() => {
                if let Some(f) = &mut self.quest.form {
                    f.write(&s);
                }
            }
            Event::Mouse(m) => {
                self.deleting = None;
                let at = Position::new(m.column, m.row);
                let hit = self.hits.iter().rev().find(|(r, _)| r.contains(at)).map(|h| h.1.clone());
                match (m.kind, hit) {
                    (MouseEventKind::Down(MouseButton::Left), Some(a)) => self.act(a, at),
                    (MouseEventKind::Drag(MouseButton::Left), Some(a @ (Act::Chart(_) | Act::Ex(ExAct::Put(_))))) => self.act(a, at),
                    (MouseEventKind::ScrollUp | MouseEventKind::ScrollDown, _) if self.modal() => return false,
                    (MouseEventKind::ScrollUp, _) => self.vertical(-1),
                    (MouseEventKind::ScrollDown, _) => self.vertical(1),
                    _ => return false,
                }
            }
            Event::Resize(..) => {}
            _ => return false,
        }
        true
    }

    fn modal(&self) -> bool {
        self.help || self.naming.is_some() || self.quest.form.is_some() || matches!(self.lock, Lock::Asking | Lock::Opening)
    }

    fn on_key(&mut self, k: KeyEvent) {
        let at = Position::default();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(k.code, KeyCode::Char('c')) {
            self.quit = true;
            return;
        }
        if self.lock == Lock::Opening {
            return;
        }
        if self.lock == Lock::Asking {
            match k.code {
                KeyCode::Enter => self.act(Act::SendPassword, at),
                KeyCode::Esc => self.act(Act::SkipPassword, at),
                KeyCode::Backspace => {
                    self.password.pop();
                }
                KeyCode::Char('u') if ctrl => self.password.clear(),
                KeyCode::Char(c) if !ctrl => self.password.push(c),
                _ => {}
            }
            return;
        }
        let deleting = self.deleting.take();
        if self.help {
            self.help = false;
            return;
        }
        if let Some(n) = &mut self.naming {
            match k.code {
                KeyCode::Enter => self.act(Act::SaveName, at),
                KeyCode::Esc => self.act(Act::CancelName, at),
                KeyCode::Backspace => {
                    n.text.pop();
                }
                KeyCode::Char('u') if ctrl => n.text.clear(),
                KeyCode::Char(c) if !ctrl && n.text.chars().count() < MAX_NAME => n.text.push(c),
                _ => {}
            }
            return;
        }
        if self.quest.form.is_some() {
            return quest::form_key(self, k);
        }
        if self.searching {
            match k.code {
                KeyCode::Esc => {
                    self.filter.clear();
                    self.searching = false;
                }
                KeyCode::Enter | KeyCode::Down => {
                    self.searching = false;
                    // Sulla prima metrica trovata, pronta da aggiungere.
                    self.row = self.rows().iter().position(|r| matches!(r, Row::Metric(_))).unwrap_or(0);
                    return;
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                }
                KeyCode::Char(c) if !ctrl => self.filter.push(c),
                _ => {}
            }
            self.row = 0;
            return;
        }
        if self.tab == Tab::Quest && self.lock == Lock::Open && quest::key(self, k.code) {
            return;
        }
        if self.tab == Tab::Values && self.value_key(k.code) {
            return;
        }
        if self.tab == Tab::Exercises && esercizi::key(self, k.code) {
            return;
        }
        let tab = Tab::ALL.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') | KeyCode::F(1) => self.help = true,
            KeyCode::F(2) => self.act(Act::Language, at),
            KeyCode::Char('r') => self.act(Act::Reload, at),
            KeyCode::Char('p') => self.act(Act::AskPassword, at),
            KeyCode::Char('l') => self.act(Act::CloseVault, at),
            KeyCode::Char('u') => self.act(Act::Undo, at),
            KeyCode::Tab => self.act(Act::Tab(Tab::ALL[(tab + 1) % Tab::ALL.len()].0), at),
            KeyCode::BackTab => self.act(Act::Tab(Tab::ALL[(tab + Tab::ALL.len() - 1) % Tab::ALL.len()].0), at),
            KeyCode::Char('+') => self.act(Act::Period(self.prefs.period.step(1)), at),
            KeyCode::Char('-') => self.act(Act::Period(self.prefs.period.step(-1)), at),
            KeyCode::Up => self.vertical(-1),
            KeyCode::Down => self.vertical(1),
            KeyCode::PageUp => self.vertical(if self.tab == Tab::Today { -4 } else { -10 }),
            KeyCode::PageDown => self.vertical(if self.tab == Tab::Today { 4 } else { 10 }),
            KeyCode::Char(c) if Tab::ALL.iter().any(|t| t.1 == c) => {
                self.act(Act::Tab(Tab::ALL.iter().find(|t| t.1 == c).map_or(self.tab, |t| t.0)), at)
            }
            code => match (self.tab, code) {
                (Tab::Today | Tab::Charts, KeyCode::Left) => self.move_cursor(-1),
                (Tab::Today | Tab::Charts, KeyCode::Right) => self.move_cursor(1),
                (Tab::Today | Tab::Charts, KeyCode::Home) => self.move_cursor(-9999),
                (Tab::Today | Tab::Charts, KeyCode::End) => self.move_cursor(9999),
                (Tab::Today, KeyCode::Enter | KeyCode::Char(' ')) => self.act(Act::OpenTile(self.tile), at),
                (Tab::Charts, KeyCode::Enter | KeyCode::Char(' ')) => self.act(Act::Row(self.row), at),
                (Tab::Charts, KeyCode::Char('f')) => self.act(Act::Favorite(self.row), at),
                (Tab::Today | Tab::Charts, KeyCode::Char('n')) => self.act(Act::NewChart, at),
                (Tab::Today | Tab::Charts, KeyCode::Char('t')) => self.act(Act::Rename, at),
                (Tab::Today | Tab::Charts, KeyCode::Delete) => {
                    self.deleting = deleting;
                    self.act(Act::DeleteChart, at);
                }
                (Tab::Today | Tab::Charts, KeyCode::Char(n @ '1'..='9')) => self.act(Act::GoChart(n as usize - '1' as usize), at),
                (Tab::Charts, KeyCode::Char(',')) => self.act(Act::NextChart(-1), at),
                (Tab::Charts, KeyCode::Char('.')) => self.act(Act::NextChart(1), at),
                (Tab::Charts, KeyCode::Char('/')) => self.searching = true,
                (Tab::Charts, KeyCode::Char('c')) => {
                    self.edit_chart(|c| c.clear());
                    self.store_prefs();
                }
                (Tab::Charts, KeyCode::Esc) => {
                    self.filter.clear();
                    self.row = 0;
                }
                _ => {}
            },
        }
    }

    /// Tasti della scheda Valori; vero se il tasto è stato usato qui.
    fn value_key(&mut self, c: KeyCode) -> bool {
        let at = Position::default();
        let i = self.value;
        // PagSu/PagGiù cambiano giorno anche senza metriche.
        match c {
            KeyCode::PageUp => self.act(Act::EntryDay(1), at),
            KeyCode::PageDown => self.act(Act::EntryDay(-1), at),
            _ => {
                let Some(kind) = self.defs().get(i).map(|d| d.kind.clone()) else { return false };
                let typed = matches!(kind.as_str(), "number" | "percent");
                match c {
                    KeyCode::Left | KeyCode::Char('-') => self.act(Act::Step(i, -1.0), at),
                    KeyCode::Right | KeyCode::Char('+') => self.act(Act::Step(i, 1.0), at),
                    KeyCode::Enter => self.save_current(),
                    KeyCode::Esc => (self.pending, self.edit) = (None, None),
                    KeyCode::Delete => self.act(Act::Remove(i), at),
                    KeyCode::Backspace if self.edit.is_some() => {
                        self.edit.as_mut().map(String::pop);
                    }
                    KeyCode::Char(n @ ('0'..='9' | ',' | '.')) if typed => {
                        self.pending = None;
                        let e = self.edit.get_or_insert_default();
                        if e.len() < 10 {
                            e.push(n);
                        }
                    }
                    // Scala: 1–9, 0 = 10. Si salva subito, come il tocco.
                    KeyCode::Char(n @ '0'..='9') if kind == "scale" => {
                        let v = n.to_digit(10).filter(|v| *v > 0).unwrap_or(10);
                        self.set(i, Some(v as f64));
                    }
                    KeyCode::Char(n @ ('s' | 'y' | 'n')) if kind == "yesno" => self.set(i, Some((n != 'n') as u8 as f64)),
                    _ => return false,
                }
            }
        }
        true
    }
}

/// Millisecondi di adesso, comunque oltre l'ultima modifica vista: vince sulle altre copie.
pub fn quest_stamp(seen: i64) -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    now.max(seen + 1)
}

fn toggle(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|x| x == id) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(id.into()),
    }
}
