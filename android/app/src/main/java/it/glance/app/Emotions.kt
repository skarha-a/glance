package it.glance.app

/**
 * Ruota delle emozioni a tre anelli (Feeling Wheel, versione di G. Roberts):
 * 7 emozioni di base → secondarie → specifiche. Gli id (inglesi, stabili) formano il
 * percorso salvato negli eventi ("angry/let_down/betrayed"); i nomi sono in italiano.
 */
data class Emotion(val id: String, val it: String, val children: List<Emotion> = emptyList()) {
    /** Nome nella lingua scelta: in inglese dall'id ("let_down" → "Let down"). */
    val name: String get() = if (L.en) id.replace('_', ' ').replaceFirstChar { c -> c.uppercase() } else it
}

private fun e(id: String, name: String, vararg children: Emotion) = Emotion(id, name, children.toList())
private fun leaf(a: Pair<String, String>, b: Pair<String, String>) = arrayOf(Emotion(a.first, a.second), Emotion(b.first, b.second))
private fun s(id: String, name: String, a: Pair<String, String>, b: Pair<String, String>) = e(id, name, *leaf(a, b))

object Wheel {
    val core: List<Emotion> = listOf(
        e(
            "happy", "Felice",
            s("playful", "Giocoso", "aroused" to "Eccitato", "cheeky" to "Sfacciato"),
            s("content", "Soddisfatto", "free" to "Libero", "joyful" to "Gioioso"),
            s("interested", "Interessato", "curious" to "Curioso", "inquisitive" to "Indagatore"),
            s("proud", "Orgoglioso", "successful" to "Realizzato", "confident" to "Sicuro di sé"),
            s("accepted", "Accettato", "respected" to "Rispettato", "valued" to "Apprezzato"),
            s("powerful", "Forte", "courageous" to "Coraggioso", "creative" to "Creativo"),
            s("peaceful", "Sereno", "loving" to "Amorevole", "thankful" to "Grato"),
            s("trusting", "Fiducioso", "sensitive" to "Sensibile", "intimate" to "Intimo"),
            s("optimistic", "Ottimista", "hopeful" to "Speranzoso", "inspired" to "Ispirato"),
        ),
        e(
            "sad", "Triste",
            s("lonely", "Solo", "isolated" to "Isolato", "abandoned" to "Abbandonato"),
            s("vulnerable", "Vulnerabile", "victimised" to "Vittima", "fragile" to "Fragile"),
            s("despair", "Disperato", "grief" to "Addolorato", "powerless" to "Impotente"),
            s("guilty", "Colpevole", "ashamed" to "Vergognoso", "remorseful" to "Pentito"),
            s("depressed", "Depresso", "inferior" to "Inferiore", "empty" to "Vuoto"),
            s("hurt", "Ferito", "embarrassed" to "Imbarazzato", "disappointed" to "Deluso"),
        ),
        e(
            "disgusted", "Disgustato",
            s("disapproving", "Contrario", "judgmental" to "Giudicante", "embarrassed" to "Imbarazzato"),
            s("disappointed", "Deluso", "appalled" to "Sconcertato", "revolted" to "Nauseato"),
            s("awful", "Schifato", "nauseated" to "Ripugnato", "detestable" to "Detestabile"),
            s("repelled", "Respinto", "horrified" to "Inorridito", "hesitant" to "Esitante"),
        ),
        e(
            "angry", "Arrabbiato",
            s("let_down", "Deluso", "betrayed" to "Tradito", "resentful" to "Risentito"),
            s("humiliated", "Umiliato", "disrespected" to "Non rispettato", "ridiculed" to "Deriso"),
            s("bitter", "Amareggiato", "indignant" to "Indignato", "violated" to "Violato"),
            s("mad", "Furente", "furious" to "Furioso", "jealous" to "Geloso"),
            s("aggressive", "Aggressivo", "provoked" to "Provocato", "hostile" to "Ostile"),
            s("frustrated", "Frustrato", "infuriated" to "Infuriato", "annoyed" to "Infastidito"),
            s("distant", "Distante", "withdrawn" to "Chiuso", "numb" to "Intorpidito"),
            s("critical", "Critico", "sceptical" to "Scettico", "dismissive" to "Sprezzante"),
        ),
        e(
            "fearful", "Impaurito",
            s("scared", "Spaventato", "helpless" to "Indifeso", "frightened" to "Terrorizzato"),
            s("anxious", "Ansioso", "overwhelmed" to "Sopraffatto", "worried" to "Preoccupato"),
            s("insecure", "Insicuro", "inadequate" to "Inadeguato", "inferior" to "Inferiore"),
            s("weak", "Debole", "worthless" to "Senza valore", "insignificant" to "Insignificante"),
            s("rejected", "Rifiutato", "excluded" to "Escluso", "persecuted" to "Perseguitato"),
            s("threatened", "Minacciato", "nervous" to "Nervoso", "exposed" to "Esposto"),
        ),
        e(
            "bad", "Giù",
            s("bored", "Annoiato", "indifferent" to "Indifferente", "apathetic" to "Apatico"),
            s("busy", "Indaffarato", "pressured" to "Sotto pressione", "rushed" to "Di fretta"),
            s("stressed", "Stressato", "overwhelmed" to "Sopraffatto", "out_of_control" to "Fuori controllo"),
            s("tired", "Stanco", "sleepy" to "Assonnato", "unfocussed" to "Distratto"),
        ),
        e(
            "surprised", "Sorpreso",
            s("startled", "Colto alla sprovvista", "shocked" to "Scioccato", "dismayed" to "Sgomento"),
            s("confused", "Confuso", "disillusioned" to "Disilluso", "perplexed" to "Perplesso"),
            s("amazed", "Stupito", "astonished" to "Sbalordito", "awe" to "Meravigliato"),
            s("excited", "Entusiasta", "eager" to "Impaziente", "energetic" to "Energico"),
        ),
    )

    /** Catena di emozioni del percorso ("angry/let_down/betrayed" → 3 voci); parti sconosciute ignorate. */
    fun chain(path: String?): List<Emotion> {
        if (path.isNullOrEmpty()) return emptyList()
        val out = mutableListOf<Emotion>()
        var level = core
        for (id in path.split('/')) {
            val em = level.firstOrNull { it.id == id } ?: break
            out += em
            level = em.children
        }
        return out
    }

    fun path(chain: List<Emotion>): String? = chain.takeIf { it.isNotEmpty() }?.joinToString("/") { it.id }

    fun label(path: String?): String = chain(path).joinToString(" › ") { it.name }
}
