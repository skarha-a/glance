//! A che altezza può stare ogni suono, in gradi rispetto alle orecchie di chi ascolta da seduto (circa 1,2 m da terra,
//! suoni a 2 m: il pavimento è a −36°). Un cane sta a terra, una campana su un campanile, un uccello dappertutto.
//! I nomi sono quelli delle cartelle di `suoni.py`; una categoria aggiunta a mano sta all'altezza delle orecchie.

type Range = (f32, f32);

const GROUND: f32 = -36.0;
/// Uccelli che si sentono a terra o sull'acqua.
const WALKERS: [&str; 34] = [
    "Quaglia", "Fagiano", "Tacchino", "Starna", "Pernice bianca", "Pernice rossa", "Pernice sarda", "Coturnice", "Francolino", "Gallo cedrone",
    "Gallina prataiola", "Pollo sultano", "Colino", "Re di quaglie", "Porciglione", "Voltolino", "Schiribilla", "Gallinella d'acqua", "Folaga",
    "Tuffetto", "Svasso", "Strolaga", "Tarabus", "Gobbo", "Occhione", "Anatra muta", "Cigno", "Orchetto", "Quattrocchi", "Smergo", "Uria",
    "Pulcinella di mare", "Moretta", "Fenicottero",
];
/// Uccelli che si sentono in volo, in alto.
const FLYERS: [&str; 12] = ["Rondone", "Rondine", "Balestruccio", "Aquila", "Poiana", "Nibbio", "Falco pellegrino", "Falco pecchiaiolo", "Grifone", "Biancone", "Gruccione", "Topino"];

/// Altezze possibili di un tipo; `kind` vuoto = quelle solite della categoria.
pub fn range(category: &str, kind: &str) -> Range {
    let any = |words: &[&str]| words.iter().any(|w| kind.contains(w));
    let bird = |words: &[&str]| words.iter().any(|w| kind.starts_with(w));
    let still = |el: f32| (el, el);
    match category {
        "uccelli" if bird(&WALKERS) => still(-30.0),
        "uccelli" if bird(&FLYERS) => (30.0, 75.0),
        "uccelli" => (-34.0, 70.0),
        "cani" => still(-25.0),
        "gatti" => still(-30.0),
        // Le raganelle si arrampicano sulle piante.
        "rane" if any(&["Raganella", "Coquì"]) => (-33.0, 20.0),
        "rane" => still(-33.0),
        "grilli" if any(&["arboricolo", "palme", "Cavalletta verde", "Cavalletta foglia", "termometro"]) => (-33.0, 30.0),
        "grilli" => still(-33.0),
        "cicale" => (5.0, 60.0),
        "passi" if any(&["Scale"]) => (GROUND, 20.0),
        "passi" => still(GROUND),
        "treno" if any(&["ponte"]) => (20.0, 40.0),
        "treno" => still(-20.0),
        "pianoforte" => still(-10.0),
        "chitarra" => still(-15.0),
        "tastiera" => still(-20.0),
        "stoviglie" => still(-15.0),
        "scrittura-a-mano" if any(&["Lavagna", "lavagna"]) => (0.0, 12.0),
        "scrittura-a-mano" => still(-25.0),
        "martello" if any(&["pavimento", "Paletti", "Palo"]) => still(-32.0),
        "martello" if any(&["Maniscalco"]) => still(-25.0),
        "martello" if any(&["muro", "chiodo"]) => (-5.0, 15.0),
        "martello" if any(&["Battipalo"]) => (0.0, 25.0),
        "martello" | "sega" => still(-15.0),
        "fuoco" if any(&["raffineria"]) => (35.0, 60.0),
        "fuoco" if any(&["Fornello", "Fornace", "Cannello", "Torcia"]) => still(-12.0),
        "fuoco" => still(-30.0),
        "onde-del-mare" => still(-28.0),
        "campane" if any(&["Campanaccio", "Campanelli", "a mano", "Sanctus"]) => still(-15.0),
        "campane" => (30.0, 65.0),
        "campanelle-a-vento" => (15.0, 50.0),
        "orologio" if any(&["Big Ben", "College"]) => (35.0, 60.0),
        "orologio" if any(&["polso", "Sveglia", "auto", "Metronomo"]) => still(-20.0),
        "orologio" if any(&["Pendola", "mensola"]) => still(0.0),
        "orologio" => (5.0, 25.0),
        "pioggia" if any(&["tetto", "tettoia", "tenda", "barca", "ombrello"]) => (40.0, 75.0),
        "pioggia" if any(&["acqua", "cortile", "Gocce"]) => still(GROUND),
        "pioggia" if any(&["vetri"]) => (-5.0, 15.0),
        "pioggia" if any(&["foglie", "grondaie"]) => (15.0, 50.0),
        "pioggia" => (20.0, 70.0),
        // Persone che parlano, podcast.
        _ => still(0.0),
    }
}

/// Categoria che questa tabella conosce.
fn known(category: &str) -> bool {
    range(category, "") != (0.0, 0.0) || category.starts_with("voce-")
}

/// Fra quali altezze si può mettere una categoria sulla mappa: quelle di tutti i suoi tipi.
pub fn span<'a>(category: &str, kinds: impl Iterator<Item = &'a str>) -> Range {
    if !known(category) {
        return (crate::spazio::LOW, crate::spazio::HIGH);
    }
    kinds.map(|k| range(category, k)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or(range(category, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realistiche() {
        for (c, k, from, to) in [
            ("cani", "Beagle", -36.0, -15.0),
            ("pianoforte", "Per Elisa (Beethoven)", -20.0, 0.0),
            ("uccelli", "Quaglia", -36.0, -20.0),
            ("uccelli", "Rondone comune", 20.0, 80.0),
            ("campane", "Campanaccio di mucca", -36.0, 0.0),
            ("campane", "Big Ben", 25.0, 80.0),
            ("pioggia", "Pioggia sull'acqua", -36.0, -20.0),
            ("orologio", "Ticchettio del Big Ben", 25.0, 80.0),
        ] {
            let r = range(c, k);
            assert!(r.0 >= from && r.1 <= to, "{c}/{k}: {r:?}");
        }
        let r = range("uccelli", "Merlo");
        assert!(r.0 < -30.0 && r.1 > 60.0, "gli altri uccelli stanno a terra o in alto");
        assert_eq!(span("campane", ["Big Ben", "Campanaccio di mucca"].into_iter()), (-15.0, 65.0));
        assert_eq!(span("cani", [].into_iter()), (-25.0, -25.0));
        assert_eq!(span("voce-maschile", [].into_iter()), (0.0, 0.0));
        assert_eq!(span("i-miei-suoni", [].into_iter()), (crate::spazio::LOW, crate::spazio::HIGH), "sulle altre decide chi le ha aggiunte");
    }

    /// Ogni nome della tabella esiste davvero, e le altezze sono fra quelle misurate.
    #[test]
    fn nomi_veri() {
        let json = include_str!("../../../packaging/suoni.json");
        for w in WALKERS.iter().chain(&FLYERS) {
            assert!(json.contains(&format!("\"name\": \"{w}")), "{w}");
        }
        let source = include_str!("altezze.rs").split("#[cfg(test)]").next().unwrap();
        for w in source.lines().filter(|l| l.contains("any(&[")).flat_map(|l| l.split('"').skip(3).step_by(2)) {
            assert!(json.contains(w), "{w}");
        }
        for k in json.split("\"name\": \"").skip(1).filter_map(|s| s.split('"').next()) {
            for c in ["uccelli", "rane", "grilli", "passi", "treno", "martello", "fuoco", "campane", "orologio", "pioggia"] {
                let r = range(c, k);
                assert!(r.0 <= r.1 && r.0 >= crate::spazio::LOW && r.1 <= crate::spazio::HIGH);
            }
        }
    }
}
