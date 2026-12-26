package it.glance.app

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.util.TreeMap

/** Una serie giornaliera. Un giorno assente = dato non disponibile (non zero). */
data class Metric(
    val id: String,
    val name: String,
    val unit: String,
    val group: String,
    val decimals: Int,
    val days: TreeMap<LocalDate, Double>,
    /** "higher" = più è meglio, "lower" = meno è meglio, altro = neutra. */
    val better: String = "",
    /** Nome inglese (metriche personali); vuoto = [name]. */
    val nameEn: String = "",
)

/** Definizione di una metrica personalizzata (vedi crates/glance-data/src/custom.rs). */
data class CustomDef(
    val id: String,
    val name: String,
    /** number | percent | yesno | scale */
    val kind: String,
    val unit: String,
    val decimals: Int,
    /** higher | lower | none */
    val better: String,
    /** Giorni indietro a cui si riferisce il valore inserito (1 = oggi vale per ieri). */
    val lag: Int = 0,
    /** Promemoria della scala. */
    val hint: String = "",
    val created: Long,
    /** Categoria (campo `group` del file); vuota = [DEFAULT_GROUP]. */
    val group: String = "",
    /** Frase per livello: scala 10 voci (indice = valore − 1), sì/no 2 voci [no, sì]; "" = nessuna. */
    val levels: List<String> = emptyList(),
    /** Descrizione (si apre con un tocco sulla sezione della scheda Valori). */
    val description: String = "",
    /** Varianti inglesi facoltative: vuote = si mostra l'italiano (per [levelsEn] voce per voce). */
    val nameEn: String = "",
    val hintEn: String = "",
    val descriptionEn: String = "",
    val levelsEn: List<String> = emptyList(),
) {
    /** Testi nella lingua dell'app (inglese se c'è la variante, altrimenti italiano). */
    val shownName get() = pick(L.en, name, nameEn)
    val shownHint get() = pick(L.en, hint, hintEn)
    val shownDescription get() = pick(L.en, description, descriptionEn)

    val metricId get() = "custom.$id"

    /** Categoria mostrata. */
    val groupName get() = group.trim().ifEmpty { DEFAULT_GROUP }

    fun toJson(): String = JSONObject()
        .put("id", id).put("name", name).put("kind", kind).put("unit", unit)
        .put("decimals", decimals).put("better", better).put("lag", lag).put("hint", hint).put("created", created)
        .apply {
            if (group.isNotBlank()) put("group", group.trim())
            if (levels.any { it.isNotBlank() }) put("levels", JSONArray(levels.map { it.trim() }))
            if (description.isNotBlank()) put("description", description.trim())
            if (nameEn.isNotBlank()) put("name_en", nameEn.trim())
            if (hintEn.isNotBlank()) put("hint_en", hintEn.trim())
            if (descriptionEn.isNotBlank()) put("description_en", descriptionEn.trim())
            if (levelsEn.any { it.isNotBlank() }) put("levels_en", JSONArray(levelsEn.map { it.trim() }))
        }.toString()

    /** La frase del livello [value] (null se non ce n'è una). */
    fun levelPhrase(value: Double?): String? = levelPhrase(kind, levels, value, levelsEn, L.en)
}

/** Variante inglese se richiesta e non vuota, altrimenti l'italiano. */
fun pick(en: Boolean, it: String, english: String): String = if (en && english.isNotBlank()) english else it

/** Frase del livello: scala → `levels[valore − 1]`, sì/no → `levels[0 = no, 1 = sì]`; vuota o assente = null. */
fun levelPhrase(kind: String, levels: List<String>, value: Double?, levelsEn: List<String> = emptyList(), en: Boolean = false): String? {
    if (value == null) return null
    val i = when (kind) {
        "scale" -> Math.round(value).toInt() - 1
        "yesno" -> if (value >= 0.5) 1 else 0
        else -> return null
    }
    val english = if (en) levelsEn.getOrNull(i)?.trim().orEmpty() else ""
    return english.ifEmpty { levels.getOrNull(i)?.trim().orEmpty() }.takeIf { it.isNotEmpty() }
}

/** Quante frasi servono per il tipo (0 = nessuna). */
fun levelCount(kind: String) = when (kind) {
    "scale" -> 10
    "yesno" -> 2
    else -> 0
}

/** Categoria delle metriche personali senza `group` (come nel nucleo). */
const val DEFAULT_GROUP = "Personali"

/**
 * Metriche personali per categoria: le categorie nell'ordine in cui compaiono (le definizioni
 * arrivano dal nucleo per creazione), "Personali" in fondo. Dentro la categoria l'ordine resta.
 */
fun groupedByCategory(defs: List<CustomDef>): List<Pair<String, List<CustomDef>>> {
    val byGroup = LinkedHashMap<String, MutableList<CustomDef>>()
    defs.forEach { byGroup.getOrPut(it.groupName) { mutableListOf() }.add(it) }
    val default = byGroup.remove(DEFAULT_GROUP)
    return byGroup.toList() + listOfNotNull(default?.let { DEFAULT_GROUP to it })
}

/** Ordine dei gruppi nei riquadri: prima le categorie personali (come nella scheda Valori), poi gli altri. */
fun groupOrder(defs: List<CustomDef>): List<String> =
    (groupedByCategory(defs).map { it.first } + GROUP_ORDER).distinct()

/** Un'app vista al PC (ultimi 30 giorni) con la sua categoria: good | neutral | bad. */
data class PcApp(val app: String, val hours: Double, val category: String)

data class Dataset(
    val metrics: List<Metric>,
    val errors: List<String>,
    val custom: List<CustomDef> = emptyList(),
    val pcApps: List<PcApp> = emptyList(),
    /** Cibi di MacroFalco (grammi, solo i giorni in cui ci sono) da aggiungere ai grafici; id `mf.food:<nome>`. */
    val foods: List<Metric> = emptyList(),
) {
    private val foodSeries = HashMap<String, Metric>()

    fun byId(id: String): Metric? = metrics.firstOrNull { it.id == id } ?: food(id)

    /** Serie di un cibo con zero nei giorni registrati in MacroFalco senza quel cibo (quelli delle calorie). */
    fun food(id: String): Metric? = synchronized(foodSeries) {
        foodSeries[id] ?: foods.firstOrNull { it.id == id }?.let { f ->
            val logged = metrics.firstOrNull { it.id == "mf.kcal" }?.days?.keys.orEmpty()
            val days = TreeMap<LocalDate, Double>()
            logged.forEach { days[it] = 0.0 }
            days.putAll(f.days)
            f.copy(days = days).also { foodSeries[id] = it }
        }
    }
}

/** Prefisso degli id dei cibi (crates/glance-data/src/macrofalco.rs, FOOD_PREFIX). */
const val FOOD_PREFIX = "mf.food:"

fun parseDataset(json: String): Dataset {
    val o = JSONObject(json)
    fun metricsOf(key: String): List<Metric> {
        val ms = o.optJSONArray(key)
        return (0 until (ms?.length() ?: 0)).map { i ->
            val m = ms!!.getJSONObject(i)
            val days = TreeMap<LocalDate, Double>()
            val d = m.getJSONObject("days")
            for (k in d.keys()) days[LocalDate.parse(k)] = d.getDouble(k)
            Metric(m.getString("id"), m.getString("name"), m.getString("unit"), m.getString("group"), m.optInt("decimals"), days, m.optString("better"), m.optString("name_en"))
        }
    }
    val metrics = metricsOf("metrics")
    val cs = o.optJSONArray("custom")
    val custom = (0 until (cs?.length() ?: 0)).map { i ->
        val d = cs!!.getJSONObject(i)
        CustomDef(d.getString("id"), d.getString("name"), d.getString("kind"), d.optString("unit"), d.optInt("decimals"), d.optString("better", "none"), d.optInt("lag"), d.optString("hint"), d.optLong("created"), d.optString("group"),
            d.optJSONArray("levels")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty(), d.optString("description"),
            d.optString("name_en"), d.optString("hint_en"), d.optString("description_en"),
            d.optJSONArray("levels_en")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty())
    }
    val es = o.optJSONArray("errors")
    val errors = (0 until (es?.length() ?: 0)).map { es!!.getString(it) }
    val pa = o.optJSONArray("pc_apps")
    val pcApps = (0 until (pa?.length() ?: 0)).map { i ->
        val a = pa!!.getJSONObject(i)
        PcApp(a.getString("app"), a.getDouble("hours"), a.optString("category", "neutral"))
    }
    return Dataset(metrics, errors, custom, pcApps, metricsOf("foods"))
}

/** Ordine dei gruppi nella schermata. */
val GROUP_ORDER = listOf("Personali", "Emozioni", "Esercizi", "Attenzione", "Vigilanza", "PC", "Telefono", "Studio", "Alimentazione", "Sonno", "Salute", "Movimento", "Corpo", "Allenamento")

/** Evento annotato a mano, con l'emozione dalla ruota ([Wheel]). */
data class GlEvent(
    val rel: String,
    val id: String,
    val date: LocalDate,
    val time: String?,
    val text: String,
    /** Commento libero (diario). */
    val note: String,
    val emotions: List<EmotionEntry>,
    val created: Long,
) {
    /** Emozione più intensa (per il colore e il pallino nel grafico). */
    val main: EmotionEntry? get() = emotions.maxByOrNull { it.intensity ?: 0 }
}

/** Un'emozione dell'evento: percorso nella ruota e intensità del livello scelto (1–10, null = non indicata). */
data class EmotionEntry(val path: String, val intensity: Int?)

fun parseEvents(json: String): List<GlEvent> {
    val a = JSONArray(json)
    return (0 until a.length()).map { i ->
        val o = a.getJSONObject(i)
        GlEvent(
            rel = o.getString("rel"),
            id = o.getString("id"),
            date = LocalDate.parse(o.getString("date")),
            time = o.optString("time").takeIf { it.isNotEmpty() },
            text = o.getString("text"),
            note = o.optString("note"),
            emotions = o.optJSONArray("emotions")?.let { a ->
                (0 until a.length()).map { j ->
                    val e = a.getJSONObject(j)
                    EmotionEntry(e.getString("path"), e.optInt("intensity", 0).takeIf { it in 1..10 })
                }
            } ?: listOfNotNull(o.optString("emotion").takeIf { it.isNotEmpty() }?.let { EmotionEntry(it, o.optInt("intensity", 0).takeIf { i -> i in 1..10 }) }),
            created = o.optLong("created"),
        )
    }
}
