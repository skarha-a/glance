package it.glance.app.widget

import android.content.Context
import android.net.Uri
import it.glance.app.Chiavi
import it.glance.app.CustomDef
import it.glance.app.Nucleo
import it.glance.app.groupedByCategory
import it.glance.app.L
import it.glance.app.baseOf
import it.glance.app.deviceIdOf
import it.glance.app.tr
import it.glance.app.parseDataset
import org.json.JSONObject
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

/**
 * Inserimento rapido dei valori personali, condiviso dal widget e dalla riga del launcher
 * ([QuickProvider]): chiede in ordine i valori mancanti per oggi (per le metriche "del giorno
 * prima", quello di ieri) e li salva cifrati.
 */
object Quick {
    /** Il launcher si registra qui per sapere quando la domanda cambia. */
    val URI: Uri = Uri.parse("content://it.glance.app.quick")

    fun root(ctx: Context) = baseOf(ctx) + "/glance"

    /** Una domanda: metrica, giorno a cui si riferisce, valore proposto, posizione nell'elenco. */
    data class Ask(val def: CustomDef, val date: LocalDate, val value: Double, val index: Int, val total: Int) {
        /** "ieri", "mer 11", "" (oggi). */
        val day: String
            get() = when (date) {
                LocalDate.now() -> ""
                LocalDate.now().minusDays(1) -> tr("ieri", "yesterday")
                else -> date.format(DateTimeFormatter.ofPattern("EEE d", L.locale))
            }

        val shown: String get() = format(def, value)
    }

    sealed interface State {
        data class Asking(val ask: Ask) : State
        /** Oggi è tutto inserito ([total] metriche). */
        data class Done(val total: Int) : State
        /** Il vault non si apre (telefono bloccato o Glance mai sbloccato). */
        data object Locked : State
        /** Nessuna metrica personalizzata. */
        data object Empty : State
    }

    /** Apre il vault con la chiave del Keystore (funziona a telefono sbloccato). */
    fun ensureOpen(ctx: Context): Boolean {
        L.load(ctx)
        val r = root(ctx)
        if (!Nucleo.haVault(r)) return false
        if (Nucleo.aperto()) return true
        val k = Chiavi.carica(ctx, Nucleo.idVault(r)) ?: return false
        return Nucleo.apriConChiave(r, k).isEmpty()
    }

    private fun prefs(ctx: Context) = ctx.getSharedPreferences("widget", Context.MODE_PRIVATE)

    fun state(ctx: Context): State {
        if (!ensureOpen(ctx)) return State.Locked
        val ds = parseDataset(Nucleo.personali(root(ctx)))
        if (ds.custom.isEmpty()) return State.Empty
        // Stesso ordine della scheda Valori: per categoria, "Personali" in fondo.
        val ordered = groupedByCategory(ds.custom).flatMap { it.second }
        val today = LocalDate.now()
        val pending = ordered.filter { d -> ds.byId(d.metricId)?.days?.containsKey(today.minusDays(d.lag.toLong())) != true }
        val d = pending.firstOrNull() ?: return State.Done(ds.custom.size)
        val date = today.minusDays(d.lag.toLong())
        val key = "v_${d.id}_$date"
        val p = prefs(ctx)
        val last = ds.byId(d.metricId)?.days?.lastEntry()?.value
        val proposed = if (p.contains(key)) p.getFloat(key, 0f).toDouble() else when (d.kind) {
            "scale" -> last ?: 5.0
            "percent" -> last ?: 50.0
            "yesno" -> 0.0
            else -> last ?: 0.0
        }
        return State.Asking(Ask(d, date, proposed, ds.custom.size - pending.size + 1, ds.custom.size))
    }

    private fun step(kind: String) = if (kind == "percent") 5.0 else 1.0

    private fun clamp(d: CustomDef, v: Double) = when (d.kind) {
        "scale" -> v.coerceIn(1.0, 10.0)
        "percent" -> v.coerceIn(0.0, 100.0)
        "yesno" -> v.coerceIn(0.0, 1.0)
        else -> v
    }

    /** Identifica una domanda (metrica e giorno): il widget la mette in ogni pulsante. */
    fun keyOf(ask: Ask) = "${ask.def.id}_${ask.date}"

    /**
     * minus | plus | ok | yes | no. "" se va bene, altrimenti il messaggio d'errore.
     * [expected] = la domanda che l'utente vedeva ([keyOf]): se nel frattempo è cambiata (doppio
     * tocco: il primo ha già salvato e si è passati alla metrica dopo) il tocco si ignora.
     */
    fun act(ctx: Context, action: String, expected: String? = null): String {
        val st = state(ctx) as? State.Asking ?: return ""
        val ask = st.ask
        if (expected != null && expected != keyOf(ask)) return ""
        val key = "v_${ask.def.id}_${ask.date}"
        return when (action) {
            "minus", "plus" -> {
                val s = if (action == "plus") step(ask.def.kind) else -step(ask.def.kind)
                prefs(ctx).edit().putFloat(key, clamp(ask.def, ask.value + s).toFloat()).apply()
                ""
            }
            "ok" -> save(ctx, ask, ask.value)
            "yes" -> save(ctx, ask, 1.0)
            "no" -> save(ctx, ask, 0.0)
            else -> tr("comando sconosciuto: ", "unknown command: ") + action
        }
    }

    private fun save(ctx: Context, ask: Ask, v: Double): String {
        val json = JSONObject().put("metric", ask.def.id).put("date", ask.date.toString()).put("value", v)
            .put("updated", System.currentTimeMillis() / 1000)
        val err = Nucleo.salvaValore(root(ctx), deviceIdOf(ctx), ask.def.toJson(), json.toString())
        if (err.isEmpty()) prefs(ctx).edit().remove("v_${ask.def.id}_${ask.date}").apply()
        return err
    }

    /** Avvisa widget e launcher che la domanda può essere cambiata. */
    fun changed(ctx: Context) {
        runCatching { QuickWidget.refreshAll(ctx) }
        runCatching { ctx.contentResolver.notifyChange(URI, null) }
    }

    fun format(d: CustomDef, v: Double): String = when (d.kind) {
        "percent" -> "${v.roundToInt()}%"
        "scale" -> "${v.roundToInt()}"
        "yesno" -> if (v >= 0.5) tr("Sì", "Yes") else "No"
        else -> (if (v == Math.rint(v)) "${v.toLong()}" else "%.1f".format(Locale.ITALIAN, v)) +
            if (d.unit.isNotEmpty()) " ${d.unit}" else ""
    }
}
