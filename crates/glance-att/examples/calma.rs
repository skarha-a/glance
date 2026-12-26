//! Una sessione di respiro o meditazione in un file, per ascoltarla: `calma <suoni> <impostazioni JSON> <uscita.f32>`
//! (stereo, 48 kHz, float). Stampa i momenti. Non scrive nel vault.
use glance_att::{att, calma};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[1]);
    let s: calma::Settings = serde_json::from_str(&a[2]).unwrap();
    let r = calma::build(dir, &att::categories(dir), &s, None).unwrap();
    println!("{:.1} s, {} respiri, ultimo {:?}", r.seconds, r.guide.breaths().len(), r.guide.breaths().last());
    let b: Vec<u8> = r.mix.flat_map(f32::to_le_bytes).collect();
    std::fs::write(&a[3], b).unwrap();
}
