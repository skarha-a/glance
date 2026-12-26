package it.glance.app

import it.glance.app.pvt.Band
import it.glance.app.pvt.PastSession
import it.glance.app.pvt.PvtEngine
import it.glance.app.pvt.PvtEngine.Screen
import it.glance.app.pvt.compare
import it.glance.app.pvt.SessionRow
import it.glance.app.pvt.on
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Logica del PVT-B: attese, inizio dello stimolo al fotogramma, classificazione dei tocchi, fine. */
class PvtEngineTest {
    private val ms = 1_000_000L

    /** Attesa sempre di 1500 ms (random = 0.5): il primo stimolo è a 1000 + 1500 ms. */
    private fun engine(durationS: Double = 180.0) = PvtEngine(durationS) { 0.5 }.also { it.begin(0) }

    /** Fotogrammi ogni 16 ms da [from] a [to] compresi; restituisce l'ultimo schermo. */
    private fun PvtEngine.frames(from: Long, to: Long): Screen {
        var t = from
        var s = screen
        while (t <= to) { s = onFrame(t * ms); t += 16 }
        return s
    }

    @Test fun stimoloAlPrimoFotogrammaDopoLAttesa() {
        val e = engine()
        assertEquals(Screen.Blank, e.frames(0, 2496))
        // 2496 < 2500: niente ancora; il fotogramma delle 2512 è il primo con il contatore.
        assertEquals(Screen.Counter(0), e.onFrame(2512 * ms))
        assertEquals(Screen.Counter(32), e.onFrame(2544 * ms))
        // Tocco a 2512 + 287,5 ms: TR misurato dal fotogramma, non dall'istante pianificato.
        assertTrue(e.onTouchDown(2512 * ms + 287_500_000))
        val t = e.trials.single()
        assertEquals("valid", t.kind)
        assertEquals(287.5, t.rtMs!!, 1e-9)
        assertEquals(1512.0, t.isiMs, 1e-9) // dalla fine del feedback al fotogramma
        assertEquals(2512.0, t.tMs, 1e-9)
        assertEquals(Screen.Result(287), e.screen)
    }

    @Test fun toccoNellAttesaEFalsaPartenza() {
        val e = engine()
        e.frames(0, 1200)
        assertTrue(e.onTouchDown(1300 * ms))
        assertEquals(Screen.TooEarly, e.screen)
        val t = e.trials.single()
        assertEquals("false", t.kind)
        assertNull(t.rtMs)
        assertEquals(1500.0, t.isiMs, 1e-9)
        // Durante il feedback i tocchi si ignorano; dopo 1 s riparte un'attesa nuova.
        assertFalse(e.onTouchDown(1800 * ms))
        assertEquals(1, e.trials.size)
        assertEquals(Screen.Blank, e.onFrame(2400 * ms))
        assertEquals(Screen.Counter(0), e.onFrame(3800 * ms))
    }

    @Test fun sottoICentoMillisecondiEFalsaPartenzaConTR() {
        val e = engine()
        e.frames(0, 2512)
        e.onTouchDown(2512 * ms + 80 * ms)
        assertEquals("false", e.trials.single().kind)
        assertEquals(80.0, e.trials.single().rtMs!!, 1e-9)
        assertEquals(Screen.TooEarly, e.screen)
    }

    @Test fun toccoArrivatoDopoMaAvvenutoPrimaDelloStimolo() {
        val e = engine()
        e.frames(0, 2512)
        // L'evento è consegnato quando il contatore è già disegnato, ma il dito era giù prima.
        e.onTouchDown(2505 * ms)
        assertEquals("false", e.trials.single().kind)
        assertNull(e.trials.single().rtMs)
    }

    @Test fun nessunaRispostaEntro30SecondiETimeout() {
        val e = engine()
        e.frames(0, 2512)
        e.frames(2528, 2512 + 29_990)
        assertTrue(e.trials.isEmpty())
        e.onFrame((2512 + 30_000) * ms)
        assertEquals("timeout", e.trials.single().kind)
        assertEquals(30_000.0, e.trials.single().rtMs!!, 1e-9)
        assertEquals(Screen.Result(30_000), e.screen)
    }

    @Test fun finisceAllaFineDelFeedbackOltreLaDurata() {
        val e = engine(durationS = 5.0)
        e.frames(0, 2512)
        e.onTouchDown(2812 * ms) // feedback fino a 3812 < 5000: un'altra prova
        e.frames(2828, 6312)
        assertTrue(e.screen is Screen.Counter)
        e.onTouchDown(6612 * ms) // feedback fino a 7612 ≥ 5000: fine
        assertFalse(e.done)
        e.onFrame(7620 * ms)
        assertTrue(e.done)
        assertEquals(listOf(1, 2), e.trials.map { it.n })
    }

    @Test fun pausaScartaLaProvaESpostaLaFine() {
        val e = engine(durationS = 5.0)
        e.frames(0, 2512)
        e.pause(2600 * ms)
        assertFalse(e.onTouchDown(2700 * ms))
        e.resume(12_600 * ms) // 10 s di pausa: la fine passa a 15 s
        assertTrue(e.trials.isEmpty())
        assertEquals(Screen.Blank, e.onFrame(13_000 * ms))
        e.frames(13_016, 15_112)
        assertTrue(e.screen is Screen.Counter)
    }

    @Test fun jsonDellaSessione() {
        val e = engine()
        e.frames(0, 2512)
        e.onTouchDown(2512 * ms + 300 * ms)
        e.frames(3600, 4000)
        e.onTouchDown(4100 * ms)
        val j = e.toJson("abc123", 1_795_509_000, 60, 180.0, 6, 4, listOf("after_lunch"))
        assertEquals(
            "{\"format\":1,\"id\":\"abc123\",\"start\":1795509000,\"utc_offset_min\":60,\"duration_s\":180.000,\"kss\":6,\"fog\":4," +
                "\"context\":[\"after_lunch\"],\"trials\":[{\"n\":1,\"kind\":\"valid\",\"rt_ms\":300.000,\"isi_ms\":1512.000,\"t_ms\":2512.000}," +
                "{\"n\":2,\"kind\":\"false\",\"rt_ms\":null,\"isi_ms\":1500.000,\"t_ms\":4100.000}]}",
            j,
        )
    }

    @Test fun fasceEConfronto() {
        assertEquals(Band.MORNING, Band.of(11))
        assertEquals(Band.MIDDAY, Band.of(12))
        assertEquals(Band.AFTERNOON, Band.of(15))
        assertEquals(Band.EVENING, Band.of(18))
        val past = listOf(
            PastSession("a", 15, 180.0, 300.0, 2, 90.0),
            PastSession("b", 16, 180.0, 320.0, 4, 80.0),
            PastSession("c", 9, 180.0, 250.0, 0, 100.0),
            PastSession("d", 17, 30.0, 900.0, 9, 10.0), // prova corta: non conta
            PastSession("now", 15, 180.0, 999.0, 9, 0.0), // la sessione appena fatta
        )
        assertNull(compare(past, 15, "now", 180.0))
        val c = compare(past + PastSession("e", 17, 180.0, 340.0, 6, 70.0), 15, "now", 180.0)!!
        assertEquals(3, c.n)
        assertEquals(320.0, c.rtMedianMs, 1e-9)
        assertEquals(4.0, c.lapses, 1e-9)
        assertEquals(80.0, c.scorePct, 1e-9)
    }

    @Test fun sessioniDiOggiConLOraLocaleDelFile() {
        // 1795509000 = 2026-11-24 08:30 UTC → 09:30 con offset +60; "y" è il 23 alle 22:50 locali.
        fun row(id: String, start: Long, off: Int) = SessionRow("data/t/pvt/$id.glc", id, start, off, 180.0, 300.0, 2, 90.0)
        val rows = listOf(row("b", 1_795_520_000, 60), row("a", 1_795_509_000, 60), row("y", 1_795_470_600, 60))
        val oggi = rows.on(LocalDate.parse("2026-11-24"))
        assertEquals(listOf("a", "b"), oggi.map { it.id })
        assertEquals("09:30", oggi[0].time)
        assertEquals(listOf("y"), rows.on(LocalDate.parse("2026-11-23")).map { it.id })
        assertEquals(9, oggi[0].past().hour)
    }

    /** B-13: il JSON arrotonda i TR a 3 decimali; una falsa partenza a 99,9996 ms diventava "100.000"
     *  e un TR valido a 29999,9996 ms "30000.000": il nucleo (pvt.rs validate) rifiutava l'intera sessione. */
    @Test fun jsonNonCambiaLaClasseDelTocco() {
        // Regole di pvt.rs validate: false → TR < 100; valid → 100 ≤ TR < 30000; timeout → TR = 30000.
        for (dt in listOf(99_999_400L, 99_999_600L, 100_000_000L, 29_999_999_400L, 29_999_999_600L)) {
            val e = engine()
            e.frames(0, 2512)
            assertTrue(e.onTouchDown(2512 * ms + dt))
            val json = e.toJson("x", 1_800_000_000, 60, 180.0, 5, 5, emptyList())
            val m = Regex("\"kind\":\"(\\w+)\",\"rt_ms\":([0-9.]+)").find(json)!!
            val (kind, rt) = m.groupValues[1] to m.groupValues[2].toDouble()
            val ok = when (kind) {
                "false" -> rt < 100.0
                "valid" -> rt >= 100.0 && rt < 30_000.0
                "timeout" -> rt == 30_000.0
                else -> false
            }
            assertTrue("dt $dt ns: $kind con rt_ms $rt nel JSON, il nucleo rifiuterebbe la sessione", ok)
        }
    }

    @Test fun frasiDellaNebbia() {
        assertEquals("5 · nebbia moderata: studio ma lento", fogHint(5))
        assertTrue((0..10).map { fogHint(it) }.distinct().size == 11)
    }
}
