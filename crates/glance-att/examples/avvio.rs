//! Quanto ci mette una sessione a partire: `avvio <cartella dei suoni> [volte]`. Non scrive niente.
use glance_att::{att, sessione};
use std::path::Path;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[1]);
    let t = Instant::now();
    let all = att::categories(dir);
    println!("elenco: {} categorie in {:.2?}", all.len(), t.elapsed());
    let s = att::Settings { sounds: 7, voice: "it".into(), ..Default::default() };
    let mut v: Vec<f64> = (0..a.get(2).map_or(5, |n| n.parse().unwrap()))
        .map(|_| {
            let t = Instant::now();
            let r = sessione::build(dir, &all, &s, None, None).unwrap();
            let e = t.elapsed().as_secs_f64();
            let t = Instant::now();
            let n = r.mix.take(48_000 * 2 * 10).count();
            println!("{e:.2} s; 10 s di suono calcolati in {:.2} s ({n})", t.elapsed().as_secs_f64());
            e
        })
        .collect();
    v.sort_by(f64::total_cmp);
    println!("mediana {:.2} s, massimo {:.2} s", v[v.len() / 2], v[v.len() - 1]);
}
