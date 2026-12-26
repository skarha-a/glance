//! Nomi italiani della ruota delle emozioni (stessi id e nomi di `Emotions.kt` dell'app Android).

/// Nome dell'emozione più precisa del percorso (`sad/despair` → "Disperato"); se una parte non si
/// conosce, quello dell'ultimo livello noto, o il percorso com'è.
pub fn label(path: &str) -> std::borrow::Cow<'_, str> {
    if glance_core::lang::en() {
        return crate::att::label(path.rsplit('/').next().unwrap_or(path)).into();
    }
    italian(path).into()
}

fn italian(path: &str) -> &str {
    let mut p = path;
    loop {
        if let Some((_, n)) = NAMES.iter().find(|(id, _)| *id == p) {
            return n;
        }
        match p.rfind('/') {
            Some(i) => p = &p[..i],
            None => return path,
        }
    }
}

#[rustfmt::skip]
const NAMES: &[(&str, &str)] = &[
    ("happy", "Felice"),
    ("happy/playful", "Giocoso"),
    ("happy/playful/aroused", "Eccitato"),
    ("happy/playful/cheeky", "Sfacciato"),
    ("happy/content", "Soddisfatto"),
    ("happy/content/free", "Libero"),
    ("happy/content/joyful", "Gioioso"),
    ("happy/interested", "Interessato"),
    ("happy/interested/curious", "Curioso"),
    ("happy/interested/inquisitive", "Indagatore"),
    ("happy/proud", "Orgoglioso"),
    ("happy/proud/successful", "Realizzato"),
    ("happy/proud/confident", "Sicuro di sé"),
    ("happy/accepted", "Accettato"),
    ("happy/accepted/respected", "Rispettato"),
    ("happy/accepted/valued", "Apprezzato"),
    ("happy/powerful", "Forte"),
    ("happy/powerful/courageous", "Coraggioso"),
    ("happy/powerful/creative", "Creativo"),
    ("happy/peaceful", "Sereno"),
    ("happy/peaceful/loving", "Amorevole"),
    ("happy/peaceful/thankful", "Grato"),
    ("happy/trusting", "Fiducioso"),
    ("happy/trusting/sensitive", "Sensibile"),
    ("happy/trusting/intimate", "Intimo"),
    ("happy/optimistic", "Ottimista"),
    ("happy/optimistic/hopeful", "Speranzoso"),
    ("happy/optimistic/inspired", "Ispirato"),
    ("sad", "Triste"),
    ("sad/lonely", "Solo"),
    ("sad/lonely/isolated", "Isolato"),
    ("sad/lonely/abandoned", "Abbandonato"),
    ("sad/vulnerable", "Vulnerabile"),
    ("sad/vulnerable/victimised", "Vittima"),
    ("sad/vulnerable/fragile", "Fragile"),
    ("sad/despair", "Disperato"),
    ("sad/despair/grief", "Addolorato"),
    ("sad/despair/powerless", "Impotente"),
    ("sad/guilty", "Colpevole"),
    ("sad/guilty/ashamed", "Vergognoso"),
    ("sad/guilty/remorseful", "Pentito"),
    ("sad/depressed", "Depresso"),
    ("sad/depressed/inferior", "Inferiore"),
    ("sad/depressed/empty", "Vuoto"),
    ("sad/hurt", "Ferito"),
    ("sad/hurt/embarrassed", "Imbarazzato"),
    ("sad/hurt/disappointed", "Deluso"),
    ("disgusted", "Disgustato"),
    ("disgusted/disapproving", "Contrario"),
    ("disgusted/disapproving/judgmental", "Giudicante"),
    ("disgusted/disapproving/embarrassed", "Imbarazzato"),
    ("disgusted/disappointed", "Deluso"),
    ("disgusted/disappointed/appalled", "Sconcertato"),
    ("disgusted/disappointed/revolted", "Nauseato"),
    ("disgusted/awful", "Schifato"),
    ("disgusted/awful/nauseated", "Ripugnato"),
    ("disgusted/awful/detestable", "Detestabile"),
    ("disgusted/repelled", "Respinto"),
    ("disgusted/repelled/horrified", "Inorridito"),
    ("disgusted/repelled/hesitant", "Esitante"),
    ("angry", "Arrabbiato"),
    ("angry/let_down", "Deluso"),
    ("angry/let_down/betrayed", "Tradito"),
    ("angry/let_down/resentful", "Risentito"),
    ("angry/humiliated", "Umiliato"),
    ("angry/humiliated/disrespected", "Non rispettato"),
    ("angry/humiliated/ridiculed", "Deriso"),
    ("angry/bitter", "Amareggiato"),
    ("angry/bitter/indignant", "Indignato"),
    ("angry/bitter/violated", "Violato"),
    ("angry/mad", "Furente"),
    ("angry/mad/furious", "Furioso"),
    ("angry/mad/jealous", "Geloso"),
    ("angry/aggressive", "Aggressivo"),
    ("angry/aggressive/provoked", "Provocato"),
    ("angry/aggressive/hostile", "Ostile"),
    ("angry/frustrated", "Frustrato"),
    ("angry/frustrated/infuriated", "Infuriato"),
    ("angry/frustrated/annoyed", "Infastidito"),
    ("angry/distant", "Distante"),
    ("angry/distant/withdrawn", "Chiuso"),
    ("angry/distant/numb", "Intorpidito"),
    ("angry/critical", "Critico"),
    ("angry/critical/sceptical", "Scettico"),
    ("angry/critical/dismissive", "Sprezzante"),
    ("fearful", "Impaurito"),
    ("fearful/scared", "Spaventato"),
    ("fearful/scared/helpless", "Indifeso"),
    ("fearful/scared/frightened", "Terrorizzato"),
    ("fearful/anxious", "Ansioso"),
    ("fearful/anxious/overwhelmed", "Sopraffatto"),
    ("fearful/anxious/worried", "Preoccupato"),
    ("fearful/insecure", "Insicuro"),
    ("fearful/insecure/inadequate", "Inadeguato"),
    ("fearful/insecure/inferior", "Inferiore"),
    ("fearful/weak", "Debole"),
    ("fearful/weak/worthless", "Senza valore"),
    ("fearful/weak/insignificant", "Insignificante"),
    ("fearful/rejected", "Rifiutato"),
    ("fearful/rejected/excluded", "Escluso"),
    ("fearful/rejected/persecuted", "Perseguitato"),
    ("fearful/threatened", "Minacciato"),
    ("fearful/threatened/nervous", "Nervoso"),
    ("fearful/threatened/exposed", "Esposto"),
    ("bad", "Giù"),
    ("bad/bored", "Annoiato"),
    ("bad/bored/indifferent", "Indifferente"),
    ("bad/bored/apathetic", "Apatico"),
    ("bad/busy", "Indaffarato"),
    ("bad/busy/pressured", "Sotto pressione"),
    ("bad/busy/rushed", "Di fretta"),
    ("bad/stressed", "Stressato"),
    ("bad/stressed/overwhelmed", "Sopraffatto"),
    ("bad/stressed/out_of_control", "Fuori controllo"),
    ("bad/tired", "Stanco"),
    ("bad/tired/sleepy", "Assonnato"),
    ("bad/tired/unfocussed", "Distratto"),
    ("surprised", "Sorpreso"),
    ("surprised/startled", "Colto alla sprovvista"),
    ("surprised/startled/shocked", "Scioccato"),
    ("surprised/startled/dismayed", "Sgomento"),
    ("surprised/confused", "Confuso"),
    ("surprised/confused/disillusioned", "Disilluso"),
    ("surprised/confused/perplexed", "Perplesso"),
    ("surprised/amazed", "Stupito"),
    ("surprised/amazed/astonished", "Sbalordito"),
    ("surprised/amazed/awe", "Meravigliato"),
    ("surprised/excited", "Entusiasta"),
    ("surprised/excited/eager", "Impaziente"),
    ("surprised/excited/energetic", "Energico"),
];

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn nomi() {
        assert_eq!(label("angry/let_down/betrayed"), "Tradito");
        assert_eq!(label("sad/boh"), "Triste");
        assert_eq!(label("boh"), "boh");
    }
}
