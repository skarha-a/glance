//! Prove dell'interfaccia su un terminale finto, con un vault di prova vero: tasti e clic veri.

use crate::app::{Act, App, From, Lock, Row, Tab};
use crate::config::{Prefs, Tracker};
use crate::data::{self, Msg};
use crate::series::Period;
use glance_core::{PublicKey, Vault, crypto::KdfParams};
use glance_data::custom::{self, Def, Value};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::sync::mpsc::Receiver;
use std::time::Duration;

struct Bench {
    app: App,
    rx: Receiver<Msg>,
    term: Terminal<TestBackend>,
    dir: tempfile::TempDir,
}

fn def(id: &str, name: &str, kind: &str, lag: u8, created: i64) -> Def {
    let levels = if kind == "scale" { (1..=10).map(|i| format!("livello {i}")).collect() } else { vec![] };
    Def { id: id.into(), name: name.into(), kind: kind.into(), unit: "min".into(), decimals: 0, better: "higher".into(), lag, hint: String::new(), group: String::new(), levels, description: String::new(), name_en: String::new(), hint_en: String::new(), description_en: String::new(), levels_en: vec![], created }
}

/// Tre metriche personali (scala per il giorno prima, sì/no, numero) con 20 giorni di valori fino a 2 giorni fa.
fn bench(tracker_ok: bool) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("glance");
    std::fs::create_dir(&root).unwrap();
    let v = Vault::new(&root);
    let mut kdf = KdfParams::new_default().unwrap();
    (kdf.m_kib, kdf.t) = (1024, 1);
    let pk = v.create_with("segreta", kdf).unwrap();
    let today = glance_data::today();
    for d in [def("clarity", "Chiarezza", "scale", 1, 1), def("coffee", "Caffè", "yesno", 0, 2), def("walk", "Camminata", "number", 0, 3)] {
        custom::save_def(&v, &pk, "tel-a", &d).unwrap();
        for i in 2..22 {
            let value = if d.kind == "yesno" { (i % 2) as f64 } else { (i % 9 + 1) as f64 };
            custom::save_value(&v, &pk, "tel-a", &d, &Value { metric: d.id.clone(), date: crate::series::back(today, i), value, updated: 1 }).unwrap();
        }
    }
    let key = if tracker_ok { pk.to_hex() } else { PublicKey([7; 32]).to_hex() };
    let tracker = Tracker { root, device: "pc-b".into(), public_key: key };
    let prefs = Prefs { favorites: vec!["custom.clarity".into(), "custom.coffee".into(), "custom.walk".into()], chart: vec![], ..Default::default() };
    let (tx, rx) = data::spawn(dir.path().into(), None, false);
    let mut app = App::new(dir.path().into(), Some(tracker), prefs, false, tx, None);
    assert!(app.tab == Tab::Quest, "la prima scheda");
    app.tab = Tab::Today;
    let mut b = Bench { app, rx, term: Terminal::new(TestBackend::new(110, 34)).unwrap(), dir };
    b.settle();
    b
}

impl Bench {
    /// Aspetta le risposte in corso e ridisegna.
    fn settle(&mut self) {
        while self.app.loading {
            let m = self.rx.recv_timeout(Duration::from_secs(20)).unwrap();
            self.app.on_msg(m);
        }
        self.draw();
    }

    fn draw(&mut self) {
        self.term.draw(|f| crate::ui::draw(f, &mut self.app)).unwrap();
    }

    fn key(&mut self, c: KeyCode) {
        self.app.on_event(Event::Key(KeyEvent::new(c, KeyModifiers::NONE)));
        self.settle();
    }

    fn keys(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c)));
    }

    fn open(mut self) -> Self {
        self.keys("segreta");
        self.key(KeyCode::Enter);
        assert!(self.app.lock == Lock::Open);
        self
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.on_event(Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }));
        self.settle();
    }

    /// Clic sul primo punto dello schermo in cui compare `s`.
    fn click(&mut self, s: &str) {
        let (x, y) = self.find(s).unwrap_or_else(|| panic!("«{s}» non c'è:\n{}", self.text()));
        self.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    }

    fn rows(&self) -> Vec<Vec<String>> {
        let b = self.term.backend().buffer();
        (0..b.area.height).map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect()).collect()
    }

    fn text(&self) -> String {
        self.rows().iter().map(|r| r.concat() + "\n").collect()
    }

    fn find(&self, s: &str) -> Option<(u16, u16)> {
        let want: Vec<String> = s.chars().map(String::from).collect();
        self.rows().iter().enumerate().find_map(|(y, r)| r.windows(want.len()).position(|w| w == want).map(|x| (x as u16, y as u16)))
    }

    fn stored(&self, id: &str) -> Option<f64> {
        let d = self.app.defs().iter().find(|d| d.id == id).unwrap();
        self.app.stored(d)
    }
}

#[test]
fn password_sbagliata_poi_giusta() {
    let mut b = bench(true);
    assert!(b.text().contains("Password del vault"));
    b.keys("no");
    b.key(KeyCode::Enter);
    assert!(b.app.lock == Lock::Asking && !b.app.password_error.is_empty());
    assert!(b.app.defs().is_empty());
    let b = b.open();
    assert!(b.text().contains("Chiarezza"), "{}", b.text());
    assert!(b.text().contains("3 valori da inserire"), "{}", b.text());
}

#[test]
fn senza_password_e_poi_apri_col_mouse() {
    let mut b = bench(true);
    // La finestra copre quello che c'è sotto: un clic su una scheda non passa.
    b.click("Valori");
    assert!(b.app.tab == Tab::Today);
    b.click("Continua senza");
    b.click("Valori");
    assert!(b.text().contains("vault, che è chiuso"));
    b.click("Apri il vault");
    let b = b.open();
    assert!(b.text().contains("Camminata"));
}

#[test]
fn chiudi_il_vault() {
    let mut b = bench(true).open();
    b.keys("v5");
    b.keys("o");
    b.click("chiudi il vault");
    assert!(b.app.lock == Lock::Skipped && b.app.defs().is_empty());
    assert!(b.app.find("custom.clarity").is_none(), "i dati cifrati spariscono dallo schermo");
    b.keys("p");
    let b = b.open();
    assert!(b.app.find("custom.clarity").is_some());
}

#[test]
fn valori_da_tastiera() {
    let mut b = bench(true).open();
    b.keys("v");
    b.keys("0"); // scala: 0 = 10
    assert_eq!(b.stored("clarity"), Some(10.0));
    assert!(b.text().contains("livello 10"));
    b.key(KeyCode::Left);
    assert_eq!(b.stored("clarity"), Some(10.0), "le frecce non salvano");
    b.key(KeyCode::Enter);
    assert_eq!(b.stored("clarity"), Some(9.0));
    b.keys("u");
    assert_eq!(b.stored("clarity"), Some(10.0), "annullato");
    b.key(KeyCode::Down);
    b.keys("s");
    assert_eq!(b.stored("coffee"), Some(1.0));
    b.key(KeyCode::Down);
    b.keys("12");
    b.key(KeyCode::Enter);
    assert_eq!(b.stored("walk"), Some(12.0));
    b.key(KeyCode::Delete);
    assert_eq!(b.stored("walk"), None);
    // La scala vale per ieri; il file è del dispositivo di questo PC.
    let y = crate::series::back(glance_data::today(), 1);
    assert!(b.dir.path().join(format!("glance/data/pc-b/custom/clarity_{y}.glc")).is_file());
    // Il giorno prima ha già i suoi valori e non è cambiato.
    b.key(KeyCode::PageUp);
    assert_eq!(b.stored("clarity"), Some(3.0));
}

#[test]
fn valori_col_mouse() {
    let mut b = bench(true).open();
    b.click("valori da inserire");
    assert!(b.app.tab == Tab::Values);
    b.click(" 7 ");
    assert_eq!(b.stored("clarity"), Some(7.0));
    b.click(" 7 "); // ritoccare toglie
    assert_eq!(b.stored("clarity"), None);
    b.click(" Sì ");
    assert_eq!(b.stored("coffee"), Some(1.0));
    b.click(" + "); // parte dall'ultimo valore inserito (3)
    b.click(" + ");
    assert_eq!(b.stored("walk"), None);
    b.click("✓ salva");
    assert_eq!(b.stored("walk"), Some(4.0));
}

#[test]
fn chiave_diversa_non_scrive() {
    let mut b = bench(false).open();
    b.keys("v5");
    assert_eq!(b.stored("clarity"), None);
    assert!(b.text().contains("non salvato"));
}

/// Respiro e meditazione: si scelgono, si cambiano le impostazioni, e ognuno ricorda le sue.
#[test]
fn respiro_e_meditazione() {
    use crate::esercizi::Pick;
    let mut b = bench(true).open();
    b.keys("e2");
    assert!(b.app.ex.pick == Pick::Breath && b.text().contains("6.0 al minuto") && b.text().contains("4.0 · 6.0 s"), "{}", b.text());
    b.key(KeyCode::Down);
    b.key(KeyCode::Left);
    assert_eq!((b.app.prefs.breath.rate, b.app.prefs.meditation.rate), (55, 60));
    b.click("Meditazione");
    assert!(b.text().contains("15 min") && b.text().contains("Promemoria"));
    b.key(KeyCode::Down);
    b.key(KeyCode::Down);
    b.key(KeyCode::Right);
    b.key(KeyCode::Down);
    b.key(KeyCode::Right);
    assert_eq!((b.app.prefs.meditation.reminders, b.app.prefs.meditation.background.as_str()), (3, "pioggia"));
    b.key(KeyCode::Up);
    b.keys("-");
    assert_eq!((b.app.prefs.meditation.volume, b.app.prefs.att.volume, b.app.ex.crow), (95, 100, 2));
    b.keys("1");
    assert!(b.app.ex.pick == Pick::Att);
}

/// Grafici condivisi col telefono: si vedono, si modificano nel vault e quello del PC resta suo.
#[test]
fn grafici_del_telefono() {
    use glance_data::charts::{self, Chart, Doc};
    let mut b = bench(true).open();
    let v = Vault::new(b.dir.path().join("glance"));
    let sk = v.unlock("segreta").unwrap();
    let c = |id: &str, name: &str, m: &str| Chart { id: id.into(), name: name.into(), metrics: vec![m.into()] };
    let doc = |updated, on| Doc { format: 1, updated, on, charts: vec![c("c1", "Mattina", "custom.clarity"), c("c2", "Sera", "custom.walk")] };
    let phone = |d: &Doc| charts::save(&v, &sk.public(), "tel-a", d).unwrap();
    phone(&doc(5, true));
    b.keys("rg");
    assert!(b.text().contains("Mattina") && b.text().contains("1/3") && b.text().contains(" 1  2 "), "{}", b.text());
    assert!(b.text().contains("anche sul telefono"));
    b.keys(".");
    assert!(b.text().contains("Sera"));
    b.keys("..");
    assert_eq!(b.app.tile, 0);
    b.keys("29");
    assert_eq!(b.app.tile, 1, "un numero che non c'è non fa niente");
    b.click("Caffè");
    let now = charts::load(&v, &sk).unwrap().unwrap();
    assert_eq!(now.charts[1].metrics, ["custom.walk", "custom.coffee"]);
    assert!(now.updated > 5 && now.on && now.charts[0] == doc(5, true).charts[0]);
    assert!(b.app.prefs.chart.is_empty());
    // Oggi: un riquadro per ogni grafico del telefono, poi le preferite che mancano; a destra quello scelto.
    b.keys("o");
    let tiles = b.app.tiles();
    assert_eq!(tiles.iter().map(|t| (t.title.as_str(), t.ids.len(), t.from)).collect::<Vec<_>>(), [("Mattina", 1, From::Phone(0)), ("Sera", 2, From::Phone(1))]);
    b.click("Mattina");
    assert!(b.app.tab == Tab::Today && b.app.tile == 0);
    b.keys("2g");
    assert!(b.app.tab == Tab::Charts && b.app.tile == 1 && b.app.charted().len() == 2);
    // Il telefono aggiunge un grafico in cima: resta aperto lo stesso.
    let mut d = now.clone();
    d.updated += 1;
    d.charts.insert(0, c("c0", "Nuovo", "custom.walk"));
    phone(&d);
    b.keys("r");
    assert_eq!((b.app.tile, b.app.current().unwrap().title.as_str()), (2, "Sera"));
    // Nuovo, rinominato ed eliminato: tutto anche nel vault.
    b.keys("on");
    b.keys("Notte");
    b.key(KeyCode::Enter);
    assert!(b.app.tab == Tab::Charts && b.app.current().unwrap().title == "Notte" && b.text().contains("Notte"));
    b.click("Camminata");
    b.keys("t");
    b.key(KeyCode::Esc);
    b.click("rinomina (t)");
    b.keys(" 2q");
    b.key(KeyCode::Enter);
    let saved = || charts::load(&v, &sk).unwrap().unwrap();
    assert_eq!((saved().charts.len(), saved().charts[3].name.as_str(), saved().charts[3].metrics.len()), (4, "Notte 2q", 1));
    b.key(KeyCode::Delete);
    b.key(KeyCode::Down);
    b.key(KeyCode::Delete);
    assert_eq!(saved().charts.len(), 4, "un altro tasto in mezzo annulla la conferma");
    b.key(KeyCode::Delete);
    assert_eq!(saved().charts, d.charts);
    let now = saved();
    // Spenta dal telefono: torna tutto com'era.
    phone(&doc(now.updated + 1, false));
    b.keys("r");
    assert!(!b.text().contains(" 1  2 ") && b.app.tiles().iter().all(|t| t.from == From::Star));
    b.keys("1");
    assert!(b.text().contains("nessun grafico dal telefono"));
}

/// Scheda Oggi: riquadri in colonna, il grafico di quello scelto occupa il resto.
#[test]
fn oggi() {
    let mut b = bench(true).open();
    let plot = |b: &Bench| b.app.hits.iter().find_map(|(_, a)| if let Act::Chart(r) = a { Some(*r) } else { None }).unwrap();
    let tile = |b: &Bench, n| b.app.hits.iter().find_map(|(r, a)| (*a == Act::Tile(n)).then_some(*r)).unwrap();
    assert!(b.text().contains("−2g"), "{}", b.text());
    assert!(tile(&b, 0).right() < plot(&b).x && plot(&b).width > 110 / 2 && plot(&b).height > 34 / 2);
    assert!(tile(&b, 1).x == tile(&b, 0).x && tile(&b, 1).y == tile(&b, 0).bottom());
    b.key(KeyCode::Down);
    b.key(KeyCode::Left);
    assert_eq!((b.app.tile, b.app.cursor), (1, Some(crate::series::back(glance_data::today(), 1))));
    b.click("Camminata");
    assert!(b.app.tile == 2 && b.app.tab == Tab::Today && b.app.prefs.tiles.is_empty());
    let r = plot(&b);
    b.mouse(MouseEventKind::Down(MouseButton::Left), r.x, r.y);
    assert_eq!(b.app.cursor, Some(crate::series::back(glance_data::today(), 29)));
    // Finestra bassa: quello scelto resta visibile.
    b.term = Terminal::new(TestBackend::new(80, 16)).unwrap();
    b.draw();
    assert_eq!(tile(&b, 2).height, 3);
}

/// Senza telefono: i grafici nuovi restano su questo PC, e anche le ★ cambiano nome.
#[test]
fn nuovo_e_rinomina_sul_pc() {
    let mut b = bench(true).open();
    b.keys("t");
    assert!(b.text().contains("Rinomina il grafico"));
    b.keys("q!");
    b.key(KeyCode::Enter);
    assert!(b.text().contains("Chiarezzaq!") && b.app.prefs.names.len() == 1 && !b.app.quit);
    b.click("rinomina");
    (0..11).for_each(|_| b.key(KeyCode::Backspace));
    b.key(KeyCode::Enter);
    assert!(b.app.prefs.names.is_empty() && b.app.current().unwrap().title == "Chiarezza");
    b.click("+ nuovo");
    b.key(KeyCode::Esc);
    assert!(b.app.prefs.charts.is_empty());
    b.keys("n");
    b.key(KeyCode::Enter);
    let t = b.app.current().unwrap();
    assert!(b.app.tab == Tab::Charts && t.from == From::Here(0) && t.title == "Grafico 1" && t.ids.is_empty());
    b.click("Camminata");
    b.keys("o");
    assert_eq!(b.app.prefs.charts[0].metrics, ["custom.walk"]);
    assert_eq!(b.app.tiles().len(), 3, "la ★ già in un grafico non si ripete");
    b.key(KeyCode::Delete);
    b.key(KeyCode::Delete);
    assert!(b.app.prefs.charts.is_empty() && b.app.tiles().len() == 3);
}

#[test]
fn grafici() {
    let mut b = bench(true).open();
    b.key(KeyCode::Down);
    b.keys("g"); // il riquadro scelto in Oggi si apre qui
    assert!(b.app.tab == Tab::Charts && b.app.current().unwrap().key == "custom.coffee");
    assert!(matches!(b.app.rows()[b.app.row], Row::Metric(m) if b.app.metrics()[m].id == "custom.coffee"));
    b.click("Camminata");
    assert_eq!(b.app.prefs.tiles["custom.coffee"], ["custom.coffee", "custom.walk"]);
    // Le aggiunte si vedono nel suo riquadro, e solo lì.
    b.keys("o");
    assert_eq!(b.app.tiles().iter().map(|t| t.ids.len()).collect::<Vec<_>>(), [1, 2, 1]);
    b.key(KeyCode::Enter);
    // La metrica del riquadro non si toglie da qui; svuotando resta solo lei.
    b.key(KeyCode::Char(' '));
    assert_eq!(b.app.charted().len(), 2);
    b.keys("c");
    assert!(b.app.prefs.tiles.is_empty() && b.app.charted().len() == 1);
    // Giorno: frecce, limiti del periodo, clic sui bordi del grafico.
    let today = glance_data::today();
    b.key(KeyCode::Left);
    assert_eq!(b.app.cursor, Some(crate::series::back(today, 1)));
    b.key(KeyCode::Home);
    assert_eq!(b.app.cursor, Some(crate::series::back(today, 29)));
    b.keys("-");
    assert!(b.app.prefs.period == Period::W);
    assert_eq!(b.app.cursor, Some(crate::series::back(today, 6)), "accorciando il periodo il giorno resta dentro");
    b.click("90g");
    let plot = b.app.hits.iter().find_map(|(r, a)| matches!(a, Act::Chart(_)).then_some(*r)).unwrap();
    b.mouse(MouseEventKind::Down(MouseButton::Left), plot.x, plot.y);
    assert_eq!(b.app.cursor, Some(crate::series::back(today, 89)));
    b.mouse(MouseEventKind::Drag(MouseButton::Left), plot.right() - 1, plot.y + 1);
    assert_eq!(b.app.cursor, Some(today));
    // Ricerca, categoria chiusa, stella.
    b.keys("/caff");
    assert_eq!(b.app.rows().len(), 2);
    b.key(KeyCode::Enter);
    b.keys("f");
    assert!(!b.app.prefs.favorites.contains(&"custom.coffee".to_string()));
    b.key(KeyCode::Esc);
    b.click("Personali");
    // Resta la categoria chiusa, più «Esercizi» con le sue sei metriche, visibili anche senza sessioni.
    assert_eq!(b.app.rows().len(), 1 + 7);
}

/// F2 cambia lingua al volo; in inglese nessuna scheda mostra testi italiani.
#[test]
fn inglese() {
    glance_core::lang::set_here(false);
    let mut b = bench(true).open();
    for c in ["cani", "treno", "Huberman"] {
        let d = b.dir.path().join("glance/suoni").join(c);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x.ogg"), "").unwrap();
    }
    assert!(b.text().contains("Oggi"));
    b.key(KeyCode::F(2));
    assert_eq!(b.app.prefs.language, "en");
    let mut all = b.text();
    for k in "gvde".chars() {
        b.keys(&k.to_string());
        all += &b.text();
    }
    b.keys("m");
    all += &b.text();
    b.keys("m?");
    all += &b.text();
    for want in ["Overview", "Graphs", "Values", "Diary", "Exercises", "Personal", "3 values to enter", "Yes", "Dogs", "Trains", "Huberman", "hard", "Switching", "English / Italian"] {
        assert!(all.contains(want), "manca «{want}»:\n{all}");
    }
    let words = ["scegli", "giorn", "oggi", "ieri", "valor", "suon", "chiud", "apri", "invio", "spazio", "caso", "media", "casse", "leggo", "nessun", "scheda", "annulla", " di ", " il ", " la ", " per "];
    let low = all.to_lowercase();
    let left: Vec<&str> = words.into_iter().filter(|w| low.contains(w)).collect();
    assert!(left.is_empty(), "rimasti in italiano {left:?}:\n{all}");
    b.keys(" ");
    b.keys("v");
    b.key(KeyCode::Down);
    b.keys("y");
    assert_eq!(b.stored("coffee"), Some(1.0));
    b.key(KeyCode::F(2));
    assert!(b.text().contains("Valori"));
}

#[test]
fn esercizi_impostazioni() {
    use crate::att::{Category, Settings};
    // F2 qui sotto cambia lingua: solo a questa prova, non a quelle che girano insieme.
    glance_core::lang::set_here(false);
    let mut b = bench(true).open();
    b.keys("e");
    // Le categorie vere dipendono dal PC: qui se ne mettono di finte.
    b.app.ex.cats = ["cani", "pioggia-forte", "treno"].map(|c| Category { id: c.into(), files: vec!["x.ogg".into()], kinds: vec![] }).to_vec();
    b.app.ex.row = 0;
    b.draw();
    assert!(b.text().contains("difficile") && b.text().contains("14 (di 3)"), "{}", b.text());
    b.key(KeyCode::Left);
    assert_eq!((b.app.prefs.att.sounds, b.app.prefs.att.switch), (7, 5));
    b.key(KeyCode::Down);
    b.key(KeyCode::Right);
    assert_eq!(b.app.prefs.att.sounds, 8);
    assert!(b.text().contains("su misura"));
    b.keys("-");
    assert_eq!(b.app.prefs.att.volume, 95);
    // Sempre, mai, a caso: col mouse e da tastiera.
    b.click("Pioggia forte");
    assert_eq!(b.app.prefs.att.always, ["pioggia-forte"]);
    b.keys(" ");
    assert!(b.app.prefs.att.always.is_empty() && b.app.prefs.att.never == ["pioggia-forte"]);
    b.keys(" ");
    assert!(b.app.prefs.att.never.is_empty());
    for _ in 0..100 {
        b.click("‹");
        b.app.act(Act::Ex(crate::esercizi::ExAct::Change(3, -1)), Default::default());
        b.app.act(Act::Ex(crate::esercizi::ExAct::Change(5, 1)), Default::default());
    }
    // Suono detto e lingua della voce, con l'interfaccia in un'altra lingua.
    let row = |b: &mut Bench, i, by| b.app.act(Act::Ex(crate::esercizi::ExAct::Change(i, by)), Default::default());
    assert_eq!(b.app.prefs.att.boost, 0, "di solito resta com'è");
    row(&mut b, 10, 2);
    assert_eq!(b.app.prefs.att.boost, 6);
    row(&mut b, 10, -3);
    row(&mut b, 11, 1);
    b.key(KeyCode::F(2));
    assert!(b.text().contains("unchanged") && b.text().contains("Italian"), "{}", b.text());
    assert!(!b.app.prefs.att.english(), "voce in italiano, interfaccia in inglese");
    row(&mut b, 11, -1);
    assert!(b.app.prefs.att.english(), "di nuovo come l'interfaccia");
    b.key(KeyCode::F(2));
    let s = &b.app.prefs.att;
    assert_eq!(*s, { let mut c: Settings = s.clone(); c.clamp(); c }, "mai fuori dai limiti");
    // Nel terminale più basso ammesso: il pulsante c'è sempre, e la riga scelta anche.
    b.term = Terminal::new(TestBackend::new(66, 16)).unwrap();
    for (row, name) in [(0, "Livello"), (11, "Lingua voce")] {
        b.app.ex.row = row;
        b.draw();
        assert!(b.text().contains("Inizia") && b.text().contains(name), "{}", b.text());
    }
    // Le preferenze si riscrivono e rileggono uguali.
    let p: Prefs = toml::from_str(&toml::to_string_pretty(&b.app.prefs).unwrap()).unwrap();
    assert_eq!(p, b.app.prefs);
}

#[test]
fn mappa_delle_posizioni() {
    use crate::att::Category;
    use crate::spazio::Listen;
    let mut b = bench(true).open();
    b.keys("e");
    b.app.ex.cats = ["cani", "treno"].map(|c| Category { id: c.into(), files: vec!["x.ogg".into()], kinds: vec![] }).to_vec();
    b.app.ex.row = 0;
    b.draw();
    b.click("Mappa");
    assert!(b.text().contains("davanti a te"));
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter); // prende il treno: davanti
    b.key(KeyCode::Right);
    b.key(KeyCode::Up);
    assert_eq!(b.app.prefs.att.spots["treno"], [5.0, -20.0]);
    b.key(KeyCode::Enter);
    b.key(KeyCode::Up);
    assert_eq!(b.app.ex.row, crate::esercizi::ROWS, "lasciato: le frecce scelgono");
    // Clic: il suono va dove si tocca, e si ridisegna lì.
    let r = b.app.hits.iter().find_map(|(r, a)| matches!(a, Act::Ex(crate::esercizi::ExAct::Put(_))).then_some(*r)).unwrap();
    let (x, y) = (r.x + r.width / 2 - 12, r.y + 3);
    b.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    let p = b.app.prefs.att.spots["cani"];
    assert!(p[0] < -5.0 && p[1] == -25.0, "un cane resta a terra: {p:?}");
    // Il punto si disegna più in basso, nella stessa colonna.
    assert!((y as usize + 3..b.rows().len()).any(|y| b.rows()[y][x as usize - 1..=x as usize + 1].concat().contains('●')), "{}", b.text());
    b.key(KeyCode::Delete);
    assert!(!b.app.prefs.att.spots.contains_key("cani"));
    // Le posizioni si salvano e si rileggono; con le casse un posto dietro diventa davanti.
    let q: Prefs = toml::from_str(&toml::to_string_pretty(&b.app.prefs).unwrap()).unwrap();
    assert_eq!(q, b.app.prefs);
    let dog = b.app.ex.cats[0].clone();
    b.app.prefs.att.spots.insert("cani".into(), [135.0, 10.0]);
    assert_eq!(b.app.prefs.att.place(&dog).unwrap().az, 45.0);
    b.app.prefs.att.listen = Listen::Cuffie;
    assert_eq!(b.app.prefs.att.place(&dog).unwrap().az, 135.0);
    // I posti scritti in metri dalle versioni prima diventano direzioni.
    let mut old: Prefs = toml::from_str("[att.places]\ntreno = [-2.0, 2.0]").unwrap();
    old.att.clamp();
    assert_eq!(old.att.spots["treno"], [-45.0, 0.0]);
    assert!(!toml::to_string_pretty(&old).unwrap().contains("places"));
    b.click("tutte a caso");
    assert!(b.app.prefs.att.spots.is_empty());
    for (w, h) in [(66, 16), (100, 30), (250, 70)] {
        b.term = Terminal::new(TestBackend::new(w, h)).unwrap();
        b.draw();
    }
    b.keys("m");
    assert!(!b.app.ex.map);
}

#[test]
fn ogni_scheda_a_ogni_misura() {
    let mut b = bench(true).open();
    b.app.prefs.tiles.insert("custom.clarity".into(), vec!["custom.clarity".into(), "custom.walk".into(), "custom.coffee".into()]);
    for (w, h) in [(10, 3), (66, 16), (67, 17), (79, 24), (100, 30), (250, 70)] {
        b.term = Terminal::new(TestBackend::new(w, h)).unwrap();
        for (t, ..) in Tab::ALL {
            for p in Period::ALL {
                for help in [false, true] {
                    (b.app.tab, b.app.prefs.period, b.app.help) = (t, p, help);
                    b.draw();
                    assert!(b.app.hits.iter().all(|(r, _)| r.right() <= w && r.bottom() <= h));
                }
            }
        }
    }
}

#[test]
fn quest_da_zero() {
    let mut b = bench(true).open();
    b.keys("m");
    assert!(b.text().contains("prima tappa"), "{}", b.text());
    // Le lettere delle schede, nel modulo, si scrivono.
    b.keys("i");
    b.keys("Il giro del mondo");
    b.key(KeyCode::Tab);
    b.keys("km");
    b.key(KeyCode::Enter);
    assert!(b.text().contains("Il giro del mondo"));
    b.click("prima tappa");
    b.keys("Lisbona");
    b.key(KeyCode::Down);
    b.keys("Europa");
    b.key(KeyCode::Down);
    b.key(KeyCode::Backspace);
    b.keys("30");
    b.key(KeyCode::Down);
    b.keys("31/02/2020");
    b.key(KeyCode::Enter);
    assert!(b.app.quest.form.is_some() && b.text().contains("data non valida"));
    (0..10).for_each(|_| b.key(KeyCode::Backspace));
    b.key(KeyCode::Enter);
    // La seconda nasce nella stessa colonna.
    b.keys("n");
    b.keys("Roma");
    b.key(KeyCode::Enter);
    let q = |b: &Bench| b.app.snap.as_ref().unwrap().quest.clone().unwrap();
    assert_eq!(q(&b).steps.iter().map(|s| (s.name.as_str(), s.group.as_str(), s.weight)).collect::<Vec<_>>(), [("Lisbona", "Europa", 30.0), ("Roma", "Europa", 1.0)]);
    b.key(KeyCode::Up);
    b.keys(" ");
    let s = q(&b).steps[0].clone();
    assert!(s.done && s.date == Some(b.app.today()) && b.text().contains("30/31 km"), "{}", b.text());
    b.keys("u");
    assert!(!q(&b).steps[0].done);
    b.keys(".");
    assert!(q(&b).steps[1].name == "Lisbona" && b.app.quest.sel == 1);
    b.key(KeyCode::Delete);
    assert_eq!(q(&b).steps.len(), 1);
    b.keys("u");
    assert_eq!(q(&b).steps.len(), 2);
    // Va e torna come testo, id a parte.
    let mut back = crate::quest::from_text(&crate::quest::to_text(&q(&b)).unwrap()).unwrap();
    back.updated = q(&b).updated;
    back.steps.iter_mut().zip(q(&b).steps).for_each(|(a, b)| a.id = b.id);
    assert_eq!(back, q(&b));
    b.keys("l");
    b.keys("m n");
    assert!(b.app.snap.as_ref().unwrap().quest.is_none() && b.app.quest.form.is_none() && !b.text().contains("Lisbona"));
}

#[test]
fn quest_a_ogni_misura() {
    let mut b = bench(true).open();
    let today = b.app.today();
    let steps = (0..60).map(|i| glance_data::quest::Step {
        id: format!("t{i}"), name: format!("Tappa numero {i}"), group: format!("Parte {}", i / 10), weight: (i % 7) as f64, done: i % 3 == 0,
        date: match i % 3 { 0 => Some(crate::series::back(today, i * 30)), 1 if i > 40 => Some(crate::series::back(today, -i)), _ => None }, result: "28".into(),
    }).collect();
    b.app.save_quest(glance_data::quest::Quest { name: "Prova".into(), unit: "pt".into(), steps, ..glance_data::quest::Quest::new() });
    b.settle();
    b.keys("m");
    for (w, h) in [(66, 16), (67, 17), (79, 24), (110, 34), (250, 70)] {
        b.term = Terminal::new(TestBackend::new(w, h)).unwrap();
        b.app.quest.sel = 0;
        b.draw();
        for c in [KeyCode::Right, KeyCode::End, KeyCode::Right, KeyCode::Down, KeyCode::Right, KeyCode::Home, KeyCode::Down] {
            b.key(c);
            // Quella scelta si vede sempre: nella sua colonna, in fondo e, se la finestra non è minuscola, sulla linea.
            let sel = b.app.quest.sel;
            let name = format!("Tappa numero {sel}");
            assert!(b.text().matches(&name).count() >= 2, "{w}x{h} {name}\n{}", b.text());
            let spots = b.app.hits.iter().filter(|h| h.1 == Act::Quest(crate::quest::QAct::Pick(sel))).count();
            assert!(spots >= if h >= 24 { 2 } else { 1 }, "{w}x{h}\n{}", b.text());
        }
        b.key(KeyCode::Enter);
        assert!(b.text().contains("Salva (invio)"));
        b.key(KeyCode::Esc);
    }
    // Quando si rilegge da capo si parte dalla prossima; le fatte non si spostano, quelle da fare sì ma non prima delle fatte.
    b.keys("l");
    b.keys("p");
    let mut b = b.open();
    b.draw();
    assert!(b.app.quest.sel == 1 && b.text().contains("prossima fermata: Tappa numero 1"), "{}", b.text());
    let names = |b: &Bench| b.app.snap.as_ref().unwrap().quest.as_ref().unwrap().steps.iter().take(3).map(|s| s.name.clone()).collect::<Vec<_>>();
    let before = names(&b);
    b.keys(",");
    assert_eq!(names(&b), before);
    b.keys(".");
    assert!(b.app.quest.sel == 2 && b.text().contains("prossima fermata: Tappa numero 2"), "{}", b.text());
    // Clic su una fermata della linea.
    b.click("◉");
    assert_eq!(b.app.quest.sel, 1);
}

#[test]
fn quest_cambiata_intanto_dal_telefono() {
    let mut b = bench(true).open();
    b.keys("mn");
    b.keys("Qui");
    b.key(KeyCode::Enter);
    let q = |b: &Bench| b.app.snap.as_ref().unwrap().quest.clone().unwrap();
    // Il telefono aggiunge una tappa: la dashboard non l'ha ancora vista.
    let mut phone = q(&b);
    phone.updated += 1000;
    phone.steps.push(glance_data::quest::Step { id: "t2".into(), name: "Dal telefono".into(), ..phone.steps[0].clone() });
    let v = Vault::new(b.dir.path().join("glance"));
    glance_data::quest::save(&v, &v.public_key().unwrap(), "tel-a", &phone).unwrap();
    b.keys(" ");
    assert!(b.text().contains("riprova") && q(&b) == phone, "{}", b.text());
    b.keys(" ");
    assert!(q(&b).steps[0].done && q(&b).steps.len() == 2);
}
