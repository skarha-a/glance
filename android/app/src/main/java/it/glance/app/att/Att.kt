package it.glance.app.att

import android.content.Context
import it.glance.app.Nucleo
import org.json.JSONArray
import org.json.JSONObject

/** Una categoria di suoni (cartella di `glance/suoni`). */
data class AttSound(val id: String, val it: String, val en: String, val kinds: Int)

/** Impostazioni dell'attention training, come nella dashboard del PC (crates/glance-att, `Settings`). */
data class AttSettings(
    val sounds: Int,
    /** Secondi per suono nella parte selettiva e, in media, in quella alternata. */
    val hold: Int,
    val switch: Int,
    val minutes: Int,
    val always: Set<String>,
    val never: Set<String>,
    val headphones: Boolean,
    val speakers: Int,
    val intro: Boolean,
    val vary: Boolean,
    val boost: Int,
    /** "it", "en" o vuota (quella dell'app). */
    val voice: String,
    /** heart | bella */
    val speaker: String,
    /** Il resto (posti fissati, volume), da non perdere. */
    private val raw: String,
) {
    fun toJson(): String = JSONObject(raw)
        .put("sounds", sounds).put("hold", hold).put("switch", switch).put("minutes", minutes)
        .put("always", JSONArray(always.toList())).put("never", JSONArray(never.toList()))
        .put("listen", if (headphones) "cuffie" else "casse").put("speakers", speakers)
        .put("intro", intro).put("vary", vary).put("boost", boost).put("voice", voice).put("speaker", speaker).toString()

    val level get() = LEVELS.indexOf(Triple(sounds, hold, switch))

    /** A caso → sempre → mai → a caso. */
    fun cycle(id: String) = when (id) {
        in always -> copy(always = always - id, never = never + id)
        in never -> copy(never = never - id)
        else -> copy(always = always + id)
    }

    companion object {
        /** Gli stessi livelli del PC. */
        val LEVELS = listOf(Triple(4, 20, 10), Triple(7, 20, 5), Triple(14, 20, 5), Triple(14, 15, 4), Triple(14, 10, 3))

        fun parse(json: String): AttSettings {
            val o = JSONObject(json)
            fun set(k: String) = o.optJSONArray(k)?.let { a -> (0 until a.length()).map { a.getString(it) }.toSet() }.orEmpty()
            return AttSettings(
                o.getInt("sounds"), o.getInt("hold"), o.getInt("switch"), o.getInt("minutes"), set("always"), set("never"),
                o.optString("listen") != "casse", o.getInt("speakers"), o.getBoolean("intro"), o.getBoolean("vary"), o.getInt("boost"), o.optString("voice"), o.optString("speaker", "heart"), json,
            )
        }

        private fun prefs(ctx: Context) = ctx.getSharedPreferences("att", Context.MODE_PRIVATE)

        /** Quelle salvate, riportate nei limiti dal nucleo. */
        fun load(ctx: Context) = parse(Nucleo.attImpostazioni(prefs(ctx).getString("settings", "") ?: ""))

        fun save(ctx: Context, s: AttSettings) = prefs(ctx).edit().putString("settings", s.toJson()).apply()
    }
}

fun parseSounds(json: String): List<AttSound> = JSONArray(json).let { a ->
    (0 until a.length()).map { i -> a.getJSONObject(i).let { AttSound(it.getString("id"), it.getString("it"), it.getString("en"), it.getInt("kinds")) } }
}

/** Un suono della sessione in corso: nome e, se c'è, il tipo (razza, specie, brano). */
data class AttPlaying(val id: String, val name: String, val kind: String)

/** Cosa si sente adesso (JSON di `attStato`). */
data class AttStatus(
    /** att | breath | meditation */
    val exercise: String,
    val preview: Boolean,
    val done: Boolean,
    val paused: Boolean,
    val seconds: Double,
    val total: Double,
    /** selective | switching | divided */
    val phase: String,
    val target: Int?,
    val sounds: List<AttPlaying>,
    val error: String?,
    /** Cambia quando cambiano i respiri della sessione. */
    val breaths: Int = 0,
    val heart: HeartNow? = null,
)

/** Il cuore durante il respiro lento: battiti al minuto, onda (quanto varia con il respiro), quanto lo segue (0–1), ultimo minuto. */
data class HeartNow(val bpm: Double?, val wave: Double?, val sync: Double, val beats: List<Pair<Double, Double>>)

private fun parseHeart(o: JSONObject): HeartNow {
    val b = o.getJSONArray("beats")
    val num = { k: String -> if (o.isNull(k)) null else o.getDouble(k) }
    return HeartNow(num("bpm"), num("wave"), num("sync") ?: 0.0, (0 until b.length()).map { i -> b.getJSONArray(i).let { it.getDouble(0) to it.getDouble(1) } })
}

/** `null` = niente in corso. */
fun parseStatus(json: String): AttStatus? {
    val o = JSONObject(json)
    if (!o.optBoolean("on")) return null
    val a = o.getJSONArray("sounds")
    return AttStatus(
        o.optString("exercise", "att"), o.getBoolean("preview"), o.getBoolean("done"), o.getBoolean("paused"), o.getDouble("seconds"), o.getDouble("total"), o.getString("phase"),
        if (o.isNull("target")) null else o.getInt("target"),
        (0 until a.length()).map { i -> a.getJSONObject(i).let { AttPlaying(it.getString("id"), it.getString("name"), it.getString("kind")) } },
        if (o.isNull("error")) null else o.getString("error"),
        o.optInt("breaths"), o.optJSONObject("heart")?.let(::parseHeart),
    )
}
