package it.glance.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

class QuestTest {
    private fun step(id: String, group: String, done: Boolean = false, date: String? = null, result: String = "", weight: Double = 1.0) =
        QuestStep(id, "Tappa $id", group, weight, done, date?.let(LocalDate::parse), result)

    private val q = Quest(5, "Giro", "km", listOf(
        step("t1", "A", true, "2025-03-01", "28", 10.0), step("t2", "A", true, "2024-01-01", "30L", 5.0),
        step("t3", "B"), step("t4", "B", true, "2026-01-01", "ok"), step("t5", "B"), step("t6", "C"), step("t7", "B"),
    ))

    @Test fun linee_e_prossima() {
        assertEquals(listOf("t2", "t1"), q.lines[0].steps.map { it.id })
        assertEquals(listOf("t4", "t3", "t5", "t7"), q.lines[1].steps.map { it.id })
        assertEquals("t3", q.next?.id)
        assertEquals(430.0 / 15, q.average!!, 1e-9)
        assertEquals(16.0 to 20.0, q.steps.progress())
    }

    @Test fun riordinare_tocca_solo_quelle_da_fare_della_colonna() {
        val r = q.reordered("B", listOf("t7", "t3", "t5"))
        assertEquals(listOf("t1", "t2", "t7", "t4", "t3", "t6", "t5"), r.steps.map { it.id })
        // Una tappa arrivata intanto da un altro dispositivo non si perde.
        assertEquals(q.steps.map { it.id }.toSet(), q.reordered("B", listOf("t5")).steps.map { it.id }.toSet())
    }

    @Test fun aggiungere_cambiare_togliere() {
        assertEquals("t8", q.with(step("", "A")).steps.last().id)
        assertEquals("x", q.with(q.steps[2].copy(name = "x")).steps[2].name)
        assertEquals(6, q.without("t3").steps.size)
        assertEquals("t1", Quest().with(step("", "")).steps.single().id)
    }

    @Test fun andata_e_ritorno() {
        assertEquals(q, parseQuest(q.toJson()).getOrThrow())
        assertNull(parseQuest("").getOrThrow())
        assertTrue(parseQuest("""{"error":"rotto"}""").isFailure)
        // Un file scritto dal PC, con i campi vuoti assenti.
        val s = parseQuest("""{"format":1,"updated":1,"name":"x","unit":"","steps":[{"id":"t1","name":"a","weight":2.0,"done":false}]}""").getOrThrow()!!.steps.single()
        assertEquals(QuestStep("t1", "a", weight = 2.0), s)
    }

    @Test fun date() {
        val d = LocalDate.of(2027, 7, 28)
        listOf("28/07/2027", "28/7/2027", "28072027", "28.07.2027").forEach { assertEquals(it, d, parseQuestDay(it)) }
        listOf("", "31/02/2027", "28/07/27", "ciao", "2807202").forEach { assertNull(it, parseQuestDay(it)) }
    }
}
