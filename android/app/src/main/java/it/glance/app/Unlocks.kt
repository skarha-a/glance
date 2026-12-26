package it.glance.app

import android.app.AppOpsManager
import android.app.usage.UsageEvents
import android.app.usage.UsageEventsQuery
import android.app.usage.UsageStatsManager
import android.content.Context
import android.os.Build
import android.os.Process
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/**
 * Sblocchi del telefono: si contano dal registro d'uso di Android (schermata di blocco tolta), quindi
 * non serve un processo sempre vivo. Ogni lettura salva anche nel vault (vedi docs/PIANO.md).
 */
object Unlocks {
    private const val BACK_DAYS = 5L
    private const val SAVE_EVERY_MS = 15 * 60_000L

    private fun granted(ctx: Context) = ctx.getSystemService(AppOpsManager::class.java)
        .unsafeCheckOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), ctx.packageName) == AppOpsManager.MODE_ALLOWED

    /** Sblocchi di oggi, o null senza "Accesso ai dati di utilizzo". Bloccante: fuori dal thread principale. */
    @Synchronized
    fun today(ctx: Context): Int? {
        if (!granted(ctx)) return null
        val today = LocalDate.now()
        val p = ctx.getSharedPreferences("unlocks", Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        // Il giorno è cambiato: si chiudono i giorni prima (l'ultimo salvataggio di ieri può essere parziale).
        if (p.getString("closed", null) != today.toString()) {
            val from = today.minusDays(BACK_DAYS)
            val past = count(ctx, from, now).filterKeys { it < today }
            if (past.all { (d, n) -> n <= p.getInt("n_$d", 0) || save(ctx, d, n) }) {
                p.edit().apply {
                    p.all.keys.filter { it.startsWith("n_") && it < "n_$from" }.forEach { remove(it) }
                    putString("closed", today.toString())
                }.apply()
            }
        }
        val saved = p.getInt("n_$today", 0)
        val n = count(ctx, today, now)[today] ?: 0
        // `!in 0..` anche se l'orologio è stato spostato indietro.
        if (n > saved && (now - p.getLong("at", 0)) !in 0 until SAVE_EVERY_MS && save(ctx, today, n)) {
            p.edit().putLong("at", now).apply()
        }
        return maxOf(n, saved)
    }

    private fun count(ctx: Context, from: LocalDate, now: Long): Map<LocalDate, Int> {
        val zone = ZoneId.systemDefault()
        val start = from.atStartOfDay(zone).toInstant().toEpochMilli()
        val usm = ctx.getSystemService(UsageStatsManager::class.java)
        val events = if (Build.VERSION.SDK_INT >= 35) {
            usm.queryEvents(UsageEventsQuery.Builder(start, now).setEventTypes(UsageEvents.Event.KEYGUARD_HIDDEN).build())
        } else usm.queryEvents(start, now)
        val out = HashMap<LocalDate, Int>()
        val e = UsageEvents.Event()
        while (events?.getNextEvent(e) == true) {
            if (e.eventType == UsageEvents.Event.KEYGUARD_HIDDEN) {
                out.merge(Instant.ofEpochMilli(e.timeStamp).atZone(zone).toLocalDate(), 1, Int::plus)
            }
        }
        return out
    }

    private fun save(ctx: Context, day: LocalDate, n: Int): Boolean {
        val json = JSONObject().put("format", 1).put("date", day.toString()).put("count", n)
            .put("updated", System.currentTimeMillis() / 1000)
        val err = Nucleo.salvaSblocchi(baseOf(ctx) + "/glance", deviceIdOf(ctx), json.toString())
        if (err.isNotEmpty()) {
            android.util.Log.w("GlanceUnlocks", "$day: $err")
            return false
        }
        ctx.getSharedPreferences("unlocks", Context.MODE_PRIVATE).edit().putInt("n_$day", n).apply()
        return true
    }
}
