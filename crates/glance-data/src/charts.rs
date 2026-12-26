//! Grafici della schermata principale condivisi fra telefono e PC (opzione dell'app). Ogni dispositivo scrive la sua
//! copia, `data/<dispositivo>/charts/charts.glc`; vale la più recente. Spenta, l'opzione resta scritta (`on: false`).

use anyhow::{Result, bail};
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "charts";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Doc {
    pub format: u32,
    /// Ultima modifica, millisecondi Unix.
    pub updated: i64,
    pub on: bool,
    pub charts: Vec<Chart>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Chart {
    pub id: String,
    pub name: String,
    pub metrics: Vec<String>,
}

pub fn save(vault: &Vault, pk: &PublicKey, device: &str, d: &Doc) -> Result<()> {
    if d.format != 1 {
        bail!("formato non supportato: {}", d.format);
    }
    vault.write_sealed(pk, &Vault::rel_path(device, SOURCE, SOURCE)?, &serde_json::to_vec(d)?)
}

/// La versione più recente fra tutti i dispositivi; a pari ora decide il percorso, uguale per tutti.
pub fn load(vault: &Vault, sk: &SecretKey) -> Result<Option<Doc>> {
    let read = |rel: &String| crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<Doc>(&p).ok()).filter(|d| d.format == 1);
    let mut rels: Vec<String> = vault.list()?.into_iter().filter(|r| crate::device_of(r, SOURCE).is_some()).collect();
    rels.sort();
    Ok(rels.iter().filter_map(read).max_by_key(|d| d.updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vince_il_piu_recente() {
        let (_d, v, pk, sk) = crate::test_vault();
        assert_eq!(load(&v, &sk).unwrap(), None);
        let doc = |updated, on, m: &str| Doc { format: 1, updated, on, charts: vec![Chart { id: "c1".into(), name: "Sonno".into(), metrics: vec![m.into()] }] };
        save(&v, &pk, "tel-a", &doc(5, true, "gb.sleep")).unwrap();
        save(&v, &pk, "pc-a", &doc(9, true, "gb.hrv")).unwrap();
        assert_eq!(load(&v, &sk).unwrap(), Some(doc(9, true, "gb.hrv")));
        save(&v, &pk, "tel-a", &doc(10, false, "gb.sleep")).unwrap();
        assert!(!load(&v, &sk).unwrap().unwrap().on);
        assert!(save(&v, &pk, "tel-a", &Doc { format: 2, ..doc(11, true, "x") }).is_err());
    }
}
