//! Sblocchi del telefono: quante volte al giorno. Li conta l'app Android dal registro d'uso del
//! sistema; un file cifrato per giorno, `data/<dispositivo>/phone-unlocks/<AAAA-MM-GG>.glc`,
//! riscritto mentre il giorno va avanti.

use crate::Metric;
use anyhow::{Result, bail};
use chrono::NaiveDate;
use glance_core::{PublicKey, SecretKey, Vault};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "phone-unlocks";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Day {
    pub format: u32,
    pub date: NaiveDate,
    pub count: u32,
    /// Momento del conteggio (secondi Unix).
    pub updated: i64,
}

pub fn save(vault: &Vault, pk: &PublicKey, device: &str, day: &Day) -> Result<()> {
    if day.format != 1 {
        bail!("formato non supportato: {}", day.format);
    }
    let rel = Vault::rel_path(device, SOURCE, &day.date.to_string())?;
    vault.write_sealed(pk, &rel, &serde_json::to_vec(day)?)
}

/// Metrica `phone.unlocks`; con più telefoni si sommano gli sblocchi dello stesso giorno.
pub fn load(vault: &Vault, sk: &SecretKey, today: NaiveDate) -> Result<Vec<Metric>> {
    let rels: Vec<String> = vault.list()?.into_iter().filter(|r| crate::device_of(r, SOURCE).is_some()).collect();
    let days = crate::par_map(&rels, |rel| crate::read_cached(vault, sk, rel).ok().and_then(|p| serde_json::from_slice::<Day>(&p).ok()));
    let mut m = Metric::new("phone.unlocks", "Sblocchi", "", "Telefono", 0).with_better("lower");
    for d in days.into_iter().flatten().filter(|d| d.format == 1 && d.date <= today) {
        m.add(d.date, f64::from(d.count));
    }
    Ok(vec![m])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riscrive_il_giorno_e_somma_i_telefoni() {
        let (_d, v, pk, sk) = crate::test_vault();
        let day = |date: &str, count| Day { format: 1, date: date.parse().unwrap(), count, updated: 1 };
        save(&v, &pk, "tel-a", &day("2026-12-23", 80)).unwrap();
        save(&v, &pk, "tel-a", &day("2026-12-24", 5)).unwrap();
        save(&v, &pk, "tel-a", &day("2026-12-24", 12)).unwrap();
        save(&v, &pk, "tel-b", &day("2026-12-24", 3)).unwrap();
        save(&v, &pk, "tel-a", &day("2026-12-25", 9)).unwrap();
        let ms = load(&v, &sk, "2026-12-24".parse().unwrap()).unwrap();
        let got: Vec<(String, f64)> = ms[0].days.iter().map(|(d, v)| (d.to_string(), *v)).collect();
        assert_eq!(got, [("2026-12-23".to_string(), 80.0), ("2026-12-24".to_string(), 15.0)]);
        assert!(save(&v, &pk, "tel-a", &Day { format: 2, ..day("2026-12-24", 1) }).is_err());
    }
}
