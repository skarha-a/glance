package it.glance.app

import android.content.Context
import android.os.Environment
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.security.SecureRandom
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter

/** Stato dell'app: dati caricati e vault (aperto / bloccato). */
class GlanceState(private val app: Context) {
    val appContext: Context get() = app
    /** Cartella condivisa di Syncthing: contiene glance/, macrofalco/, ankidata/, gadgetbridge/ (Impostazioni → Cartella). */
    var base: String by mutableStateOf(baseOf(app))
        private set
    val root get() = "$base/glance"

    suspend fun setBase(path: String) {
        app.getSharedPreferences("glance", Context.MODE_PRIVATE).edit().putString("base", path.trimEnd('/')).apply()
        base = baseOf(app)
        withContext(Dispatchers.IO) { Nucleo.blocca() }
        quest = null
        refresh()
    }

    /** Dimentica la chiave sul telefono: al prossimo avvio serve di nuovo la password. */
    suspend fun lockNow() {
        withContext(Dispatchers.IO) {
            Chiavi.dimentica(app, Nucleo.idVault(root))
            Nucleo.blocca()
        }
        refresh()
    }

    /** "" se va bene, altrimenti il messaggio d'errore. */
    suspend fun changePassword(nuova: String): String = withContext(Dispatchers.IO) { Nucleo.cambiaPassword(root, nuova) }

    /** La scelta si vede subito; le ore positive/negative si ricalcolano dopo, in sottofondo. */
    suspend fun setPcCategory(appName: String, cat: String): String {
        val before = dataset
        shownJson = ""
        before?.let { ds -> dataset = ds.copy(pcApps = ds.pcApps.map { if (it.app == appName) it.copy(category = cat) else it }) }
        val err = withContext(Dispatchers.IO) { Nucleo.categoriaPc(root, deviceIdOf(app), appName, cat) }
        if (err.isEmpty()) refresh() else dataset = before
        return err
    }

    var dataset by mutableStateOf<Dataset?>(null)
        private set
    var loading by mutableStateOf(false)
        private set
    /** Il vault di Glance c'è ma non è aperto: i dati del PC non si leggono. */
    var locked by mutableStateOf(false)
        private set
    var events by mutableStateOf<List<GlEvent>>(emptyList())
        private set
    /** Grafici condivisi con il PC, come scritti nel vault ("" = non ce ne sono). */
    var sharedCharts by mutableStateOf("")
        private set

    /** Main Quest; null a vault bloccato, prima della lettura o se non si è potuta leggere ([questError]): allora non si scrive. */
    var quest by mutableStateOf<Quest?>(null)
        private set
    var questError by mutableStateOf<String?>(null)
        private set

    /** Modifiche alla Main Quest non ancora scritte: intanto quella letta dal vault non prende il posto di quella mostrata. */
    private var questPending = 0

    /**
     * Cambia la Main Quest: si vede subito, si scrive in sottofondo, una modifica alla volta. [f] si riapplica alla versione
     * del vault in quel momento: quella mostrata può essere vecchia (cache all'avvio, file appena arrivato dal PC).
     */
    fun editQuest(f: (Quest) -> Quest) {
        quest = f(quest ?: return)
        questPending++
        writes.launch {
            var disk: Quest? = null
            val result = runCatching {
                openVault()
                val base = parseQuest(Nucleo.quest(root)).getOrThrow() ?: error(tr("vault bloccato", "vault locked"))
                disk = base
                val new = f(base).copy(updated = maxOf(System.currentTimeMillis(), base.updated + 1))
                val err = Nucleo.salvaQuest(root, deviceId(), new.toJson())
                if (err.isNotEmpty()) error(err)
                new
            }
            withContext(Dispatchers.Main) {
                questPending--
                // Con altre modifiche in coda lo schermo è già più avanti.
                if (questPending == 0) (result.getOrNull() ?: disk)?.let { quest = it }
                result.exceptionOrNull()?.let {
                    android.widget.Toast.makeText(app, tr("Non salvata: ", "Not saved: ") + it.message, android.widget.Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    /** Quella letta prende il posto di quella mostrata, salvo che qui se ne sia appena scritta una più nuova. */
    private fun adoptQuest(json: String) {
        if (questPending > 0) return
        val read = parseQuest(json)
        questError = read.exceptionOrNull()?.message
        val q = read.getOrNull()
        if (q == null || q.updated >= (quest?.updated ?: 0)) quest = q
    }

    /** Apre il vault con la chiave salvata nel Keystore, se non è già aperto (bloccante). */
    private fun openVault() {
        if (!Nucleo.haVault(root) || Nucleo.aperto()) return
        val id = Nucleo.idVault(root)
        Chiavi.carica(app, id)?.let { k ->
            // Chiave di un altro vault (ricreato): la si dimentica, si richiederà la password.
            if (Nucleo.apriConChiave(root, k).isNotEmpty()) Chiavi.dimentica(app, id)
        }
    }

    private val writes = CoroutineScope(SupervisorJob() + Dispatchers.IO.limitedParallelism(1))

    /** Scrive i grafici per il PC, una modifica alla volta e nell'ordine. */
    fun saveCharts(json: String) {
        writes.launch {
            val err = Nucleo.salvaGrafici(root, deviceId(), json)
            if (err.isNotEmpty()) withContext(Dispatchers.Main) {
                android.widget.Toast.makeText(app, tr("Grafici non sincronizzati: ", "Charts not synced: ") + err, android.widget.Toast.LENGTH_LONG).show()
            }
        }
    }

    /** Nome di questo telefono nella cartella data/ del vault (casuale, creato al primo uso). */
    fun deviceId() = device

    private val device: String by lazy { deviceIdOf(app) }

    /** Impronta delle cartelle sorgente (quanti file, ultima modifica; i suoni degli esercizi no, sono migliaia): cambia quando Syncthing porta qualcosa. */
    private fun signature(): Long {
        var n = 0L
        var last = 0L
        for (dir in listOf("glance", "macrofalco", "ankidata", "gadgetbridge")) {
            java.io.File(base, dir).walkTopDown().onEnter { it.name != "suoni" }.maxDepth(4).forEach { f ->
                if (f.isFile && !f.name.startsWith(".syncthing.")) {
                    n++
                    if (f.lastModified() > last) last = f.lastModified()
                }
            }
        }
        return n * 31 + last
    }

    /** Impronta delle cartelle e giorno dell'ultima lettura completa in questo processo (0 = mai). */
    private var lastSignature = 0L
    private var lastDay: LocalDate? = null

    /** Al ritorno nell'app: rilegge solo se le cartelle sono cambiate, è un altro giorno o non si è mai letto. */
    suspend fun refreshIfStale() {
        val sig = withContext(Dispatchers.IO) { runCatching { Unlocks.today(app) }; signature() }
        if (sig != lastSignature || lastDay != LocalDate.now() || dataset == null) refresh()
    }

    /** Mentre l'app è aperta: rilegge da sola quando nelle cartelle arriva qualcosa di nuovo. */
    suspend fun watch() {
        while (true) {
            kotlinx.coroutines.delay(8_000)
            // Nel log di debug: serve a verificare che durante il test PVT il controllo non giri.
            android.util.Log.d("GlanceWatch", "controllo delle cartelle")
            val sig = withContext(Dispatchers.IO) { signature() }
            if (sig != lastSignature && !loading) refresh()
        }
    }

    /** JSON delle metriche e degli eventi mostrati: se la rilettura dà gli stessi, lo schermo non si tocca. */
    private var shownJson = ""
    private var shownEvents = ""
    private var shownQuest = ""

    /** Il JSON senza i tempi di lettura (cambiano sempre, non sono dati). */
    private fun dataPart(json: String) = json.substringBeforeLast(",\"timings\"")

    /** Copia cifrata (Keystore) degli ultimi dati letti: all'avvio si mostra subito, poi si aggiorna. */
    private val cacheFile get() = java.io.File(app.filesDir, "ultimi-dati-2.bin")

    /** Dati dell'ultima volta letti dalla cache cifrata: (metriche, eventi, JSON per il confronto). */
    class Cached(val ds: Dataset, val events: List<GlEvent>, val json: String, val eventsJson: String, val questJson: String)

    /** Legge e decifra la cache (bloccante: va chiamata fuori dal thread principale). */
    fun readCache(): Cached? = runCatching {
        val plain = Chiavi.apri(app, cacheFile.readBytes()) ?: return null
        val o = JSONObject(String(plain))
        val m = o.getString("m")
        val e = o.getString("e")
        Cached(parseDataset(m), parseEvents(e), dataPart(m), e, o.optString("q"))
    }.getOrNull()

    /** Mostra i dati della cache, se non c'è già qualcosa di più nuovo. */
    fun applyCache(c: Cached?) {
        if (c == null || dataset != null) return
        dataset = c.ds
        events = c.events
        shownJson = c.json
        shownEvents = c.eventsJson
        shownQuest = c.questJson
        if (quest == null && c.questJson.isNotEmpty()) adoptQuest(c.questJson)
    }

    /** All'avvio: mostra subito i dati dell'ultima volta (se ci sono), prima della lettura completa. */
    suspend fun warmStart() {
        if (dataset != null) return
        applyCache(withContext(Dispatchers.IO) { readCache() })
    }

    private fun saveCache(metricsJson: String, eventsJson: String, questJson: String) {
        runCatching {
            val plain = JSONObject().put("m", metricsJson).put("e", eventsJson).put("q", questJson).toString().toByteArray()
            Chiavi.sigilla(app, plain)?.let { cacheFile.writeBytes(it) }
            java.io.File(app.filesDir, "ultimi-dati.bin").delete()
        }
    }

    /** Dopo un cambiamento alle metriche personali: rilegge solo quelle (veloce). */
    suspend fun refreshPersonal() {
        val ds = dataset ?: return refresh()
        shownJson = ""
        val p = withContext(Dispatchers.IO) { parseDataset(Nucleo.personali(root)) }
        dataset = ds.copy(metrics = ds.metrics.filterNot { it.id.startsWith("custom.") } + p.metrics, custom = p.custom)
    }

    /** Dopo un cambiamento agli eventi: rilegge solo quelli. */
    suspend fun refreshEvents() {
        shownEvents = ""
        events = withContext(Dispatchers.IO) { runCatching { parseEvents(Nucleo.eventi(root)) }.getOrDefault(emptyList()) }
    }

    /** Cambia subito un valore personale sullo schermo (il salvataggio vero arriva dopo). */
    fun setLocal(metricId: String, date: LocalDate, value: Double?) {
        val ds = dataset ?: return
        shownJson = ""
        dataset = ds.copy(metrics = ds.metrics.map { m ->
            if (m.id != metricId) m
            else m.copy(days = java.util.TreeMap(m.days).apply { if (value == null) remove(date) else put(date, value) })
        })
    }

    suspend fun refresh() {
        loading = true
        val sig = withContext(Dispatchers.IO) { signature() }
        var questJson = ""
        val (ds, lk, ev) = withContext(Dispatchers.IO) {
            val has = Nucleo.haVault(root)
            openVault()
            // Prima di tutto la Main Quest: è la prima scheda ed è un file solo, il resto ci mette qualche secondo.
            questJson = Nucleo.quest(root)
            withContext(Dispatchers.Main) { adoptQuest(questJson) }
            val t0 = System.nanoTime()
            fun ms(t: Long) = (System.nanoTime() - t) / 1_000_000
            val json = Nucleo.metriche(base, LocalDate.now().toString())
            val t1 = System.nanoTime()
            val evJson = Nucleo.eventi(root)
            val sameData = dataPart(json) == shownJson && dataset != null
            val sameEvents = evJson == shownEvents
            val sameQuest = questJson == shownQuest
            val ev = if (sameEvents) null else runCatching { parseEvents(evJson) }.getOrDefault(emptyList())
            val t2 = System.nanoTime()
            if (Nucleo.aperto() && !(sameData && sameEvents && sameQuest)) {
                saveCache(json, evJson, questJson)
                // Dati nuovi (anche da Syncthing): il widget si allinea.
                it.glance.app.widget.Quick.changed(app)
            }
            val t3 = System.nanoTime()
            // Stessi dati di quelli sullo schermo: niente da analizzare né da ridisegnare.
            val parsed = if (sameData) null else parseDataset(json)
            android.util.Log.i(
                "GlanceTempi",
                "metriche ${(t1 - t0) / 1_000_000} ms (${json.length / 1024} KB) [${json.substringAfterLast("\"timings\":")}] · eventi ${(t2 - t1) / 1_000_000} · cache+widget ${(t3 - t2) / 1_000_000} · parse ${ms(t3)} · uguali $sameData/$sameEvents · totale ${ms(t0)}",
            )
            if (!sameData) shownJson = dataPart(json)
            if (!sameEvents) shownEvents = evJson
            shownQuest = questJson
            Triple(parsed, has && !Nucleo.aperto(), ev)
        }
        if (ds != null) dataset = ds
        if (ev != null) events = ev
        sharedCharts = withContext(Dispatchers.IO) { Nucleo.grafici(root) }
        locked = lk
        lastSignature = sig
        lastDay = LocalDate.now()
        loading = false
    }

    /** "" se va bene, altrimenti il messaggio d'errore. */
    suspend fun unlock(password: String): String {
        val err = withContext(Dispatchers.IO) {
            val e = Nucleo.apri(root, password)
            if (e.isEmpty()) Chiavi.salva(app, Nucleo.idVault(root), Nucleo.chiave())
            e
        }
        if (err.isEmpty()) refresh()
        return err
    }
}

/** "" se va bene, altrimenti il messaggio d'errore. [emotions] = percorso nella ruota e intensità (0 = non indicata). */
suspend fun GlanceState.addEvent(text: String, date: LocalDate, emotions: List<Pair<String, Int>>, note: String = ""): String {
    val now = LocalTime.now()
    val o = JSONObject()
        .put("id", hex(6))
        .put("date", date.toString())
        .put("text", text.trim())
        .put("created", System.currentTimeMillis() / 1000)
    if (date == LocalDate.now()) o.put("time", now.format(DateTimeFormatter.ofPattern("HH:mm")))
    val arr = org.json.JSONArray()
    emotions.forEach { (path, i) ->
        val e = JSONObject().put("path", path)
        if (i in 1..10) e.put("intensity", i)
        arr.put(e)
    }
    o.put("emotions", arr)
    if (note.isNotBlank()) o.put("note", note.trim())
    val err = withContext(Dispatchers.IO) { Nucleo.salvaEvento(root, deviceId(), o.toString()) }
    if (err.isEmpty()) refreshEvents()
    return err
}

suspend fun GlanceState.deleteEvent(e: GlEvent): String {
    val err = withContext(Dispatchers.IO) { Nucleo.eliminaEvento(root, e.rel) }
    if (err.isEmpty()) refreshEvents()
    return err
}

/** Nuova metrica personalizzata (o modifica, con lo stesso id). */
suspend fun GlanceState.saveMetric(def: CustomDef): String {
    val err = withContext(Dispatchers.IO) { Nucleo.salvaMetrica(root, deviceId(), def.toJson()) }
    if (err.isEmpty()) afterCustomChange()
    return err
}

suspend fun GlanceState.deleteValue(def: CustomDef, date: LocalDate): String {
    setLocal(def.metricId, date, null)
    val err = withContext(Dispatchers.IO) { Nucleo.eliminaValore(root, def.id, date.toString()) }
    if (err.isEmpty()) afterCustomChange()
    return err
}

suspend fun GlanceState.deleteMetric(def: CustomDef): String {
    val err = withContext(Dispatchers.IO) { Nucleo.eliminaMetrica(root, def.id) }
    if (err.isEmpty()) afterCustomChange()
    return err
}

suspend fun GlanceState.saveValue(def: CustomDef, date: LocalDate, value: Double): String {
    setLocal(def.metricId, date, value)
    val v = JSONObject().put("metric", def.id).put("date", date.toString()).put("value", value)
        .put("updated", System.currentTimeMillis() / 1000)
    val err = withContext(Dispatchers.IO) { Nucleo.salvaValore(root, deviceId(), def.toJson(), v.toString()) }
    if (err.isEmpty()) afterCustomChange()
    return err
}

/** Dopo un cambiamento alle metriche personali: rilegge e ridisegna il widget. */
private suspend fun GlanceState.afterCustomChange() {
    refreshPersonal()
    withContext(Dispatchers.IO) { it.glance.app.widget.Quick.changed(appContext) }
}

fun newCustomId() = "c" + hex(4)

/** Nome di questo telefono nella cartella data/ del vault (casuale, creato al primo uso). */
fun deviceIdOf(ctx: Context): String {
    val p = ctx.getSharedPreferences("glance", Context.MODE_PRIVATE)
    return p.getString("device", null) ?: ("tel-" + hex(3)).also { p.edit().putString("device", it).apply() }
}

private val rng = SecureRandom()

internal fun hex(bytes: Int): String = ByteArray(bytes).also { rng.nextBytes(it) }.joinToString("") { "%02x".format(it) }

/** Un grafico combinato della schermata principale: nome e metriche (in ordine: il colore dipende dalla posizione). */
data class ChartDef(val id: String, val name: String, val metrics: List<String>)

/** Preferenze della schermata principale (su questo telefono; i grafici, se si vuole, anche sul PC). */
class DashPrefs(context: Context) {
    private val prefs = context.getSharedPreferences("dash", Context.MODE_PRIVATE)

    var period by mutableStateOf(runCatching { Period.valueOf(prefs.getString("period", null) ?: "M") }.getOrDefault(Period.M))
        private set

    var charts by mutableStateOf(loadCharts())
        private set

    /** Stessi grafici sul PC (Impostazioni): vale l'ultima modifica, da qualunque parte arrivi. */
    var synced by mutableStateOf(prefs.getBoolean("sync", false))
        private set

    /** Ora dell'ultima versione vista o scritta (ms). */
    private var updated = prefs.getLong("sync_updated", 0)

    /** Scrive i grafici nel vault. */
    var publish: (String) -> Unit = {}

    /** Accendendola, i grafici di questo telefono vanno al PC. */
    fun syncCharts(on: Boolean) {
        synced = on
        send()
    }

    private fun send() {
        updated = maxOf(System.currentTimeMillis(), updated + 1)
        prefs.edit().putBoolean("sync", synced).putLong("sync_updated", updated).apply()
        publish(JSONObject().put("format", 1).put("updated", updated).put("on", synced).put("charts", toJson(charts)).toString())
    }

    /** Versione letta dal vault: se è più nuova di quella che si conosce, prende il suo posto. */
    fun adopt(json: String) {
        val o = runCatching { JSONObject(json) }.getOrNull() ?: return
        val at = o.optLong("updated")
        if (at <= updated) return
        updated = at
        synced = o.optBoolean("on")
        prefs.edit().putBoolean("sync", synced).putLong("sync_updated", at).apply()
        if (synced) {
            charts = parseCharts(o.getJSONArray("charts"))
            store()
        }
    }

    private fun parseCharts(a: org.json.JSONArray) = (0 until a.length()).map { i ->
        val o = a.getJSONObject(i)
        val m = o.getJSONArray("metrics")
        ChartDef(o.getString("id"), o.getString("name"), (0 until m.length()).map { m.getString(it) })
    }

    private fun loadCharts(): List<ChartDef> {
        prefs.getString("charts", null)?.let { json -> runCatching { return parseCharts(org.json.JSONArray(json)) } }
        // Prima volta: il confronto di prima diventa il primo grafico.
        val old = prefs.getString("selected", null)?.split(',')?.filter { it.isNotBlank() } ?: listOf("mf.kcal", "anki.minutes", "pc.active")
        return listOf(ChartDef("c1", tr("Confronto", "Comparison"), old))
    }

    private fun toJson(list: List<ChartDef>) = org.json.JSONArray().also { a ->
        list.forEach { c -> a.put(JSONObject().put("id", c.id).put("name", c.name).put("metrics", org.json.JSONArray(c.metrics))) }
    }

    private fun store() = prefs.edit().putString("charts", toJson(charts).toString()).apply()

    private fun saveCharts() {
        store()
        if (synced) send()
    }

    fun choosePeriod(p: Period) {
        period = p
        prefs.edit().putString("period", p.name).apply()
    }

    /** Mette o toglie una metrica da un grafico (al massimo [MAX_SELECTED]). */
    fun toggle(chartId: String, metricId: String) {
        charts = charts.map { c ->
            if (c.id != chartId) c
            else c.copy(metrics = if (metricId in c.metrics) c.metrics - metricId else (c.metrics + metricId).takeLast(MAX_SELECTED))
        }
        saveCharts()
    }

    fun rename(chartId: String, name: String) {
        charts = charts.map { if (it.id == chartId) it.copy(name = name.ifBlank { it.name }) else it }
        saveCharts()
    }

    /** Nuovo grafico vuoto in fondo; restituisce il suo id. */
    fun addChart(): String {
        val id = "c" + hex(3)
        charts = charts + ChartDef(id, tr("Grafico", "Chart") + " ${charts.size + 1}", emptyList())
        saveCharts()
        return id
    }

    fun deleteChart(chartId: String) {
        charts = charts.filter { it.id != chartId }
        saveCharts()
    }

    companion object {
        const val MAX_SELECTED = 6
    }
}

/** Cartella condivisa scelta (predefinita: quella di Syncthing). */
fun baseOf(ctx: Context): String =
    ctx.getSharedPreferences("glance", Context.MODE_PRIVATE).getString("base", null)
        ?: (Environment.getExternalStorageDirectory().path + "/syncthing/share")
