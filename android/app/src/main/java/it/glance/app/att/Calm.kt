package it.glance.app.att

import android.content.Context
import it.glance.app.Nucleo
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.cos

/** Impostazioni di respiro lento e meditazione (crates/glance-att/src/calma.rs, `Settings`). */
data class CalmSettings(
    /** breath | meditation */
    val exercise: String,
    val minutes: Int,
    /** Decimi di respiri al minuto (60 = 6) e percento del ciclo in cui si inspira. */
    val rate: Int,
    val inhale: Int,
    val tone: Boolean,
    val vibrate: Boolean,
    /** off | follow | search (e show, solo dal nucleo) */
    val heart: String,
    val words: Boolean,
    val reminders: Int,
    /** Categoria di suoni; vuoto = silenzio. */
    val background: String,
    val voice: String,
    /** heart | bella */
    val speaker: String,
    private val raw: String,
) {
    fun toJson(): String = JSONObject(raw).put("minutes", minutes).put("rate", rate).put("inhale", inhale).put("tone", tone).put("vibrate", vibrate).put("heart", heart)
        .put("words", words).put("reminders", reminders).put("background", background).put("voice", voice).put("speaker", speaker).toString()

    /** Secondi per inspirare ed espirare. */
    val inSeconds get() = 600.0 / rate * inhale / 100
    val outSeconds get() = 600.0 / rate - inSeconds

    val searching get() = exercise == "breath" && heart == "search"
    /** La ricerca del ritmo dura quello che serve: cinque ritmi da due minuti, più l'avvio. */
    val shownMinutes get() = if (searching) 11 else minutes

    companion object {
        val BACKGROUNDS = listOf("", "pioggia", "onde-del-mare", "fuoco")

        fun parse(json: String): CalmSettings {
            val o = JSONObject(json)
            return CalmSettings(
                o.getString("exercise"), o.getInt("minutes"), o.getInt("rate"), o.getInt("inhale"), o.getBoolean("tone"), o.getBoolean("vibrate"), o.optString("heart", "off").replace("show", "follow"),
                o.getBoolean("words"), o.getInt("reminders"), o.getString("background"), o.getString("voice"), o.optString("speaker", "heart"), json,
            )
        }

        private fun prefs(ctx: Context) = ctx.getSharedPreferences("att", Context.MODE_PRIVATE)

        fun load(ctx: Context, exercise: String) = parse(Nucleo.calmaImpostazioni(exercise, prefs(ctx).getString(exercise, "") ?: ""))

        fun save(ctx: Context, s: CalmSettings) = prefs(ctx).edit().putString(s.exercise, s.toJson()).apply()
    }
}

/** Un respiro, in secondi dall'inizio della sessione. */
data class Breath(val at: Double, val inhale: Double, val exhale: Double) {
    val end get() = at + inhale + exhale
}

fun parseBreaths(json: String): List<Breath> = JSONArray(json).let { a ->
    (0 until a.length()).map { i -> a.getJSONArray(i).let { Breath(it.getDouble(0), it.getDouble(1), it.getDouble(2)) } }
}

private fun ease(p: Double) = 0.5 - 0.5 * cos(p.coerceIn(0.0, 1.0) * PI)

/** Quanto sono pieni i polmoni (0–1) e se si inspira; null fuori dai respiri. Come `lungs` nel nucleo. */
fun lungs(list: List<Breath>, t: Double): Pair<Double, Boolean>? {
    val b = list.lastOrNull { it.at <= t }?.takeIf { t < it.end } ?: return null
    val x = t - b.at
    return if (x < b.inhale) ease(x / b.inhale) to true else (1 - ease((x - b.inhale) / b.exhale)) to false
}

/** Una vibrazione: quanto dura ogni tratto (ms) e quanto è forte (0–255). */
class Haptic(val ms: LongArray, val level: IntArray)

/**
 * Il respiro da sentire in mano a occhi chiusi. Due colpetti = inspira: poi una vibrazione continua che cresce. Un colpo
 * lungo = espira: poi battiti staccati, sempre più deboli e radi. Prima di ogni cambio c'è un attimo di silenzio.
 */
fun haptic(b: Breath): Haptic {
    val ms = ArrayList<Long>()
    val level = ArrayList<Int>()
    fun add(t: Long, v: Int) { if (t > 0) { ms += t; level += v } }
    val turn = (b.inhale * 1000).toLong()
    val end = ((b.inhale + b.exhale) * 1000).toLong()
    add(45, 255); add(70, 0); add(45, 255); add(120, 0)
    while (ms.sum() + STEP_MS <= turn - GAP_MS) add(STEP_MS, (30 + 150.0 * ms.sum() / turn).toInt())
    add(turn - ms.sum(), 0)
    add(170, 255); add(200, 0)
    while (true) {
        val p = (ms.sum() - turn).toDouble() / (end - turn)
        val rest = (170 + 330 * p).toLong()
        if (ms.sum() + 55 + rest > end - GAP_MS) break
        add(55, (190 - 140 * p).toInt()); add(rest, 0)
    }
    add(end - ms.sum(), 0)
    return Haptic(ms.toLongArray(), level.toIntArray())
}

const val STEP_MS = 60L
const val GAP_MS = 250L
