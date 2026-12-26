package it.glance.app.pvt

import android.content.Context
import it.glance.app.L
import it.glance.app.Nucleo
import it.glance.app.tr
import it.glance.app.widget.Quick
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneOffset
import kotlin.math.roundToInt

/** Lettura delle sessioni salvate (bloccante: fuori dal thread principale e mai durante il test). */
object PvtSessions {
    /** Tutte le sessioni, o null se il vault non si apre con la chiave del Keystore. */
    fun load(ctx: Context): List<SessionRow>? {
        if (!Quick.ensureOpen(ctx)) return null
        val arr = JSONArray(Nucleo.sessioniPvt(Quick.root(ctx)))
        return (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            val s = o.getJSONObject("summary")
            SessionRow(
                o.getString("rel"), o.getString("id"), o.getLong("start"), o.getInt("utc_offset_min"), o.getDouble("duration_s"),
                s.getDouble("rt_median_ms"), s.getInt("lapses_355"), s.getDouble("score_pct"), o.optString("battery"),
            )
        }
    }

    fun delete(ctx: Context, rel: String): String = Nucleo.eliminaPvt(Quick.root(ctx), rel)
}

/** Una riga di oggi in una pagina: testo, ora, e i file da eliminare insieme (3 per una batteria). */
data class TodayRow(val key: String, val rels: List<String>, val time: String, val text: String)

/** Righe di oggi delle tre pagine, più tutti i PVT (per il confronto del PVT da solo). */
class Today(val pvt: List<TodayRow>, val battery: List<TodayRow>, val sleepy: List<TodayRow>, val pvtAll: List<SessionRow>)

object TestSessions {
    private fun local(o: JSONObject) = LocalDateTime.ofEpochSecond(o.getLong("start") + o.getInt("utc_offset_min") * 60L, 0, ZoneOffset.UTC)
    private fun hm(t: LocalDateTime) = "%02d:%02d".format(t.hour, t.minute)
    private fun list(root: String, kind: String): List<JSONObject> = JSONArray(Nucleo.sessioniTest(root, kind)).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }

    /** null se il vault non si apre. */
    fun today(ctx: Context, date: LocalDate): Today? {
        val pvtAll = PvtSessions.load(ctx) ?: return null
        val root = Quick.root(ctx)
        val pvt = pvtAll.filter { it.battery.isEmpty() }.on(date).map { r ->
            val short = r.durationS != PvtEngine.STANDARD_S
            TodayRow(
                r.rel, listOf(r.rel), r.time,
                "${r.rtMedianMs.roundToInt()} ms · ${r.lapses} " + tr("lapsus", if (r.lapses == 1) "lapse" else "lapses") +
                    " · ${r.scorePct.roundToInt()}%" + if (short) " · ${r.durationS.roundToInt()} s" else "",
            )
        }
        val sart = list(root, PvtController.SART).filter { local(it).toLocalDate() == date }
        val nback = list(root, PvtController.NBACK).filter { local(it).toLocalDate() == date }
        val batPvt = pvtAll.filter { it.battery.isNotEmpty() && it.local.toLocalDate() == date }
        val ids = (batPvt.map { it.battery } + sart.map { it.optString("battery") } + nback.map { it.optString("battery") }).filter { it.isNotEmpty() }.distinct()
        val battery = ids.map { b ->
            val p = batPvt.firstOrNull { it.battery == b }
            val s = sart.firstOrNull { it.optString("battery") == b }?.getJSONObject("summary")
            val n = nback.firstOrNull { it.optString("battery") == b }?.getJSONObject("summary")
            val starts = listOfNotNull(p?.local, sart.firstOrNull { it.optString("battery") == b }?.let(::local), nback.firstOrNull { it.optString("battery") == b }?.let(::local))
            val rels = listOfNotNull(p?.rel) + (sart + nback).filter { it.optString("battery") == b }.map { it.getString("rel") }
            val text = listOfNotNull(
                p?.let { "PVT ${it.rtMedianMs.roundToInt()} ms" },
                s?.let { "SART ${it.getDouble("commission_pct").roundToInt()}%" },
                n?.let { "2-back d′ " + "%.1f".format(L.locale, it.getDouble("dprime")) },
            ).joinToString(" · ")
            TodayRow(b, rels, hm(starts.min()), text)
        }.sortedBy { it.time }
        val sleepy = list(root, PvtController.SLEEPY).filter { local(it).toLocalDate() == date }.map {
            TodayRow(it.getString("rel"), listOf(it.getString("rel")), hm(local(it)), "KSS ${it.getInt("kss")}")
        }.sortedBy { it.time }
        return Today(pvt, battery, sleepy, pvtAll)
    }

    /** Elimina un file di PVT, SART, 2-back o "Ho sonno" (il nucleo controlla il percorso). */
    fun delete(ctx: Context, rel: String): String {
        val root = Quick.root(ctx)
        return if (rel.contains("/pvt/")) Nucleo.eliminaPvt(root, rel) else Nucleo.eliminaTest(root, rel)
    }
}
