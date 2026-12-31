package it.glance.app

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/** Main Quest: l'obiettivo principale come elenco di tappe (stesso file del PC, crates/glance-data/src/quest.rs). */
data class Quest(val updated: Long = 0, val name: String = "", val unit: String = "", val steps: List<QuestStep> = emptyList()) {
    /** Le colonne (es. gli anni) nell'ordine in cui compaiono; dentro, le fatte per data e poi quelle da fare come sono state messe. */
    val lines: List<QuestLine> by lazy {
        steps.groupBy { it.group }.map { (g, l) ->
            QuestLine(g, l.filter { it.done }.sortedBy { it.date ?: LocalDate.MIN } + l.filterNot { it.done })
        }
    }

    /** La prima tappa da fare della prima colonna non finita. */
    val next: QuestStep? get() = lines.firstNotNullOfOrNull { it.next }

    /** Media dei risultati numerici delle tappe fatte, pesata. */
    val average: Double? get() {
        val g = steps.filter { it.done }.mapNotNull { s -> s.grade?.let { it to s.weight } }
        val w = g.sumOf { it.second }
        return if (w > 0) g.sumOf { it.first * it.second } / w else null
    }

    /** Aggiunge la tappa (id vuoto) o sostituisce quella con lo stesso id. */
    fun with(s: QuestStep): Quest = when {
        s.id.isNotEmpty() && steps.any { it.id == s.id } -> copy(steps = steps.map { if (it.id == s.id) s else it })
        else -> copy(steps = steps + s.copy(id = "t${(steps.mapNotNull { it.id.removePrefix("t").toIntOrNull() }.maxOrNull() ?: 0) + 1}"))
    }

    fun without(id: String): Quest = copy(steps = steps.filterNot { it.id == id })

    /** Le tappe da fare di [group] nell'ordine di [ids], nei posti che già occupano nell'elenco; quelle non nominate restano in coda. */
    fun reordered(group: String, ids: List<String>): Quest {
        val todo = steps.filter { it.group == group && !it.done }
        val sorted = todo.sortedBy { s -> ids.indexOf(s.id).let { if (it < 0) Int.MAX_VALUE else it } }.iterator()
        return copy(steps = steps.map { if (it.group == group && !it.done) sorted.next() else it })
    }

    fun toJson(): String = JSONObject().put("format", 1).put("updated", updated).put("name", name).put("unit", unit)
        .put("steps", JSONArray(steps.map { s ->
            JSONObject().put("id", s.id).put("name", s.name).put("group", s.group).put("weight", s.weight).put("done", s.done).put("result", s.result)
                .apply { if (s.date != null) put("date", s.date.toString()) }
        })).toString()
}

data class QuestLine(val group: String, val steps: List<QuestStep>) {
    val next: QuestStep? get() = steps.firstOrNull { !it.done }
}

data class QuestStep(
    val id: String,
    val name: String,
    val group: String = "",
    val weight: Double = 1.0,
    val done: Boolean = false,
    /** Fatta: quando; da fare: quando è prevista. */
    val date: LocalDate? = null,
    val result: String = "",
) {
    /** Il risultato come numero: "28", "7,5", "30L", "30 e lode"; altro testo = null. */
    val grade: Double? get() {
        val s = result.trim().lowercase()
        val n = listOf("cum laude", "e lode", "l").firstOrNull { s.endsWith(it) }?.let { s.removeSuffix(it) } ?: s
        return n.trim().replace(',', '.').takeIf { it.isNotEmpty() && it.all { c -> c.isDigit() || c == '.' } }?.toDoubleOrNull()
    }
}

/** (fatto, totale) in peso. */
fun List<QuestStep>.progress(): Pair<Double, Double> = filter { it.done }.sumOf { it.weight } to sumOf { it.weight }

/** Un peso senza decimali inutili. */
fun questWeight(v: Double): String = if (v == Math.rint(v)) "%.0f".format(L.locale, v) else "%.1f".format(L.locale, v)

/** "28/07/2027", "28/7/2027" o "28072027"; null se non è una data. */
fun parseQuestDay(s: String): LocalDate? {
    val t = s.trim()
    val p = if (t.length == 8 && t.all { it.isDigit() }) listOf(t.take(2), t.substring(2, 4), t.drop(4)) else t.split('/', '.', '-', ' ').filter { it.isNotEmpty() }
    if (p.size != 3 || p[2].length != 4) return null
    return runCatching { LocalDate.of(p[2].toInt(), p[1].toInt(), p[0].toInt()) }.getOrNull()?.takeIf { it.year in 1900..2199 }
}

/** "" (vault bloccato) = null; `{"error":…}` o un testo rovinato = fallimento. */
fun parseQuest(json: String): Result<Quest?> = runCatching {
    if (json.isEmpty()) return@runCatching null
    val o = JSONObject(json)
    if (o.has("error")) error(o.getString("error"))
    val a = o.optJSONArray("steps") ?: JSONArray()
    Quest(o.getLong("updated"), o.getString("name"), o.optString("unit"), (0 until a.length()).map { i ->
        val s = a.getJSONObject(i)
        QuestStep(
            s.optString("id"), s.getString("name"), s.optString("group"), s.optDouble("weight", 1.0), s.optBoolean("done"),
            s.optString("date").takeIf { it.isNotEmpty() }?.let(LocalDate::parse), s.optString("result"),
        )
    })
}
