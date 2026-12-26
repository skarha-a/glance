//! Scrive (o aggiorna) la definizione di una metrica personalizzata usando solo la chiave
//! pubblica del vault: non serve la password.
//! `cargo run -p glance-data --example scrivi_metrica -- <cartella glance> <dispositivo> '<json Def>'`
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v = glance_core::Vault::new(&a[0]);
    let def: glance_data::custom::Def = serde_json::from_str(&a[2])?;
    glance_data::custom::save_def(&v, &v.public_key()?, &a[1], &def)?;
    println!("scritta {}", def.id);
    Ok(())
}
