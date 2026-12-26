//! Nomi delle categorie di suoni nelle due lingue.

use glance_core::lang::en;

/// Categoria di suoni: quelle di `suoni.py` hanno il nome inglese, le altre quello della cartella.
pub fn category(id: &str) -> String {
    let name = match id {
        _ if !en() => id,
        "campane" => "Bells",
        "campanelle-a-vento" => "Wind chimes",
        "cani" => "Dogs",
        "chitarra" => "Guitar",
        "cicale" => "Cicadas",
        "fuoco" => "Fire",
        "gatti" => "Cats",
        "grilli" => "Crickets",
        "martello" => "Hammer",
        "onde-del-mare" => "Sea waves",
        "orologio" => "Clock",
        "passi" => "Footsteps",
        "pianoforte" => "Piano",
        "pioggia" => "Rain",
        "rane" => "Frogs",
        "scrittura-a-mano" => "Handwriting",
        "sega" => "Saw",
        "stoviglie" => "Dishes",
        "tastiera" => "Keyboard",
        "treno" => "Trains",
        "uccelli" => "Birds",
        "voce-femminile" => "Female voice",
        "voce-maschile" => "Male voice",
        id => id,
    };
    crate::att::label(name)
}
