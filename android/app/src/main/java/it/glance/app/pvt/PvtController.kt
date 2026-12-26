package it.glance.app.pvt

import android.content.Context
import android.os.Build
import android.os.Environment
import android.os.SystemClock
import android.util.Log
import android.view.MotionEvent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import it.glance.app.Nucleo
import it.glance.app.deviceIdOf
import it.glance.app.hex
import it.glance.app.tr
import it.glance.app.widget.Quick
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime

/** Il PVT dell'activity principale (fornito alla radice da MainActivity). */
val LocalPvt = staticCompositionLocalOf<PvtController> { error("PvtController non fornito") }

/**
 * Stato e logica del PVT-B dentro Glance: pagina "pvt" della barra seamless (scelte, risultato, sessioni di
 * oggi) e test a schermo intero nella stessa activity. Il motore dei tempi è [PvtEngine].
 *
 * Tempi (docs/PIANO.md, "PVT-B"): inizio stimolo = frame time di `withFrameNanos` ([runFrames]); risposta =
 * istante dell'evento di tocco, che MainActivity passa a [onTouch] da `dispatchTouchEvent`, prima di Compose.
 * Durante il test ([running]) MainActivity tiene lo schermo acceso e immersivo e sospende ogni rilettura.
 */
class PvtController(private val app: Context, private val scope: CoroutineScope) {
    enum class Step { SETUP, TEST, RESULT }

    /** Pagina aperta: "pvt" (PVT da solo, 3 min), "batteria" (PVT 120 s → SART → 2-back), "sonno" ("Ho sonno adesso"). */
    var kind by mutableStateOf(PVT)
        private set

    var step by mutableStateOf(Step.SETUP)
        private set
    val running get() = step == Step.TEST

    /** Cosa disegna lo schermo del test (cambia solo dentro [runFrames] e [onTouch]). */
    var screen by mutableStateOf<PvtEngine.Screen>(PvtEngine.Screen.Blank)
        private set
    /** Esito del tocco (colore di cifra, maschera o lettera): true verde, false rosso, null niente (per [FLASH_NS]). */
    var flash by mutableStateOf<Boolean?>(null)
        private set
    /** 2-back: ultima lettera mostrata, che riappare colorata se l'esito arriva quando è già sparita. */
    var lastLetter by mutableStateOf<Char?>(null)
        private set
    private var lastFb: Feedback? = null
    private var flashUntil = 0L

    private fun syncFeedback(e: TestEngine, nowNs: Long) {
        val f = e.feedback
        if (f != null && f !== lastFb) {
            lastFb = f
            flash = f.ok
            flashUntil = f.atNs + FLASH_NS
        }
        if (flash != null && (f == null || nowNs >= flashUntil)) flash = null
    }
    var confirming by mutableStateOf(false)
        private set
    var notice by mutableStateOf<String?>(null)
        private set

    // Scelte prima del test.
    var kss by mutableStateOf<Int?>(null)
    var fog by mutableStateOf<Int?>(null)
    val context = mutableStateListOf<String>()

    // Risultato (per la batteria: esiti di PVT, SART e 2-back).
    var summary by mutableStateOf<JSONObject?>(null)
        private set
    var sartSummary by mutableStateOf<JSONObject?>(null)
        private set
    var nbackSummary by mutableStateOf<JSONObject?>(null)
        private set
    /** Durata reale dell'ultima batteria, in secondi (dal tocco su «Inizia» alla fine del 2-back). */
    var batterySeconds by mutableStateOf<Double?>(null)
        private set
    var saveError by mutableStateOf<String?>(null)
        private set
    var comparison by mutableStateOf<Comparison?>(null)
        private set
    var vaultOk by mutableStateOf<Boolean?>(null)
        private set

    /** Righe di oggi della pagina aperta; null = vault non apribile. */
    var todayRows by mutableStateOf<List<TodayRow>?>(null)
        private set
    /** Quanti PVT, batterie ed eventi "Ho sonno" oggi (per la scheda Esercizi). */
    val todayCount = mutableStateMapOf<String, Int>()
    var confirmDelete by mutableStateOf<String?>(null)
    var deleteError by mutableStateOf<String?>(null)
        private set

    /** Durata del test: 180 s; più corta solo in debug (extra `pvt_durata_s` di MainActivity, per le prove). */
    var durationS by mutableStateOf(PvtEngine.STANDARD_S)

    /** Chiesta l'apertura di una pagina ("pvt", "batteria", "sonno"; extra di debug): la Dashboard la apre e la azzera. */
    var openRequest by mutableStateOf<String?>(null)

    /** Strato del test nella finestra (per la posizione dei tocchi sulle domande del SART). */
    /** Pulsanti della domanda del SART in coordinate della finestra (dalla UI): il tocco vale solo dentro uno di loro. */
    val probeRects = arrayOfNulls<androidx.compose.ui.geometry.Rect>(4)
    var layerTop = 0f
    var layerHeight = 1f

    /** Inizio e fine del test, per la finestra (MainActivity: immersivo, schermo acceso, orientamento bloccato). */
    var onRunning: (Boolean) -> Unit = {}

    private var engine: TestEngine? = null
    /** Cambia a ogni test: chiave del ciclo dei fotogrammi. */
    var testKey by mutableStateOf(0)
        private set
    private var startUnix = 0L
    private var startZoned: ZonedDateTime? = null
    private var sessionId = ""
    /** Ultimo evento "Ho sonno" registrato (ora), per la conferma nella pagina. */
    var sleepySaved by mutableStateOf<String?>(null)
        private set

    private val root get() = Quick.root(app)

    init {
        // Le due basi dei tempi devono coincidere (CLOCK_MONOTONIC): lo si scrive nel log.
        Log.i(TAG, "nanoTime − uptimeNanos = ${(System.nanoTime() - SystemClock.uptimeNanos()) / 1000} µs")
    }

    /**
     * All'apertura di una pagina ([k] = "pvt" | "batteria" | "sonno") e al ritorno nella scheda Esercizi (k nullo:
     * solo i conteggi di oggi): vault e righe di oggi (mai durante il test).
     */
    fun prepare(k: String? = null) {
        if (running) return
        if (k != null && k != kind) {
            done()
            // Scelte vuote in ogni pagina: un KSS rimasto da un'altra pagina non va registrato per inerzia.
            kss = null
            fog = null
            context.clear()
            kind = k
            todayRows = null
            confirmDelete = null
            sleepySaved = null
            notice = null
        }
        scope.launch {
            vaultOk = withContext(Dispatchers.IO) { Environment.isExternalStorageManager() && Nucleo.haVault(root) }
            if (vaultOk == true) refreshToday()
        }
    }

    /** Rilegge le righe di oggi (tutte e tre le pagine, per i conteggi); restituisce i PVT (per il confronto). */
    private suspend fun refreshToday(): List<SessionRow>? {
        if (running) return null
        val r = withContext(Dispatchers.IO) { runCatching { TestSessions.today(app, LocalDate.now()) }.getOrNull() }
        if (r == null) { todayRows = null; return null }
        todayCount[PVT] = r.pvt.size
        todayCount[BATTERY] = r.battery.size
        todayCount[SLEEPY] = r.sleepy.size
        todayRows = when (kind) { BATTERY -> r.battery; SLEEPY -> r.sleepy; else -> r.pvt }
        return r.pvtAll
    }

    fun deleteSession(row: TodayRow) {
        scope.launch {
            val err = withContext(Dispatchers.IO) { row.rels.map { TestSessions.delete(app, it) }.firstOrNull { it.isNotEmpty() }.orEmpty() }
            deleteError = err.ifEmpty { null }
            confirmDelete = null
            refreshToday()
            Log.i(TAG, "eliminata ${row.rels}: ${err.ifEmpty { "ok" }}")
        }
    }

    /** "Ho sonno adesso": un evento con il KSS scelto, subito salvato. */
    fun saveSleepy() {
        val k = kss ?: return
        val z = ZonedDateTime.now(ZoneId.systemDefault())
        val json = "{\"format\":1,\"id\":\"${hex(8)}\",\"start\":${System.currentTimeMillis() / 1000},\"utc_offset_min\":${z.offset.totalSeconds / 60},\"kss\":$k}"
        scope.launch {
            val err = withContext(Dispatchers.IO) { Nucleo.salvaTest(root, deviceIdOf(app), SLEEPY, json) }
            if (err.isNotEmpty()) { saveError = err; return@launch }
            saveError = null
            sleepySaved = "%02d:%02d".format(z.hour, z.minute)
            kss = null
            Log.i(TAG, "ho sonno: KSS $k salvato")
            refreshToday()
        }
    }

    fun start() {
        if (running || kss == null || fog == null || kind == SLEEPY) return
        notice = null
        confirming = false
        confirmDelete = null
        lastLetter = null
        val e: TestEngine = if (kind == BATTERY) BatteryEngine({ Math.random() }, batteryPvtS) else PvtEngine(durationS) { Math.random() }
        startZoned = ZonedDateTime.now(ZoneId.systemDefault())
        startUnix = System.currentTimeMillis() / 1000
        sessionId = hex(8)
        onRunning(true)
        e.begin(System.nanoTime())
        screen = e.screen
        engine = e
        testKey++
        step = Step.TEST
        Log.i(TAG, (if (kind == BATTERY) "batteria iniziata" else "test iniziato (${durationS.toInt()} s)") + ": letture sospese")
    }

    /** Fine senza salvare (abbandono, app in background). */
    private fun abandon(msg: String?) {
        if (!running) return
        engine = null
        confirming = false
        step = Step.SETUP
        notice = msg
        onRunning(false)
        Log.i(TAG, "test abbandonato: niente salvato")
    }

    /** Ciclo dei fotogrammi del test (da un LaunchedEffect): lo stato cambiato qui si disegna nello stesso fotogramma. */
    suspend fun runFrames() {
        val e = engine ?: return
        while (engine === e && !e.done) {
            withFrameNanos { ns ->
                if (!e.paused) {
                    val before = screen
                    screen = e.onFrame(ns)
                    // SART: una cifra nuova parte bianca (l'esito del tocco di prima non si trascina sulla cifra dopo).
                    // Lo stesso per le lettere del 2-back.
                    if (screen is PvtEngine.Screen.Digit && before !is PvtEngine.Screen.Digit) { flash = null; lastFb = e.feedback }
                    (screen as? PvtEngine.Screen.Letter)?.let { s ->
                        if (before !is PvtEngine.Screen.Letter) { flash = null; lastFb = e.feedback }
                        lastLetter = s.letter
                    }
                    syncFeedback(e, ns)
                }
            }
        }
        if (engine === e && e.done) finish(e)
    }

    private fun eventNanos(ev: MotionEvent): Long =
        if (Build.VERSION.SDK_INT >= 34) ev.eventTimeNanos else ev.eventTime * 1_000_000L

    /** Da MainActivity.dispatchTouchEvent. True = tocco del test (consumato, non arriva a Compose). */
    fun onTouch(ev: MotionEvent): Boolean {
        val e = engine
        if (!running || e == null || confirming) return false
        val a = ev.actionMasked
        if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) {
            val i = ev.actionIndex
            val y = if (screen == PvtEngine.Screen.Probe) {
                // Riquadro centrato: il pulsante toccato diventa la sua fascia per SartEngine.option; fuori = fascia della domanda.
                val k = probeRects.indexOfFirst { it != null && it.contains(androidx.compose.ui.geometry.Offset(ev.getX(i), ev.getY(i))) }
                if (k < 0) 0.1f else SartEngine.PROBE_HEADER + (k + 0.5f) * (1f - SartEngine.PROBE_HEADER) / 4f
            } else ((ev.getY(i) - layerTop) / layerHeight.coerceAtLeast(1f))
            val t = eventNanos(ev)
            if (e.onTouchDown(t, y)) { screen = e.screen; syncFeedback(e, t) }
        }
        return true
    }

    /** Finestra coperta (tendina, avviso "schermo intero"): pausa senza domande, al ritorno si riprende. */
    fun onFocus(hasFocus: Boolean) {
        val e = engine ?: return
        if (!running) return
        if (!hasFocus) {
            e.pause(System.nanoTime())
            screen = e.screen
        } else {
            onRunning(true)
            if (!confirming && e.paused) { e.resume(System.nanoTime()); screen = e.screen }
        }
    }

    /** App in background durante il test: abbandonato. */
    fun onStop() = abandon(tr("Test interrotto: non salvato.", "Test interrupted: not saved."))

    /** Indietro durante il test: pausa e domanda. */
    fun askAbandon() {
        val e = engine ?: return
        if (confirming) return
        e.pause(System.nanoTime())
        screen = e.screen
        confirming = true
    }

    fun continueTest() {
        confirming = false
        engine?.let { it.resume(System.nanoTime()); screen = it.screen }
        onRunning(true)
    }

    fun abandonConfirmed() = abandon(null)

    /** Fine del test: esiti dal nucleo, salvataggio cifrato, poi (solo ora) le sessioni passate. */
    private fun finish(e: TestEngine) {
        if (e is BatteryEngine) return finishBattery(e)
        e as PvtEngine
        engine = null
        val z = startZoned ?: ZonedDateTime.now()
        val json = e.toJson(sessionId, startUnix, z.offset.totalSeconds / 60, durationS, kss ?: 5, fog ?: 5, context.toList())
        summary = Nucleo.esitiPvt(json).takeIf { it.isNotEmpty() }?.let { JSONObject(it) }
        saveError = null
        comparison = null
        step = Step.RESULT
        onRunning(false)
        Log.i(TAG, "test finito: letture riprese")
        if (summary == null) return
        val id = sessionId
        scope.launch {
            val err = withContext(Dispatchers.IO) { Nucleo.salvaPvt(root, deviceIdOf(app), json) }
            if (err.isNotEmpty()) { saveError = err; return@launch }
            Log.i(TAG, "salvata la sessione $id (${e.trials.size} prove)")
            val all = refreshToday()
            Log.i(TAG, "sessioni rilette: ${all?.size}, questa presente: ${all?.any { it.id == id }}, oggi: ${todayRows?.size}")
            comparison = all?.let { list -> compare(list.map { it.past() }, z.hour, id, durationS) }
        }
    }

    /**
     * Fine della batteria: tre sessioni separate (PVT 120 s, SART, 2-back) con lo stesso id di batteria, ciascuna
     * con l'ora del suo inizio; KSS, nebbia e contesto scelti una volta all'inizio valgono per tutte e tre.
     */
    private fun finishBattery(b: BatteryEngine) {
        engine = null
        val z = startZoned ?: ZonedDateTime.now()
        val off = z.offset.totalSeconds / 60
        val bat = sessionId
        val at = { i: Int -> startUnix + (b.startsNs[i] - b.startsNs[0]) / 1_000_000_000L }
        val (k, f, ctx) = Triple(kss ?: 5, fog ?: 5, context.toList())
        val pvtJson = b.pvt.toJson(hex(8), at(0), off, batteryPvtS, k, f, ctx, battery = bat)
        val sartJson = b.sart.toJson(hex(8), bat, at(1), off, k, f, ctx)
        val nbackJson = b.nback.toJson(hex(8), bat, at(2), off, k, f, ctx)
        summary = Nucleo.esitiPvt(pvtJson).takeIf { it.isNotEmpty() }?.let { JSONObject(it) }
        sartSummary = Nucleo.esitiTest(SART, sartJson).takeIf { it.isNotEmpty() }?.let { JSONObject(it) }
        nbackSummary = Nucleo.esitiTest(NBACK, nbackJson).takeIf { it.isNotEmpty() }?.let { JSONObject(it) }
        batterySeconds = (b.endNs - b.startNs) / 1e9
        saveError = null
        comparison = null
        step = Step.RESULT
        onRunning(false)
        Log.i(TAG, "batteria finita in %.1f s (inizio SART a %.1f s, 2-back a %.1f s; SART %.1f s, 2-back %.1f s): letture riprese".format(
            java.util.Locale.ROOT, batterySeconds, (b.startsNs[1] - b.startsNs[0]) / 1e9, (b.startsNs[2] - b.startsNs[0]) / 1e9, b.sart.durationS(), b.nback.durationS()))
        scope.launch {
            val errs = withContext(Dispatchers.IO) {
                listOfNotNull(
                    summary?.let { Nucleo.salvaPvt(root, deviceIdOf(app), pvtJson) },
                    sartSummary?.let { Nucleo.salvaTest(root, deviceIdOf(app), SART, sartJson) },
                    nbackSummary?.let { Nucleo.salvaTest(root, deviceIdOf(app), NBACK, nbackJson) },
                ).filter { it.isNotEmpty() }
            }
            if (errs.isNotEmpty() || summary == null || sartSummary == null || nbackSummary == null) {
                saveError = errs.joinToString("; ").ifEmpty { tr("Una parte senza risposte valide: non salvata.", "One part had no valid responses: not saved.") }
            }
            Log.i(TAG, "batteria $bat salvata (errori: ${errs.size}); prove SART ${b.sart.sequence.size}, domande ${b.sart.answers.size}, 2-back ${b.nback.letters.size}")
            refreshToday()
            Log.i(TAG, "batterie di oggi: ${todayCount[BATTERY]}")
        }
    }

    /** "Fatto" o pagina chiusa sul risultato: si torna alle scelte, vuote (ogni test ha le sue). */
    fun done() {
        if (step != Step.RESULT) return
        step = Step.SETUP
        summary = null
        sartSummary = null
        nbackSummary = null
        batterySeconds = null
        comparison = null
        saveError = null
        kss = null
        fog = null
        context.clear()
    }

    /** Durata del PVT nella batteria: 120 s (più corta solo in debug, extra `batteria_pvt_s`). */
    var batteryPvtS = PvtEngine.BATTERY_S

    companion object {
        /** Durata del bordo verde/rosso di SART e 2-back. */
        const val FLASH_NS = 200_000_000L
        const val TAG = "GlancePvt"
        const val PVT = "pvt"
        const val BATTERY = "batteria"
        const val SLEEPY = "sonno"
        const val SART = "sart"
        const val NBACK = "nback"
        val PAGES = setOf(PVT, BATTERY, SLEEPY)
    }
}
