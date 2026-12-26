package it.glance.app

import it.glance.app.pvt.BatteryEngine
import it.glance.app.pvt.NbackEngine
import it.glance.app.pvt.PvtEngine
import it.glance.app.pvt.PvtEngine.Screen
import it.glance.app.pvt.SartEngine
import it.glance.app.pvt.TestEngine
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** SART, 2-back e batteria da 5 minuti: sequenze, tempi, attribuzione dei tocchi, domande, durata totale. */
class CogEngineTest {
    private val ms = 1_000_000L

    private fun rnd(seed: Int): () -> Double { val r = Random(seed); return { r.nextDouble() } }

    /** Fotogrammi ogni 16 ms da [from] a [to] (ms); restituisce l'ultimo schermo. */
    private fun TestEngine.frames(from: Long, to: Long): Screen {
        var t = from
        var s = screen
        while (t <= to) { s = onFrame(t * ms); t += 16 }
        return s
    }

    @Test fun sequenzaSartBilanciata() {
        repeat(200) { seed ->
            val seq = SartEngine.sartSequence(rnd(seed))
            assertEquals(108, seq.size)
            for (d in 1..9) {
                val sizes = seq.filter { it.first == d }.map { it.second }
                assertEquals(12, sizes.size)
                // Ogni taglia 2 o 3 volte, esattamente due taglie a 3.
                val counts = (0..4).map { s -> sizes.count { it == s } }
                assertTrue(counts.toString(), counts.all { it in 2..3 } && counts.count { it == 3 } == 2)
            }
        }
    }

    @Test fun domandeDelSart() {
        repeat(500) { seed ->
            val p = SartEngine.probePositions(rnd(seed))
            assertEquals(3, p.size)
            assertTrue(p.toString(), p[0] >= 15 && p[2] <= 108 && p[1] - p[0] >= 25 && p[2] - p[1] >= 25)
        }
        // Estremi del generatore: 0 → il più presto possibile, ~1 → il più tardi.
        assertEquals(listOf(15, 40, 65), SartEngine.probePositions({ 0.0 }))
        assertEquals(listOf(58, 83, 108), SartEngine.probePositions({ 0.999999 }))
        // Fasce delle risposte: 20% in alto = domanda (niente), poi 4 fasce del 20%.
        assertNull(SartEngine.option(0.1f))
        assertEquals(0, SartEngine.option(0.25f))
        assertEquals(1, SartEngine.option(0.45f))
        assertEquals(2, SartEngine.option(0.61f))
        assertEquals(3, SartEngine.option(0.99f))
        assertNull(SartEngine.option(1.2f))
    }

    @Test fun sequenza2BackConBersagliERichiami() {
        repeat(300) { seed ->
            val l = NbackEngine.nbackSequence(rnd(seed))
            assertEquals(30, l.size)
            assertTrue(l.all { it in NbackEngine.CONSONANTS })
            val targets = (2 until l.size).count { l[it] == l[it - 2] }
            assertTrue((0 until l.size - 1).none { l[it] == l[it + 1] && it + 2 < l.size && l[it + 2] == l[it] })
            val lures = (1 until l.size).count { l[it] == l[it - 1] && (it < 2 || l[it] != l[it - 2]) }
            assertEquals(10, targets)
            assertEquals(2, lures)
        }
    }

    /** SART con sequenza fissa: 1,3,5 e domanda dopo la prova 2. */
    private fun sart() = SartEngine({ 0.5 }, listOf(1 to 0, 3 to 4, 5 to 2), listOf(2)).also { it.begin(0) }

    @Test fun sartTempiTocchiEDomanda() {
        val e = sart()
        assertEquals(Screen.Blank, e.frames(0, 496))
        // Prima cifra al fotogramma delle 512 (dopo 500 ms vuoti), 250 ms poi maschera.
        assertEquals(Screen.Digit(1, 48), e.onFrame(512 * ms))
        assertEquals(Screen.Mask, e.frames(528, 768))
        assertTrue(e.onTouchDown(512 * ms + 340 * ms, 0.5f))
        assertTrue(e.onTouchDown(512 * ms + 600 * ms, 0.5f)) // secondo tocco: ignorato
        // Seconda prova a 512 + 1150 = 1662 → primo fotogramma 1664.
        e.frames(784, 1648)
        assertEquals(Screen.Digit(3, 120), e.onFrame(1664 * ms))
        // Tocco consegnato ora ma avvenuto prima dell'inizio della prova 2: conta per la 1, che ha già risposta → niente.
        assertTrue(e.onTouchDown(1660 * ms, 0.5f))
        assertTrue(e.onTouchDown(1664 * ms + 410 * ms, 0.5f)) // errore sul 3
        // Fine della prova 2 (1664 + 1150 = 2814): domanda.
        e.frames(1680, 2800)
        assertEquals(Screen.Probe, e.onFrame(2816 * ms))
        assertTrue(e.onTouchDown(3500 * ms, 0.1f)) // sulla domanda: nessuna risposta
        assertEquals(Screen.Probe, e.onFrame(3504 * ms))
        e.onTouchDown(4000 * ms, 0.65f) // "vuota"
        assertEquals(Screen.Blank, e.onFrame(4016 * ms))
        // 500 ms vuoti, poi la prova 3 (nessun tocco = omissione), poi fine.
        assertEquals(Screen.Digit(5, 94), e.frames(4032, 4512))
        e.frames(4528, 4512 + 1150 + 32)
        assertTrue(e.done)
        assertFalse(e.tap[2])
        assertEquals(340.0, e.rtMs[0], 1e-9)
        assertEquals(410.0, e.rtMs[1], 1e-9)
        assertEquals(listOf(SartEngine.ProbeAnswer(2, "blank", 4000.0)), e.answers)
        val j = JSONObject(e.toJson("s1", "b1", 1_795_509_000, 60, 6, 4, listOf("evening")))
        assertEquals("b1", j.getString("battery"))
        val t = j.getJSONArray("trials")
        assertEquals(3, t.length())
        assertEquals(true, t.getJSONObject(1).getBoolean("tap"))
        assertTrue(t.getJSONObject(2).isNull("rt_ms"))
        assertEquals("blank", j.getJSONArray("probes").getJSONObject(0).getString("answer"))
        assertEquals(e.durationS(), j.getDouble("duration_s"), 1e-3)
    }

    /** Esiti: SART solo al tocco (verde giusto, rosso sul 3); 2-back al tocco e rosso a fine prova per il bersaglio mancato. */
    @Test fun feedbackSartE2Back() {
        val e = sart() // cifre 1, 3, 5
        e.frames(0, 512)
        assertNull(e.feedback)
        e.onTouchDown(512 * ms + 300 * ms, 0.5f) // tocco sull'1: giusto
        assertTrue(e.feedback!!.ok)
        assertEquals(812 * ms, e.feedback!!.atNs)
        val f1 = e.feedback
        e.frames(528, 2816) // 3 trattenuto fino alla domanda: nessun esito nuovo
        assertTrue(e.feedback === f1)
        e.onTouchDown(3500 * ms, 0.65f)
        e.frames(3516, 4000 + 1150 + 32) // cifra 5 senza tocco: nessun esito (cadrebbe sulla cifra dopo)
        assertTrue(e.feedback === f1)

        val s2 = sart()
        s2.frames(0, 1664)
        s2.onTouchDown(1664 * ms + 200 * ms, 0.5f) // tocco sul 3: sbagliato
        assertFalse(s2.feedback!!.ok)

        val n = NbackEngine({ 0.5 }, "BCBDDF".toList()).also { it.begin(0) }
        n.frames(0, 512 + 2 * 1800 - 16)
        assertNull(n.feedback) // non bersagli lasciati passare: nessun esito
        n.onFrame((512 + 2 * 1800) * ms)
        n.onTouchDown((512 + 2 * 1800 + 400) * ms, 0.5f) // bersaglio preso
        assertTrue(n.feedback!!.ok)
        n.frames(512 + 2 * 1800 + 16, 512 + 4 * 1800)
        n.onTouchDown((512 + 4 * 1800 + 400) * ms, 0.5f) // falso allarme sul richiamo 1-back
        assertFalse(n.feedback!!.ok)
        val m = NbackEngine({ 0.5 }, "BCBDDF".toList()).also { it.begin(0) }
        // Bersaglio B (prova 3, a 4112) lasciato passare: rosso 200 ms prima della fine della sua prova, non sulla 4.
        // Prova 4 prevista a 500 + 3·1800 = 5900 → avviso da 5700: primo fotogramma utile 5712.
        m.frames(0, 5696)
        assertNull(m.feedback)
        m.onFrame(5712 * ms)
        assertFalse(m.feedback!!.ok)
        assertEquals(5712 * ms, m.feedback!!.atNs)
        val avviso = m.feedback
        m.onFrame(5728 * ms)
        assertTrue(m.feedback === avviso) // un solo avviso per prova
        m.onTouchDown(5800 * ms, 0.5f) // tocco tardivo ma dentro la prova: conta ed è verde
        assertTrue(m.feedback!!.ok)
        assertTrue(m.tap[2])
    }

    /** Domanda: per 0,6 s dalla comparsa i tocchi (d'inerzia dal ritmo del SART) non sono risposte. */
    @Test fun domandaIgnoraITocchiDeiPrimi600ms() {
        val e = sart()
        e.frames(0, 2784)
        assertEquals(Screen.Probe, e.onFrame(2800 * ms)) // domanda dopo la prova 2, prevista a 500 + 2·1150
        e.onTouchDown(2800 * ms + 599 * ms, 0.45f)
        assertEquals(Screen.Probe, e.onFrame(3400 * ms))
        assertTrue(e.answers.isEmpty())
        e.onTouchDown(2800 * ms + 600 * ms, 0.45f) // "altrove"
        assertEquals(listOf("mind_wandering"), e.answers.map { it.answer })
        // Pausa sulla domanda: il blocco riparte dalla ripresa.
        val f = sart()
        f.frames(0, 2800)
        f.pause(3000 * ms); f.resume(10_000 * ms)
        f.onTouchDown(10_300 * ms, 0.65f)
        assertTrue(f.answers.isEmpty())
        f.onTouchDown(10_700 * ms, 0.65f)
        assertEquals(listOf("blank"), f.answers.map { it.answer })
    }

    @Test fun sartPausaRifaLaProva() {
        val e = sart()
        e.frames(0, 512)
        e.onTouchDown(700 * ms, 0.5f)
        e.pause(800 * ms)
        assertTrue(e.paused)
        e.resume(10_800 * ms)
        // Prova 1 rifatta da capo dopo 500 ms: il tocco di prima non c'è più.
        assertEquals(Screen.Digit(1, 48), e.frames(10_800, 11_312))
        assertFalse(e.tap[0])
    }

    @Test fun duebackTocchiEDurata() {
        val e = NbackEngine({ 0.5 }, "BCBDDF".toList()).also { it.begin(0) }
        assertEquals(Screen.Letter('B'), e.frames(0, 512))
        assertEquals(Screen.Blank, e.frames(528, 1104))
        // Prova 3 (B, bersaglio) a 512 + 2·1800 = 4112 (fotogrammi ogni 16 ms da 512: ci cadono esatti).
        e.frames(1120, 4112)
        assertEquals(Screen.Letter('B'), e.screen)
        e.onTouchDown(4112 * ms + 650 * ms, 0.5f)
        // Prova 5 (D dopo D: richiamo 1-back, non bersaglio): falso allarme.
        e.frames(4128, 512 + 4 * 1800)
        assertEquals(Screen.Letter('D'), e.screen)
        e.onTouchDown((512 + 4 * 1800 + 500) * ms, 0.5f)
        e.frames(512 + 4 * 1800 + 16, 512 + 6 * 1800 + 32)
        assertTrue(e.done)
        assertEquals(listOf(false, false, true, false, false, false), (0..5).map { e.isTarget(it) })
        assertEquals(650.0, e.rtMs[2], 1e-9)
        assertTrue(e.tap[4])
        assertEquals(0.5 + 6 * 1.8, e.durationS(), 0.05)
        val j = JSONObject(e.toJson("n1", "b1", 1_795_509_000, 60, 6, 4, emptyList()))
        assertEquals(true, j.getJSONArray("trials").getJSONObject(2).getBoolean("target"))
    }

    /**
     * Batteria intera con un partecipante simulato: PVT a 300 ms, SART tocca tutto tranne il 3 a 350 ms, domande
     * risposte dopo 1,5 s, istruzioni lette 2 s, 2-back tocca i bersagli. Durata totale entro 5:15.
     */
    @Test fun batteriaInteraEntroCinqueMinutiEQuindici() {
        val b = BatteryEngine(rnd(7))
        b.begin(0)
        var t = 0L
        var stimAt = -1L
        var lastStage = -1
        var introAt = -1L
        var probeAt = -1L
        var lastTrialSeen = -1
        while (!b.done && t < 400_000) {
            val s = b.onFrame(t * ms)
            when (s) {
                is Screen.Counter -> { if (stimAt < 0) stimAt = t; if (t - stimAt >= 300) { b.onTouchDown(t * ms, 0.5f); stimAt = -1 } }
                is Screen.Intro -> { if (introAt < 0) introAt = t; if (t - introAt >= 2000) { b.onTouchDown(t * ms, 0.5f); introAt = -1 } }
                Screen.Probe -> { if (probeAt < 0) probeAt = t; if (t - probeAt >= 1500) { b.onTouchDown(t * ms, 0.3f); probeAt = -1 } }
                else -> {}
            }
            if (b.stage == 1 && s is Screen.Digit) {
                val i = b.sart.tMs.indexOfLast { it > 0 }
                if (i != lastTrialSeen && b.sart.sequence[i].first != SartEngine.NOGO) {
                    lastTrialSeen = i
                    b.onTouchDown((t + 350) * ms, 0.5f)
                }
            }
            if (b.stage == 2 && s is Screen.Letter) {
                val i = b.nback.tMs.indexOfLast { it > 0 }.coerceAtLeast(0)
                if (i != lastTrialSeen && b.nback.isTarget(i)) { lastTrialSeen = i; b.onTouchDown((t + 600) * ms, 0.5f) }
            }
            if (b.stage != lastStage) { lastStage = b.stage; lastTrialSeen = -1 }
            t += 16
        }
        assertTrue(b.done)
        val total = (b.endNs - b.startNs) / 1e9
        println("batteria simulata: %.1f s (SART da %.1f s, 2-back da %.1f s)".format(total, b.startsNs[1] / 1e9, b.startsNs[2] / 1e9))
        assertTrue("durata $total s", total <= 315.0)
        assertTrue(b.pvt.trials.size > 20)
        assertEquals(3, b.sart.answers.size)
        assertEquals(0, (0 until 108).count { b.sart.sequence[it].first == SartEngine.NOGO && b.sart.tap[it] })
        assertEquals(0, (0 until 108).count { b.sart.sequence[it].first != SartEngine.NOGO && !b.sart.tap[it] })
        assertEquals(10, (0 until 30).count { b.nback.tap[it] && b.nback.isTarget(it) })
        // Il PVT della batteria dura 120 s nominali e finisce alla fine del primo feedback oltre i 120 s.
        assertTrue(b.startsNs[1] / 1e9 in 120.0..126.0 + 2.1)
        val pj = JSONObject(b.pvt.toJson("p1", 1_795_509_000, 60, PvtEngine.BATTERY_S, 6, 4, emptyList(), battery = "b1"))
        assertEquals("b1", pj.getString("battery"))
        assertEquals(120.0, pj.getDouble("duration_s"), 0.0)
        // PVT da solo: niente campo battery (file come prima).
        assertFalse(JSONObject(b.pvt.toJson("p1", 1_795_509_000, 60, 180.0, 6, 4, emptyList())).has("battery"))
    }

    @Test fun istruzioniAspettanoIlTocco() {
        val b = BatteryEngine(rnd(3), pvtS = 5.0)
        b.begin(0)
        var t = 0L
        while (b.screen !is Screen.Intro) {
            val s = b.onFrame(t * ms)
            if (s is Screen.Counter) b.onTouchDown(t * ms + 250 * ms, 0.5f)
            t += 16
        }
        // Nessun tocco per 60 s: le istruzioni restano.
        val until = t + 60_000
        while (t < until) { b.onFrame(t * ms); t += 16 }
        assertEquals(1, b.stage)
        assertTrue(b.screen is Screen.Intro)
        // Pausa e ripresa: restano ancora.
        b.pause(t * ms); b.resume((t + 1000) * ms); t += 1000
        b.onFrame(t * ms); t += 16
        assertTrue(b.screen is Screen.Intro)
        // Tocco: il SART parte al fotogramma dopo.
        b.onTouchDown(t * ms, 0.5f)
        b.onFrame(t * ms)
        assertEquals(t * ms, b.startsNs[1])
        assertFalse(b.screen is Screen.Intro)
    }
}
