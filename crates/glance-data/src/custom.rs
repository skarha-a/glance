//! Metriche personalizzate: l'utente crea una metrica (nome, tipo di valore, direzione
//! "meglio") e ne inserisce i valori a mano.
//!
//! - definizione: `data/<dispositivo>/custom-def/<id>.glc`
//! - valore:      `data/<dispositivo>/custom/<id>_<AAAA-MM-GG>.glc`
//!
//! Un file per valore: inserire di nuovo lo stesso giorno sovrascrive solo quel file e
//! non serve rileggere nulla per scrivere. Se due dispositivi scrivono lo stesso giorno
//! vince il valore con `updated` più recente.

use crate::Metric;
use anyhow::{Result, bail};
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault, vault::valid_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const DEFS: &str = "custom-def";
pub const VALUES: &str = "custom";
pub const KINDS: [&str; 4] = ["number", "percent", "yesno", "scale"];
pub const BETTER: [&str; 3] = ["higher", "lower", "none"];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Def {
    pub id: String,
    pub name: String,
    /// number | percent (0–100) | yesno (0/1) | scale (1–10)
    pub kind: String,
    /// Unità per i numeri (es. "min", "volte"); vuota per gli altri tipi.
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub decimals: u8,
    /// higher = più è meglio, lower = meno è meglio, none = neutra.
    pub better: String,
    /// Giorni indietro a cui si riferisce il valore inserito: 1 = "inserito oggi, vale per ieri".
    #[serde(default)]
    pub lag: u8,
    /// Promemoria della scala (es. "1 = non riesco ad alzarmi · 10 = tutto senza fatica").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// Categoria in cui mostrarla (es. "Mattino", "Sera"); vuota = "Personali". Campo facoltativo:
    /// i file senza si leggono come prima e un lettore vecchio lo ignora.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Frase per ogni livello: `scale` 10 voci (indice = valore − 1), `yesno` 2 voci [no, sì];
    /// una voce vuota = nessuna frase. Vuoto = si mostra `hint` come prima.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
    /// Descrizione della metrica (si apre con un tocco sulla sua sezione).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Varianti inglesi (facoltative) dei testi scritti dall'utente: con l'app in inglese si mostrano
    /// queste; vuote = si torna all'italiano (per `levels_en` voce per voce).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_en: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint_en: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description_en: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels_en: Vec<String>,
    pub created: i64,
}

/// Categoria delle metriche senza `group`.
pub const DEFAULT_GROUP: &str = "Personali";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Value {
    pub metric: String,
    pub date: NaiveDate,
    pub value: f64,
    pub updated: i64,
}

impl Def {
    fn validate(&self) -> Result<()> {
        if !valid_name(&self.id) {
            bail!("id non valido");
        }
        if self.name.trim().is_empty() {
            bail!("nome vuoto");
        }
        if !KINDS.contains(&self.kind.as_str()) {
            bail!("tipo non valido: {}", self.kind);
        }
        if !BETTER.contains(&self.better.as_str()) {
            bail!("direzione non valida: {}", self.better);
        }
        if self.group.trim().chars().count() > 40 || self.group.chars().any(char::is_control) {
            bail!("categoria non valida");
        }
        let want = match self.kind.as_str() {
            "scale" => 10,
            "yesno" => 2,
            _ => 0,
        };
        for levels in [&self.levels, &self.levels_en] {
            if !levels.is_empty() && levels.len() != want {
                bail!("frasi dei livelli: ne servono {want} per «{}»", self.kind);
            }
            if levels.iter().any(|l| l.chars().count() > 200 || l.chars().any(char::is_control)) {
                bail!("frase di un livello non valida");
            }
        }
        for d in [&self.description, &self.description_en] {
            if d.chars().count() > 2000 || d.chars().any(|c| c.is_control() && c != '\n') {
                bail!("descrizione non valida");
            }
        }
        for t in [&self.name_en, &self.hint_en] {
            if t.chars().count() > 200 || t.chars().any(char::is_control) {
                bail!("testo inglese non valido");
            }
        }
        if self.lag > 7 {
            bail!("ritardo non valido: {}", self.lag);
        }
        Ok(())
    }

    pub fn check(&self, v: f64) -> Result<()> {
        let ok = v.is_finite()
            && match self.kind.as_str() {
                "percent" => (0.0..=100.0).contains(&v),
                "yesno" => v == 0.0 || v == 1.0,
                "scale" => (1.0..=10.0).contains(&v),
                _ => true,
            };
        if !ok {
            bail!("valore fuori scala per «{}»", self.name);
        }
        Ok(())
    }

    /// Categoria mostrata: `group` senza spazi ai bordi, o "Personali".
    pub fn group_name(&self) -> &str {
        let g = self.group.trim();
        if g.is_empty() { DEFAULT_GROUP } else { g }
    }

    pub fn to_metric(&self) -> Metric {
        let (unit, dec) = match self.kind.as_str() {
            "percent" => ("%", self.decimals),
            "yesno" => ("sì/no", 0),
            "scale" => ("/10", 1),
            _ => (self.unit.as_str(), self.decimals),
        };
        let mut m = Metric::new(&format!("custom.{}", self.id), self.name.trim(), unit, self.group_name(), dec);
        m.better = self.better.clone();
        m.name_en = self.name_en.trim().to_string();
        m
    }
}

pub fn save_def(vault: &Vault, pk: &PublicKey, device: &str, def: &Def) -> Result<()> {
    def.validate()?;
    let rel = Vault::rel_path(device, DEFS, &def.id)?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(def)?)
}

/// Elimina la definizione da tutti i dispositivi (i valori restano, ma non si mostrano più).
pub fn delete_def(vault: &Vault, id: &str) -> Result<()> {
    if !valid_name(id) {
        bail!("id non valido");
    }
    for rel in vault.list()? {
        if rel.ends_with(&format!("/{DEFS}/{id}.glc")) {
            std::fs::remove_file(vault.root.join(&rel))?;
        }
    }
    Ok(())
}

pub fn save_value(vault: &Vault, pk: &PublicKey, device: &str, def: &Def, v: &Value) -> Result<()> {
    if v.metric != def.id {
        bail!("valore di un'altra metrica");
    }
    def.check(v.value)?;
    let rel = Vault::rel_path(device, VALUES, &format!("{}_{}", v.metric, v.date))?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(v)?)
}

/// Toglie il valore di un giorno (da tutti i dispositivi): il giorno torna "non inserito".
pub fn delete_value(vault: &Vault, metric: &str, date: NaiveDate) -> Result<()> {
    if !valid_name(metric) {
        bail!("id non valido");
    }
    let suffix = format!("/{VALUES}/{metric}_{date}.glc");
    for rel in vault.list()? {
        if rel.ends_with(&suffix) {
            std::fs::remove_file(vault.root.join(&rel))?;
        }
    }
    Ok(())
}

/// Definizioni (per id, la più recente) e metriche con i valori.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<(Vec<Def>, Vec<Metric>)> {
    let mut defs: HashMap<String, Def> = HashMap::new();
    let mut values: HashMap<(String, NaiveDate), Value> = HashMap::new();
    let (def_dir, val_dir) = (format!("/{DEFS}/"), format!("/{VALUES}/"));
    let rels: Vec<String> = vault.list()?.into_iter().filter(|r| r.contains(&def_dir) || r.contains(&val_dir)).collect();
    // Si decifra in parallelo, poi si unisce nell'ordine dell'elenco (risultato deterministico).
    let plains = crate::par_map(&rels, |rel| crate::read_cached(vault, sk, rel).ok());
    for (rel, plain) in rels.iter().zip(plains) {
        let is_def = rel.contains(&def_dir);
        let Some(plain) = plain else { continue };
        if is_def {
            if let Ok(d) = serde_json::from_slice::<Def>(&plain) {
                // Stesso id su più dispositivi (es. modificata altrove): vince la versione più recente.
                if defs.get(&d.id).is_none_or(|old| old.created <= d.created) {
                    defs.insert(d.id.clone(), d);
                }
            }
        } else if let Ok(v) = serde_json::from_slice::<Value>(&plain) {
            let key = (v.metric.clone(), v.date);
            if values.get(&key).is_none_or(|old| old.updated <= v.updated) {
                values.insert(key, v);
            }
        }
    }
    let mut by_metric: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for v in values.into_values() {
        by_metric.entry(v.metric.clone()).or_default().push(v);
    }
    let mut defs: Vec<Def> = defs.into_values().collect();
    // Ordine stabile (anche il widget chiede in questo ordine): creazione, poi id.
    defs.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
    let metrics = defs
        .iter()
        .map(|d| {
            let mut m = d.to_metric();
            for v in by_metric.get(&d.id).into_iter().flatten() {
                m.days.insert(v.date, v.value);
            }
            m
        })
        .collect();
    Ok((defs, metrics))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_vault as vault;

    fn def(kind: &str) -> Def {
        Def { id: "c1".into(), name: "Corsa".into(), kind: kind.into(), unit: "volte".into(), decimals: 0, better: "lower".into(), lag: 0, hint: String::new(), group: String::new(), levels: vec![], description: String::new(), name_en: String::new(), hint_en: String::new(), description_en: String::new(), levels_en: vec![], created: 1 }
    }

    fn val(date: &str, value: f64, updated: i64) -> Value {
        Value { metric: "c1".into(), date: date.parse().unwrap(), value, updated }
    }

    #[test]
    fn definizione_valori_e_ultimo_vince() {
        let (_d, v, pk, sk) = vault();
        let d = def("number");
        save_def(&v, &pk, "tel-a", &d).unwrap();
        save_value(&v, &pk, "tel-a", &d, &val("2026-11-12", 3.0, 10)).unwrap();
        save_value(&v, &pk, "tel-a", &d, &val("2026-11-12", 4.0, 20)).unwrap(); // stesso file: sovrascrive
        save_value(&v, &pk, "pc-b", &d, &val("2026-11-12", 9.0, 15)).unwrap(); // altro dispositivo, più vecchio
        save_value(&v, &pk, "tel-a", &d, &val("2026-11-13", 1.0, 30)).unwrap();
        let (defs, ms) = load(&v, &sk).unwrap();
        assert_eq!(defs, vec![d]);
        let m = &ms[0];
        assert_eq!(m.id, "custom.c1");
        assert_eq!(m.group, "Personali");
        assert_eq!(m.better, "lower");
        assert_eq!(m.unit, "volte");
        assert_eq!(m.days[&"2026-11-12".parse().unwrap()], 4.0);
        assert_eq!(m.days.len(), 2);
        delete_value(&v, "c1", "2026-11-12".parse().unwrap()).unwrap();
        assert_eq!(load(&v, &sk).unwrap().1[0].days.len(), 1, "tolto da tutti i dispositivi");
        delete_def(&v, "c1").unwrap();
        assert!(load(&v, &sk).unwrap().0.is_empty());
    }

    #[test]
    fn categoria_facoltativa_e_compatibile() {
        // File di prima (senza `group`): si legge, categoria "Personali", e riscritto resta senza il campo.
        let old: Def = serde_json::from_str(r#"{"id":"c1","name":"Stress","kind":"scale","better":"lower","created":1}"#).unwrap();
        assert_eq!(old.group, "");
        assert_eq!(old.to_metric().group, "Personali");
        assert!(!serde_json::to_string(&old).unwrap().contains("group"));
        let new: Def = serde_json::from_str(r#"{"id":"c2","name":"Calo","kind":"scale","better":"lower","group":"Sera","created":2}"#).unwrap();
        assert_eq!(new.to_metric().group, "Sera");
        assert_eq!(Def { group: "  ".into(), ..new.clone() }.to_metric().group, "Personali");
        // Round trip cifrato: la categoria arriva alla metrica.
        let (_d, v, pk, sk) = vault();
        save_def(&v, &pk, "tel-a", &new).unwrap();
        save_def(&v, &pk, "tel-a", &old).unwrap();
        let (defs, ms) = load(&v, &sk).unwrap();
        assert_eq!(defs.iter().map(|d| d.group_name()).collect::<Vec<_>>(), ["Personali", "Sera"]);
        assert_eq!(ms[1].group, "Sera");
        assert!(save_def(&v, &pk, "tel-a", &Def { group: "x".repeat(41), ..new.clone() }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { group: "a\nb".into(), ..new }).is_err());
    }

    #[test]
    fn livelli_e_descrizione_facoltativi() {
        // File di prima: si legge, campi vuoti, riscritto resta senza i campi nuovi.
        let old: Def = serde_json::from_str(r#"{"id":"c1","name":"Fisico","kind":"scale","better":"higher","hint":"1 = a letto","created":1}"#).unwrap();
        assert!(old.levels.is_empty() && old.description.is_empty());
        let j = serde_json::to_string(&old).unwrap();
        assert!(!j.contains("levels") && !j.contains("description"));
        // Un lettore vecchio (senza i campi) li ignora: serde non rifiuta i campi sconosciuti.
        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        struct Vecchia { id: String, name: String, kind: String, better: String, created: i64 }
        let full = Def {
            levels: (1..=10).map(|i| if i == 4 { String::new() } else { format!("livello {i}") }).collect(),
            description: "Come mi sento nel corpo.\nAl mattino.".into(),
            ..old.clone()
        };
        let j = serde_json::to_string(&full).unwrap();
        assert!(serde_json::from_str::<Vecchia>(&j).is_ok());
        let back: Def = serde_json::from_str(&j).unwrap();
        assert_eq!(back, full);
        // Round trip cifrato e controlli.
        let (_d, v, pk, sk) = vault();
        save_def(&v, &pk, "tel-a", &full).unwrap();
        assert_eq!(load(&v, &sk).unwrap().0[0].levels[4], "livello 5");
        assert!(save_def(&v, &pk, "tel-a", &Def { levels: vec!["a".into(); 9], ..full.clone() }).is_err());
        let yn = Def { kind: "yesno".into(), levels: vec!["no".into(), "sì".into()], ..old.clone() };
        assert!(save_def(&v, &pk, "tel-a", &yn).is_ok());
        assert!(save_def(&v, &pk, "tel-a", &Def { kind: "number".into(), ..yn.clone() }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { levels: vec!["a\tb".into(), "".into()], ..yn }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { description: "x".repeat(2001), ..old }).is_err());
    }

    #[test]
    fn varianti_inglesi_facoltative() {
        let old: Def = serde_json::from_str(r#"{"id":"c1","name":"Chiarezza mentale","kind":"scale","better":"higher","created":1}"#).unwrap();
        assert!(old.name_en.is_empty() && old.hint_en.is_empty() && old.description_en.is_empty() && old.levels_en.is_empty());
        assert!(!serde_json::to_string(&old).unwrap().contains("_en"));
        assert_eq!(old.to_metric().name_en, "");
        assert!(!serde_json::to_string(&old.to_metric()).unwrap().contains("name_en"));
        let en = Def {
            name_en: "Mental clarity".into(),
            hint_en: "1 = fog · 10 = sharp".into(),
            description_en: "How clear my head felt.".into(),
            levels_en: (1..=10).map(|i| if i < 3 { format!("level {i}") } else { String::new() }).collect(),
            ..old.clone()
        };
        let back: Def = serde_json::from_str(&serde_json::to_string(&en).unwrap()).unwrap();
        assert_eq!(back, en);
        assert_eq!(en.to_metric().name_en, "Mental clarity");
        let (_d, v, pk, sk) = vault();
        save_def(&v, &pk, "tel-a", &en).unwrap();
        assert_eq!(load(&v, &sk).unwrap().1[0].name_en, "Mental clarity");
        assert!(save_def(&v, &pk, "tel-a", &Def { levels_en: vec!["x".into(); 3], ..en.clone() }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { name_en: "a\nb".into(), ..en }).is_err());
    }

    #[test]
    fn controlli() {
        let (_d, v, pk, _sk) = vault();
        assert!(save_def(&v, &pk, "tel-a", &Def { kind: "boh".into(), ..def("number") }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { better: "x".into(), ..def("number") }).is_err());
        assert!(save_def(&v, &pk, "tel-a", &Def { name: " ".into(), ..def("number") }).is_err());
        let p = def("percent");
        assert!(save_value(&v, &pk, "tel-a", &p, &val("2026-11-12", 101.0, 1)).is_err());
        assert!(save_value(&v, &pk, "tel-a", &p, &val("2026-11-12", 50.0, 1)).is_ok());
        assert!(save_value(&v, &pk, "tel-a", &def("yesno"), &val("2026-11-12", 0.5, 1)).is_err());
        assert!(save_value(&v, &pk, "tel-a", &def("scale"), &val("2026-11-12", 0.0, 1)).is_err());
        assert!(save_value(&v, &pk, "tel-a", &def("number"), &val("2026-11-12", f64::NAN, 1)).is_err());
    }
}
