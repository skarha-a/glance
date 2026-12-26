package it.glance.app.pvt

import java.util.Locale

/**
 * Un test a schermo intero guidato dai fotogrammi e dai tocchi (nanosecondi, base CLOCK_MONOTONIC), come il PVT.
 * [onTouchDown] riceve anche la posizione verticale del tocco (0 = alto, 1 = basso dello strato del test),
 * che serve solo alle domande del SART.
 */
interface TestEngine {
    val screen: PvtEngine.Screen
    val done: Boolean
    val running: Boolean
    val paused: Boolean
    fun begin(nowNs: Long)
    fun onFrame(frameNs: Long): PvtEngine.Screen
    fun onTouchDown(eventNs: Long, yFrac: Float): Boolean
    fun pause(nowNs: Long)
    fun resume(nowNs: Long)
    /** Ultimo esito da mostrare (SART, 2-back); null = nessuno. Un oggetto nuovo per ogni esito. */
    val feedback: Feedback? get() = null
}

/** Esito di una prova da mostrare come bordo verde/rosso: [ok] risposta giusta, [atNs] istante (tocco o fine prova). */
class Feedback(val ok: Boolean, val atNs: Long)

private fun ms(ns: Long) = ns / 1e6
private fun d(x: Double) = String.format(Locale.ROOT, "%.3f", x)

/** Intestazione comune del JSON (formato 1, come il PVT). */
private fun head(sb: StringBuilder, id: String, battery: String, startUnix: Long, utcOffsetMin: Int, durationS: Double, kss: Int, fog: Int, context: List<String>) {
    sb.append("{\"format\":1,\"id\":\"").append(id).append("\",\"battery\":\"").append(battery).append("\",\"start\":").append(startUnix)
        .append(",\"utc_offset_min\":").append(utcOffsetMin).append(",\"duration_s\":").append(d(durationS))
        .append(",\"kss\":").append(kss).append(",\"fog\":").append(fog).append(",\"context\":[")
        .append(context.joinToString(",") { "\"$it\"" }).append("]")
}

/** Fisher–Yates con il generatore dato (0 ≤ random() < 1). */
internal fun <T> MutableList<T>.shuffleWith(random: () -> Double) {
    for (i in size - 1 downTo 1) {
        val j = (random() * (i + 1)).toInt().coerceIn(0, i)
        val t = this[i]; this[i] = this[j]; this[j] = t
    }
}

/**
 * Prove a tempo fisso (SART e 2-back): la prova i inizia al primo fotogramma dopo l'istante previsto
 * (istante previsto della precedente + SOA, così i fotogrammi non accumulano ritardo); il primo tocco fra l'inizio di una prova e l'inizio della successiva è la
 * risposta (TR dal fotogramma). Un tocco consegnato dopo l'inizio di una prova ma con istante precedente
 * conta per la prova prima, se non aveva risposta. Pausa = la prova in corso si rifà da capo. Prima della prima
 * prova, dopo una domanda e dopo una pausa: [leadNs] di schermo vuoto (0,5 s nella batteria).
 */
abstract class TimedTrials(private val n: Int, private val soaNs: Long, private val leadNs: Long) : TestEngine {
    protected enum class Phase { IDLE, BLANK, TRIAL, PROBE, PAUSED, DONE }

    protected var phase = Phase.IDLE
    final override var screen: PvtEngine.Screen = PvtEngine.Screen.Blank
        protected set
    override val done get() = phase == Phase.DONE
    override val running get() = phase != Phase.IDLE && phase != Phase.DONE
    override val paused get() = phase == Phase.PAUSED

    protected var startNs = 0L
    private var pausedFrom: Phase = Phase.BLANK
    private var nextAt = 0L
    private var onsetNs = 0L
    /** Comparsa della domanda (o ripresa dopo una pausa su di lei): i tocchi prima di [PROBE_LOCK_NS] da qui non contano. */
    protected var probeAtNs = 0L
    /** Prova in corso (0-based); -1 prima della prima. */
    protected var cur = -1
    val tap = BooleanArray(n)
    val rtMs = DoubleArray(n) { Double.NaN }
    val tMs = DoubleArray(n)
    private val onsets = LongArray(n)
    /** Pause escluse: per la durata. */
    private var pausedNs = 0L
    private var pausedAt = 0L
    var endNs = 0L
        private set

    /** Cosa mostrare della prova i a [el] ns dal suo inizio. */
    protected abstract fun stimulus(i: Int, elNs: Long): PvtEngine.Screen
    /** Dopo la prova i (0-based): true = domanda (fase PROBE). */
    protected open fun probeAfter(i: Int) = false
    /** La prova i chiede un tocco (SART: cifra diversa da 3; 2-back: bersaglio). */
    protected abstract fun shouldTap(i: Int): Boolean
    /**
     * Omissione = rosso [missLeadNs] prima della fine della prova (0 = niente), così l'esito cade sulla prova stessa e
     * non sulla successiva. È solo un avviso: un tocco negli ultimi istanti conta ancora e diventa verde. Il SART no.
     */
    protected open val missLeadNs = 0L
    private var missShown = -1

    final override var feedback: Feedback? = null
        private set

    private fun warnMiss(i: Int, ns: Long) {
        if (missLeadNs > 0 && i >= 0 && missShown != i && !tap[i] && shouldTap(i) && ns >= nextAt - missLeadNs) {
            missShown = i
            feedback = Feedback(false, ns)
        }
    }

    override fun begin(nowNs: Long) {
        startNs = nowNs
        blank(nowNs)
    }

    private fun blank(fromNs: Long) {
        phase = Phase.BLANK
        nextAt = fromNs + leadNs
        screen = PvtEngine.Screen.Blank
    }

    override fun onFrame(frameNs: Long): PvtEngine.Screen {
        if (phase == Phase.BLANK && frameNs >= nextAt) startTrial(cur + 1, frameNs, nextAt)
        if (phase == Phase.TRIAL) {
            warnMiss(cur, frameNs)
            if (frameNs >= nextAt) {
                if (probeAfter(cur)) {
                    phase = Phase.PROBE
                    probeAtNs = frameNs
                    screen = PvtEngine.Screen.Probe
                    return screen
                }
                if (cur + 1 >= n) return finish(frameNs)
                startTrial(cur + 1, frameNs, nextAt)
            }
            screen = stimulus(cur, frameNs - onsetNs)
        }
        return screen
    }

    /** Prova i al fotogramma [frameNs]; la successiva è prevista a [plannedNs] + SOA (niente deriva dei fotogrammi). */
    private fun startTrial(i: Int, frameNs: Long, plannedNs: Long) {
        cur = i
        phase = Phase.TRIAL
        onsetNs = frameNs
        onsets[i] = frameNs
        tMs[i] = ms(frameNs - startNs)
        tap[i] = false
        rtMs[i] = Double.NaN
        nextAt = plannedNs + soaNs
        screen = stimulus(i, 0)
    }

    private fun finish(frameNs: Long): PvtEngine.Screen {
        phase = Phase.DONE
        endNs = frameNs
        screen = PvtEngine.Screen.Done
        return screen
    }

    /** Risposta alla domanda (solo SART): dopo 1 s vuoto la prova successiva. */
    protected fun probeAnswered(eventNs: Long) {
        if (cur + 1 >= n) { finish(eventNs); return }
        blank(eventNs)
    }

    protected open fun onProbeTouch(eventNs: Long, yFrac: Float): Boolean = false

    override fun onTouchDown(eventNs: Long, yFrac: Float): Boolean {
        when (phase) {
            Phase.PROBE -> return onProbeTouch(eventNs, yFrac)
            Phase.TRIAL -> {
                val i = if (eventNs < onsetNs) cur - 1 else cur
                if (i < 0 || tap[i] || eventNs < onsets[i] || eventNs >= onsets[i] + soaNs) return true
                tap[i] = true
                rtMs[i] = ms(eventNs - onsets[i])
                feedback = Feedback(shouldTap(i), eventNs)
                return true
            }
            else -> return false
        }
    }

    override fun pause(nowNs: Long) {
        if (!running || phase == Phase.PAUSED) return
        pausedFrom = phase
        phase = Phase.PAUSED
        pausedAt = nowNs
        screen = PvtEngine.Screen.Blank
    }

    override fun resume(nowNs: Long) {
        if (phase != Phase.PAUSED) return
        pausedNs += nowNs - pausedAt
        if (pausedFrom == Phase.PROBE) {
            phase = Phase.PROBE
            probeAtNs = nowNs
            screen = PvtEngine.Screen.Probe
            return
        }
        // La prova interrotta si rifà: si torna a prima di lei.
        if (pausedFrom == Phase.TRIAL) cur -= 1
        blank(nowNs)
    }

    /** Durata effettiva in secondi, pause escluse. */
    fun durationS(): Double = (endNs - startNs - pausedNs) / 1e9
}

/**
 * SART (Robertson et al. 1997), versione corta della batteria: cifre 1–9, 12 per cifra (108 prove, 12 no-go) in
 * ordine casuale, 5 taglie (48, 72, 94, 100, 120 sp; per cifra ogni taglia 2 volte + 2 a caso); cifra 250 ms poi
 * maschera 900 ms (≈ 124 s); toccare a ogni cifra tranne il 3. 3 domande sul pensiero dopo le prove di [probes]
 * (1-based): risposta = tocco su una delle 4 fasce dello schermo.
 */
class SartEngine(random: () -> Double, val sequence: List<Pair<Int, Int>> = sartSequence(random), val probes: List<Int> = probePositions(random)) :
    TimedTrials(sequence.size, SOA_NS, LEAD_NS) {
    data class ProbeAnswer(val after: Int, val answer: String, val tMs: Double)

    val answers = mutableListOf<ProbeAnswer>()

    override fun stimulus(i: Int, elNs: Long): PvtEngine.Screen =
        if (elNs < DIGIT_NS) PvtEngine.Screen.Digit(sequence[i].first, SIZES_SP[sequence[i].second]) else PvtEngine.Screen.Mask

    override fun probeAfter(i: Int) = (i + 1) in probes && answers.none { it.after == i + 1 }
    override fun shouldTap(i: Int) = sequence[i].first != NOGO

    override fun onProbeTouch(eventNs: Long, yFrac: Float): Boolean {
        // Tocco d'inerzia del ritmo del SART appena compare la domanda: non è una risposta.
        if (eventNs - probeAtNs < PROBE_LOCK_NS) return true
        val k = option(yFrac) ?: return true
        answers += ProbeAnswer(cur + 1, ANSWERS[k], ms(eventNs - startNs))
        probeAnswered(eventNs)
        return true
    }

    fun toJson(id: String, battery: String, startUnix: Long, utcOffsetMin: Int, kss: Int, fog: Int, context: List<String>): String {
        val sb = StringBuilder()
        head(sb, id, battery, startUnix, utcOffsetMin, durationS(), kss, fog, context)
        sb.append(",\"trials\":[")
        sequence.forEachIndexed { i, (digit, size) ->
            if (i > 0) sb.append(',')
            sb.append("{\"n\":").append(i + 1).append(",\"digit\":").append(digit).append(",\"size\":").append(size)
                .append(",\"tap\":").append(tap[i]).append(",\"rt_ms\":").append(if (tap[i]) d(rtMs[i]) else "null")
                .append(",\"t_ms\":").append(d(tMs[i])).append('}')
        }
        sb.append("],\"probes\":[")
        answers.forEachIndexed { i, a ->
            if (i > 0) sb.append(',')
            sb.append("{\"after\":").append(a.after).append(",\"answer\":\"").append(a.answer).append("\",\"t_ms\":").append(d(a.tMs)).append('}')
        }
        return sb.append("]}").toString()
    }

    companion object {
        const val SOA_NS = 1_150_000_000L
        const val DIGIT_NS = 250_000_000L
        const val LEAD_NS = 500_000_000L
        /** Dopo la comparsa della domanda, 0,6 s in cui i tocchi si ignorano. */
        const val PROBE_LOCK_NS = 600_000_000L
        const val PER_DIGIT = 12
        const val NOGO = 3
        val SIZES_SP = intArrayOf(48, 72, 94, 100, 120)
        val ANSWERS = listOf("on_task", "mind_wandering", "blank", "sleepy")
        /** La domanda occupa il 20% in alto; le 4 risposte sono fasce del 20% sotto. */
        const val PROBE_HEADER = 0.2f

        fun option(yFrac: Float): Int? {
            if (yFrac < PROBE_HEADER || yFrac >= 1f) return null
            return ((yFrac - PROBE_HEADER) / ((1f - PROBE_HEADER) / 4f)).toInt().coerceIn(0, 3)
        }

        /** 108 prove: ogni cifra 1–9 12 volte; per cifra ogni taglia 0–4 due volte più 2 taglie diverse a caso; mescolate. */
        fun sartSequence(random: () -> Double): List<Pair<Int, Int>> {
            val l = mutableListOf<Pair<Int, Int>>()
            for (digit in 1..9) {
                val sizes = (0..4).toMutableList().also { it.shuffleWith(random) }
                val per = (0 until PER_DIGIT).map { k -> if (k < 10) k % 5 else sizes[k - 10] }
                per.forEach { l += digit to it }
            }
            l.shuffleWith(random)
            return l
        }

        /**
         * [count] domande (dopo la prova p, 1-based): la prima non prima di [first], almeno [gap] prove fra due, l'ultima
         * entro [total]. p_i = first + gap·i + u_i con u ordinati uniformi in 0..(total − first − gap·(count − 1)).
         */
        fun probePositions(random: () -> Double, count: Int = 3, first: Int = 15, gap: Int = 25, total: Int = 108): List<Int> {
            val slack = total - first - gap * (count - 1)
            val u = List(count) { (random() * (slack + 1)).toInt().coerceIn(0, slack) }.sorted()
            return u.mapIndexed { i, x -> first + gap * i + x }
        }
    }
}

/**
 * 2-back con consonanti, versione della batteria: 30 lettere, 500 ms visibile poi 1300 ms vuoto (≈ 54 s); toccare
 * solo se la lettera è uguale a quella di due posizioni prima. Sequenza con [TARGETS] bersagli (non nelle prime 2)
 * e [LURES] richiami 1-back (uguale alla precedente ma non a quella di due prima).
 */
class NbackEngine(random: () -> Double, val letters: List<Char> = nbackSequence(random)) : TimedTrials(letters.size, SOA_NS, SartEngine.LEAD_NS) {
    override fun stimulus(i: Int, elNs: Long): PvtEngine.Screen =
        if (elNs < LETTER_NS) PvtEngine.Screen.Letter(letters[i]) else PvtEngine.Screen.Blank

    fun isTarget(i: Int) = i >= 2 && letters[i] == letters[i - 2]
    override fun shouldTap(i: Int) = isTarget(i)
    override val missLeadNs = MISS_LEAD_NS

    fun toJson(id: String, battery: String, startUnix: Long, utcOffsetMin: Int, kss: Int, fog: Int, context: List<String>): String {
        val sb = StringBuilder()
        head(sb, id, battery, startUnix, utcOffsetMin, durationS(), kss, fog, context)
        sb.append(",\"trials\":[")
        letters.forEachIndexed { i, c ->
            if (i > 0) sb.append(',')
            sb.append("{\"n\":").append(i + 1).append(",\"letter\":\"").append(c).append("\",\"target\":").append(isTarget(i))
                .append(",\"tap\":").append(tap[i]).append(",\"rt_ms\":").append(if (tap[i]) d(rtMs[i]) else "null")
                .append(",\"t_ms\":").append(d(tMs[i])).append('}')
        }
        return sb.append("]}").toString()
    }

    companion object {
        const val SOA_NS = 1_800_000_000L
        const val LETTER_NS = 500_000_000L
        /** Bersaglio non toccato: la lettera torna rossa negli ultimi 200 ms della sua prova (= durata dell'esito). */
        const val MISS_LEAD_NS = 200_000_000L
        const val N = 30
        const val TARGETS = 10
        const val LURES = 2
        const val CONSONANTS = "BCDFGHKLMNPRSTVZ"

        /**
         * Sequenza con esattamente [TARGETS] bersagli e [LURES] richiami. Corretta per costruzione: un richiamo non
         * è seguito da un bersaglio né da un altro richiamo (sarebbero anche 1-back o 2-back insieme); le altre
         * lettere sono diverse dalle due precedenti. Si ridisegnano i bersagli solo se mancano posti per i richiami.
         */
        fun nbackSequence(random: () -> Double): List<Char> {
            fun pick(not: Set<Char>): Char {
                val ok = CONSONANTS.filter { it !in not }
                return ok[(random() * ok.length).toInt().coerceIn(0, ok.length - 1)]
            }
            repeat(1000) {
                val pos = (2 until N).toMutableList().also { it.shuffleWith(random) }
                val targets = pos.take(TARGETS).toSet()
                val lures = mutableSetOf<Int>()
                for (i in pos.drop(TARGETS)) {
                    if (lures.size == LURES) break
                    if ((i + 1) !in targets && (i + 1) !in lures && (i - 1) !in lures) lures += i
                }
                if (lures.size < LURES) return@repeat
                val l = mutableListOf<Char>()
                for (i in 0 until N) {
                    val p1 = l.getOrNull(i - 1)
                    val p2 = l.getOrNull(i - 2)
                    l += when (i) {
                        in targets -> p2!!
                        in lures -> p1!!
                        else -> pick(setOfNotNull(p1, p2))
                    }
                }
                return l
            }
            error("generatore casuale non valido")
        }
    }
}

/**
 * Batteria da 5 minuti: PVT di [pvtS] s → istruzioni → SART → istruzioni → 2-back. Le istruzioni restano finché
 * non si tocca (niente partenza automatica, 19/11/2026). Ogni test resta una sessione a sé.
 */
class BatteryEngine(random: () -> Double, pvtS: Double = PvtEngine.BATTERY_S) : TestEngine {
    val pvt = PvtEngine(pvtS, random)
    val sart = SartEngine(random)
    val nback = NbackEngine(random)
    private val parts: List<TestEngine> = listOf(pvt, sart, nback)

    /** Test in corso: 0 PVT, 1 SART, 2 2-back, 3 = finita. */
    var stage = 0
        private set
    private var started = false
    private var intro = false
    private var introPaused = false
    private var introTapped = false
    /** Istante d'inizio di ciascun test (per l'ora salvata in ciascuna sessione) e fine della batteria. */
    val startsNs = LongArray(3)
    var startNs = 0L
        private set
    var endNs = 0L
        private set

    override var screen: PvtEngine.Screen = PvtEngine.Screen.Blank
        private set
    override val done get() = stage >= parts.size
    override val running get() = started && !done
    override val paused get() = if (intro) introPaused else !done && parts[stage].paused
    override val feedback: Feedback? get() = if (intro || done) null else parts[stage].feedback

    override fun begin(nowNs: Long) {
        started = true
        startNs = nowNs
        startsNs[0] = nowNs
        parts[0].begin(nowNs)
        screen = parts[0].screen
    }

    override fun onFrame(frameNs: Long): PvtEngine.Screen {
        if (done) return screen
        if (intro) {
            if (introPaused || !introTapped) return screen
            intro = false
            startsNs[stage] = frameNs
            parts[stage].begin(frameNs)
        }
        val s = parts[stage].onFrame(frameNs)
        if (parts[stage].done) {
            stage++
            if (done) {
                endNs = frameNs
                screen = PvtEngine.Screen.Done
                return screen
            }
            intro = true
            introTapped = false
            screen = PvtEngine.Screen.Intro(stage)
            return screen
        }
        screen = s
        return s
    }

    override fun onTouchDown(eventNs: Long, yFrac: Float): Boolean {
        if (!running) return false
        if (intro) { if (!introPaused) introTapped = true; return true }
        val r = parts[stage].onTouchDown(eventNs, yFrac)
        screen = parts[stage].screen
        return r
    }

    override fun pause(nowNs: Long) {
        if (!running) return
        if (intro) introPaused = true else { parts[stage].pause(nowNs); screen = parts[stage].screen }
    }

    override fun resume(nowNs: Long) {
        if (!running) return
        if (intro) {
            introPaused = false
        } else { parts[stage].resume(nowNs); screen = parts[stage].screen }
    }

}
