package it.glance.app.pvt

import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneOffset
import java.util.Locale

/**
 * Logica del PVT-B, senza Android: riceve gli istanti dei fotogrammi e dei tocchi (nanosecondi,
 * stessa base CLOCK_MONOTONIC) e decide cosa mostrare e come classificare ogni prova.
 * Parametri come nel PVT-B (Basner et al. 2011):
 * - feedback di 1 s dopo ogni prova, poi attesa uniforme 0–3 s (ISI 1–4 s compreso il feedback);
 * - inizio dello stimolo = istante del fotogramma in cui il contatore si disegna la prima volta;
 * - TR ≥ 100 ms valido, < 100 ms o tocco nell'attesa = falsa partenza ("Troppo presto" per 1 s);
 * - nessuna risposta entro 30 s = timeout (lapsus con TR = 30 s);
 * - il test finisce alla fine del feedback che supera la durata (come il `while` dello script).
 * I tocchi durante il feedback si ignorano (lo script svuota la tastiera).
 */
class PvtEngine(durationS: Double, private val random: () -> Double) : TestEngine {
    sealed interface Screen {
        data object Blank : Screen
        /** Contatore che scorre: millisecondi dall'inizio dello stimolo. */
        data class Counter(val ms: Long) : Screen
        /** Feedback: il TR appena misurato. */
        data class Result(val ms: Long) : Screen
        data object TooEarly : Screen
        data object Done : Screen
        // SART, 2-back (CogEngines.kt)
        data class Digit(val digit: Int, val sizeSp: Int) : Screen
        data object Mask : Screen
        data class Letter(val letter: Char) : Screen
        /** Domanda sul pensiero del SART. */
        data object Probe : Screen
        /** Istruzioni della batteria prima del test numero [stage] (1 SART, 2 2-back). */
        data class Intro(val stage: Int) : Screen
    }

    data class Trial(val n: Int, val kind: String, val rtMs: Double?, val isiMs: Double, val tMs: Double)

    private enum class Phase { IDLE, FEEDBACK, WAIT, STIMULUS, PAUSED, DONE }

    private val durationNs = (durationS * 1e9).toLong()
    private var phase = Phase.IDLE
    private var startNs = 0L
    private var endNs = 0L
    private var feedbackUntil = 0L
    private var waitStartNs = 0L
    private var plannedWaitMs = 0.0
    private var stimAtNs = 0L
    private var onsetNs = 0L
    private var pausedAt = 0L

    override var screen: Screen = Screen.Blank
        private set
    val trials = mutableListOf<Trial>()
    override val done get() = phase == Phase.DONE
    override val running get() = phase != Phase.IDLE && phase != Phase.DONE
    override val paused get() = phase == Phase.PAUSED

    /** Inizio: 1 s di schermo vuoto (come lo script) e poi la prima attesa. */
    override fun begin(nowNs: Long) {
        startNs = nowNs
        endNs = nowNs + durationNs
        feedback(nowNs, Screen.Blank)
    }

    private fun feedback(fromNs: Long, s: Screen) {
        phase = Phase.FEEDBACK
        feedbackUntil = fromNs + FEEDBACK_NS
        screen = s
    }

    private fun startWait(atNs: Long) {
        phase = Phase.WAIT
        waitStartNs = atNs
        plannedWaitMs = random().coerceIn(0.0, 1.0) * MAX_WAIT_MS
        stimAtNs = atNs + (plannedWaitMs * 1e6).toLong()
        screen = Screen.Blank
    }

    private fun ms(ns: Long) = ns / 1e6

    /** Un fotogramma (istante di Choreographer): restituisce cosa disegnare in questo fotogramma. */
    override fun onFrame(frameNs: Long): Screen {
        if (phase == Phase.FEEDBACK && frameNs >= feedbackUntil) {
            if (feedbackUntil >= endNs) {
                phase = Phase.DONE
                screen = Screen.Done
                return screen
            }
            startWait(feedbackUntil)
        }
        if (phase == Phase.WAIT && frameNs >= stimAtNs) {
            // Il contatore compare in questo fotogramma: è l'inizio dello stimolo.
            phase = Phase.STIMULUS
            onsetNs = frameNs
        }
        if (phase == Phase.STIMULUS) {
            val el = frameNs - onsetNs
            if (el >= TIMEOUT_NS) {
                record("timeout", TIMEOUT_MS)
                feedback(frameNs, Screen.Result(TIMEOUT_MS.toLong()))
            } else {
                screen = Screen.Counter(el / 1_000_000)
            }
        }
        return screen
    }

    private fun record(kind: String, rt: Double) {
        trials += Trial(trials.size + 1, kind, rt, ms(onsetNs - waitStartNs), ms(onsetNs - startNs))
    }

    /** Tocco (istante dell'evento). True se ha contato (risposta o falsa partenza). */
    override fun onTouchDown(eventNs: Long, yFrac: Float) = onTouchDown(eventNs)

    fun onTouchDown(eventNs: Long): Boolean {
        when (phase) {
            Phase.WAIT -> falseInWait(eventNs)
            Phase.STIMULUS -> {
                // Toccato prima che il contatore fosse disegnato: l'evento è arrivato dopo, ma il dito no.
                if (eventNs < onsetNs) return falseInWait(eventNs)
                // Classe decisa sul TR com'è scritto nel JSON (3 decimali): 99,9996 → 100.000 è valido (B-13).
                val rt = Math.round(ms(eventNs - onsetNs) * 1000) / 1000.0
                when {
                    rt >= TIMEOUT_MS -> {
                        record("timeout", TIMEOUT_MS)
                        feedback(eventNs, Screen.Result(TIMEOUT_MS.toLong()))
                    }
                    rt < MIN_RT_MS -> {
                        record("false", rt)
                        feedback(eventNs, Screen.TooEarly)
                    }
                    else -> {
                        record("valid", rt)
                        feedback(eventNs, Screen.Result(rt.toLong()))
                    }
                }
            }
            else -> return false
        }
        return true
    }

    private fun falseInWait(eventNs: Long): Boolean {
        trials += Trial(trials.size + 1, "false", null, plannedWaitMs, ms(eventNs - startNs))
        feedback(eventNs, Screen.TooEarly)
        return true
    }

    /** Pausa (Indietro, finestra coperta): la prova in corso si scarta. */
    override fun pause(nowNs: Long) {
        if (!running || phase == Phase.PAUSED) return
        phase = Phase.PAUSED
        pausedAt = nowNs
        screen = Screen.Blank
    }

    /** Si riprende con 1 s vuoto e una nuova attesa; la fine si sposta della durata della pausa. */
    override fun resume(nowNs: Long) {
        if (phase != Phase.PAUSED) return
        endNs += nowNs - pausedAt
        feedback(nowNs, Screen.Blank)
    }

    /** JSON della sessione (formato `pvt` del vault, docs/PIANO.md); gli esiti li calcola il nucleo. */
    fun toJson(id: String, startUnix: Long, utcOffsetMin: Int, durationS: Double, kss: Int, fog: Int, context: List<String>, battery: String = ""): String {
        fun d(x: Double) = String.format(Locale.ROOT, "%.3f", x)
        val sb = StringBuilder()
        sb.append("{\"format\":1,\"id\":\"").append(id).append('"')
        if (battery.isNotEmpty()) sb.append(",\"battery\":\"").append(battery).append('"')
        sb.append(",\"start\":").append(startUnix)
            .append(",\"utc_offset_min\":").append(utcOffsetMin).append(",\"duration_s\":").append(d(durationS))
            .append(",\"kss\":").append(kss).append(",\"fog\":").append(fog).append(",\"context\":[")
            .append(context.joinToString(",") { "\"$it\"" }).append("],\"trials\":[")
        trials.forEachIndexed { i, t ->
            if (i > 0) sb.append(',')
            sb.append("{\"n\":").append(t.n).append(",\"kind\":\"").append(t.kind).append("\",\"rt_ms\":")
                .append(t.rtMs?.let { d(it) } ?: "null").append(",\"isi_ms\":").append(d(t.isiMs))
                .append(",\"t_ms\":").append(d(t.tMs)).append('}')
        }
        return sb.append("]}").toString()
    }

    companion object {
        const val FEEDBACK_NS = 1_000_000_000L
        const val MAX_WAIT_MS = 3000.0
        const val MIN_RT_MS = 100.0
        const val TIMEOUT_MS = 30_000.0
        const val TIMEOUT_NS = 30_000_000_000L
        const val STANDARD_S = 180.0
        /** PVT della batteria da 5 minuti. */
        const val BATTERY_S = 120.0
    }
}

/** Fascia oraria per il confronto del risultato: mattina < 12, 12–15, 15–18, sera ≥ 18. */
enum class Band(val from: Int, val to: Int) {
    MORNING(0, 12), MIDDAY(12, 15), AFTERNOON(15, 18), EVENING(18, 24);

    companion object {
        fun of(hour: Int) = entries.first { hour >= it.from && hour < it.to }
    }
}

/** Una sessione passata, quanto basta per il confronto. */
data class PastSession(val id: String, val hour: Int, val durationS: Double, val rtMedianMs: Double, val lapses: Int, val scorePct: Double)

data class Comparison(val band: Band, val n: Int, val rtMedianMs: Double, val lapses: Double, val scorePct: Double)

/** Media delle sessioni precedenti di 3 minuti nella stessa fascia; null se sono meno di 3. */
fun compare(past: List<PastSession>, hour: Int, excludeId: String, durationS: Double): Comparison? {
    val band = Band.of(hour)
    val same = past.filter { it.id != excludeId && Band.of(it.hour) == band && kotlin.math.abs(it.durationS - durationS) < 0.5 }
    if (same.size < 3) return null
    return Comparison(band, same.size, same.map { it.rtMedianMs }.average(), same.map { it.lapses.toDouble() }.average(), same.map { it.scorePct }.average())
}

/** Una sessione salvata (da `Nucleo.sessioniPvt`), per le righe di oggi e il confronto. */
data class SessionRow(
    val rel: String,
    val id: String,
    val start: Long,
    val utcOffsetMin: Int,
    val durationS: Double,
    val rtMedianMs: Double,
    val lapses: Int,
    val scorePct: Double,
    /** Id della batteria da 5 minuti; vuoto = PVT da solo. */
    val battery: String = "",
) {
    /** Inizio in ora locale, con l'offset salvato nel file. */
    val local: LocalDateTime get() = LocalDateTime.ofEpochSecond(start + utcOffsetMin * 60L, 0, ZoneOffset.UTC)
    val time: String get() = "%02d:%02d".format(local.hour, local.minute)
    fun past() = PastSession(id, local.hour, durationS, rtMedianMs, lapses, scorePct)
}

/** Le sessioni di quel giorno (locale), dalla prima. */
fun List<SessionRow>.on(date: LocalDate): List<SessionRow> = filter { it.local.toLocalDate() == date }.sortedBy { it.start }
