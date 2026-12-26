//! Riepilogo di tutte le metriche: `cargo run --release -p glance-data --example riepilogo -- ~/share`
//! Il PC si legge solo con GLANCE_PASSWORD impostata (altrimenti si salta).

use std::path::PathBuf;

fn main() {
    let base = PathBuf::from(std::env::args().nth(1).expect("cartella"));
    let sk = std::env::var("GLANCE_PASSWORD")
        .ok()
        .and_then(|p| glance_core::Vault::new(base.join("glance")).unlock(&p).ok());
    let today = chrono::Local::now().date_naive();
    let t = std::time::Instant::now();
    let ds = glance_data::load_all(&base, sk.as_ref(), today);
    println!("caricato in {:?}", t.elapsed());
    let t2 = std::time::Instant::now();
    let _ = glance_data::load_all(&base, sk.as_ref(), today);
    println!("seconda lettura (cache) in {:?}", t2.elapsed());
    for m in &ds.metrics {
        let (Some(d0), Some(d1)) = (m.days.keys().next(), m.days.keys().last()) else { continue };
        let last7: Vec<String> = m.days.values().rev().take(7).rev().map(|v| format!("{v:.*}", m.decimals as usize)).collect();
        println!("{:<14} {:<24} {} giorni ({d0} … {d1})  ultimi: {}", m.id, m.name, m.days.len(), last7.join(" "));
    }
    for e in &ds.errors {
        println!("ERRORE {e}");
    }
    println!("cibi per i grafici: {} ({} giorni-cibo)", ds.foods.len(), ds.foods.iter().map(|f| f.days.len()).sum::<usize>());
    println!("JSON: {} byte", serde_json::to_string(&ds).unwrap().len());
}
