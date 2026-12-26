package it.glance.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.LocalDate
import java.util.TreeMap

class StatsTest {
    private fun d(s: String) = LocalDate.parse(s)

    @Test fun finestraEMedieSettimanali() {
        val m = TreeMap(mapOf(d("2026-11-09") to 1.0, d("2026-11-10") to 3.0, d("2026-11-16") to 10.0, d("2026-11-20") to 0.0))
        assertEquals(2, m.window(d("2026-11-10"), d("2026-11-16")).size)
        val w = m.window(d("2026-11-01"), d("2026-11-30")).weekly()
        assertEquals(listOf(d("2026-11-09") to 2.0, d("2026-11-16") to 5.0), w)
    }

    @Test fun normalizzazione() {
        val n = listOf(d("2026-11-01") to 10.0, d("2026-11-02") to 20.0, d("2026-11-03") to 15.0).normalized()
        assertEquals(listOf(0.0, 1.0, 0.5), n.map { it.second })
        assertEquals(0.5, listOf(d("2026-11-01") to 3.0).normalized()[0].second, 0.0)
    }

    @Test fun mediaMobile() {
        val p = (1..5).map { d("2026-11-0$it") to it.toDouble() }
        val r = p.rolling(1)
        assertEquals(listOf(1.5, 2.0, 3.0, 4.0, 4.5), r.map { it.second })
    }

    @Test fun puntoPiuVicino() {
        val p = listOf(d("2026-11-01") to 1.0, d("2026-11-08") to 2.0)
        assertEquals(2.0, p.nearest(d("2026-11-07"), 3)!!.second, 0.0)
        assertNull(p.nearest(d("2026-11-04"), 1))
    }

    @Test fun formati() {
        val ora = Metric("x", "x", "ora", "PC", 1, TreeMap())
        assertEquals("9:30", ora.format(9.5))
        val h = Metric("x", "x", "h", "PC", 1, TreeMap())
        assertEquals("45 min", h.format(0.75))
        assertEquals("2 h 30", h.format(2.5))
        val kcal = Metric("x", "x", "kcal", "A", 0, TreeMap())
        assertEquals("2.450 kcal", kcal.format(2450.0))
        val gym = Metric("x", "x", "sì/no", "A", 0, TreeMap())
        assertEquals("2 / 3 giorni", gym.summary(listOf(d("2026-11-01") to 1.0, d("2026-11-02") to 0.0, d("2026-11-03") to 1.0)))
    }

    @Test fun andamentoEFormatiPersonali() {
        val up = (1..8).map { d("2026-11-0$it") to it.toDouble() }
        assertEquals(1, up.trend())
        assertEquals(-1, up.map { it.first to -it.second }.trend())
        assertEquals(0, up.take(3).trend())
        assertEquals("7,0/10", Metric("x", "x", "/10", "P", 1, TreeMap()).format(7.0))
        assertEquals("40%", Metric("x", "x", "%", "P", 0, TreeMap()).format(40.0))
    }
}
