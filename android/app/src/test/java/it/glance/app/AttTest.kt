package it.glance.app

import it.glance.app.att.AttSettings
import it.glance.app.att.Breath
import it.glance.app.att.CalmSettings
import it.glance.app.att.Garmin
import it.glance.app.att.haptic
import it.glance.app.att.lungs
import it.glance.app.att.parseBreaths
import it.glance.app.att.parseStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AttTest {
    private val json = """{"sounds":7,"hold":20,"switch":5,"minutes":12,"volume":100,"always":["cani"],"never":[],"listen":"cuffie",
        "speakers":40,"intro":false,"vary":false,"boost":0,"voice":"it","spots":{"cani":[-80.0,0.0]}}"""

    @Test fun impostazioni_e_giro_di_una_categoria() {
        val s = AttSettings.parse(json)
        assertEquals(1, s.level)
        assertTrue(s.headphones)
        val never = s.cycle("cani")
        assertTrue("cani" in never.never && "cani" !in never.always)
        assertTrue(never.cycle("cani").let { it.never.isEmpty() && it.always.isEmpty() })
        // Quello che l'app non mostra (posti fissati) non si perde.
        assertTrue(s.copy(minutes = 6).toJson().contains("\"spots\":{\"cani\":[-80"))
    }

    @Test fun respiro() {
        val s = CalmSettings.parse("""{"exercise":"breath","minutes":10,"rate":60,"inhale":40,"tone":true,"vibrate":true,"words":true,"reminders":2,"background":"","volume":100,"voice":""}""")
        assertEquals(4.0, s.inSeconds, 1e-9)
        assertEquals(6.0, s.outSeconds, 1e-9)
        assertTrue(s.copy(rate = 55).toJson().contains("\"rate\":55"))
        val b = parseBreaths("[[2,4,6],[12,4,6]]")
        assertNull(lungs(b, 1.0))
        assertEquals(1.0, lungs(b, 6.0)!!.first, 1e-6)
        assertEquals(true, lungs(b, 13.0)!!.second)
        assertNull(lungs(b, 22.5))
        // La vibrazione dura quanto il respiro, a ogni ritmo; cresce continua inspirando, a colpi sempre più deboli espirando.
        for (b2 in listOf(Breath(2.0, 4.0, 6.0), Breath(0.0, 2.4, 3.6), Breath(0.0, 4.0, 9.33))) {
            val h = haptic(b2)
            assertEquals(((b2.inhale + b2.exhale) * 1000).toLong(), h.ms.sum())
            assertTrue(h.ms.size == h.level.size && h.ms.all { it > 0 } && h.level.all { it in 0..255 } && h.level.last() == 0)
            val at = h.ms.runningFold(0L) { a, x -> a + x }
            val turn = at.indexOf((b2.inhale * 1000).toLong())
            assertEquals(255, h.level[turn])
            assertEquals(0, h.level[turn - 1])
            val up = h.level.slice(4 until turn - 1)
            assertTrue(up.size > 10 && up.zipWithNext().all { (a, x) -> x >= a } && up.first() >= 30 && 0 !in up)
            val down = h.level.drop(turn + 2).filter { it > 0 }
            assertTrue(down.size > 5 && down.zipWithNext().all { (a, x) -> x < a })
        }
    }

    @Test fun stato() {
        assertNull(parseStatus("""{"on":false}"""))
        val s = parseStatus("""{"on":true,"preview":false,"done":false,"paused":true,"seconds":61.5,"total":720,"phase":"switching","target":1,
            "sounds":[{"id":"treno","name":"Treno","kind":"","az":1,"el":2},{"id":"cani","name":"Cani","kind":"Beagle","az":1,"el":2}],"error":null}""")!!
        assertEquals("Beagle", s.sounds[s.target!!].kind)
        assertNull(s.error)
    }

    /** I messaggi devono essere quelli che Gadgetbridge manda e capisce (CommunicatorV2.java). */
    @Test fun messaggi_del_bracciale() {
        assertEquals("00000200000000000000" + "0C00" + "00", Garmin.hex(Garmin.open(Garmin.HRV)))
        assertEquals("00020200000000000000" + "0600" + "07", Garmin.hex(Garmin.close(Garmin.HR, 7)))
        val ok = Garmin.bytes("000102000000000000000C00008500")!!
        assertEquals(0x85, Garmin.opened(ok, Garmin.HRV)!!.handle)
        assertNull(Garmin.opened(ok, Garmin.HR))
        val no = Garmin.opened(Garmin.bytes("000102000000000000000C0001")!!, Garmin.HRV)!!
        assertTrue(no.status == 1 && no.handle == null)
        assertTrue(Garmin.closed(Garmin.bytes("000302000000000000000C008500")!!, Garmin.HRV, 0x85))
        assertTrue(!Garmin.closed(Garmin.bytes("000302000000000000000C008400")!!, Garmin.HRV, 0x85) && !Garmin.closed(ok, Garmin.HRV, 0x85))
        assertEquals(913.0, Garmin.interval(Garmin.bytes("85910300000000")!!)!!, 0.0)
        assertEquals(61.0, Garmin.rate(Garmin.bytes("06033D34FFFF")!!)!!, 0.0)
        assertNull(Garmin.interval(byteArrayOf(5)))
        assertNull(Garmin.bytes("0G"))
        assertNull(Garmin.bytes(null))
    }

    @Test fun cuore_nello_stato() {
        val s = parseStatus("""{"on":true,"exercise":"breath","preview":false,"done":false,"paused":false,"seconds":61.5,"total":600,"phase":"","target":null,
            "sounds":[],"error":null,"breaths":3,"heart":{"bpm":64.2,"wave":null,"sync":null,"beats":[[60.1,63.5],[61.0,64.9]]}}""")!!
        assertEquals(3, s.breaths)
        assertEquals(64.2, s.heart!!.bpm!!, 0.0)
        assertNull(s.heart!!.wave)
        assertEquals(2, s.heart!!.beats.size)
    }
}
