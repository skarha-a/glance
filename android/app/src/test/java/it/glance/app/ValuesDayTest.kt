package it.glance.app

import it.glance.app.ui.entryDay
import it.glance.app.ui.pickDay
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.LocalDate

/** D-02 / H-04: la scheda Valori segue "oggi" se l'utente non ha scelto un altro giorno. */
class ValuesDayTest {
    private val ieri = LocalDate.parse("2026-11-17")
    private val oggi = LocalDate.parse("2026-11-18")

    @Test fun senzaSceltaSegueOggiDopoMezzanotte() {
        // App aperta ieri senza toccare il giorno; si rientra oggi: il giorno è oggi, non ieri.
        val scelta: LocalDate? = null
        assertEquals(ieri, entryDay(scelta, ieri))
        assertEquals(oggi, entryDay(scelta, oggi))
    }

    @Test fun giornoSceltoResta() {
        val scelta = pickDay(LocalDate.parse("2026-11-10"), ieri)
        assertEquals(LocalDate.parse("2026-11-10"), entryDay(scelta, oggi))
    }

    @Test fun tornareSuOggiRiprendeASeguireOggi() {
        assertNull(pickDay(oggi, oggi))
    }
}
