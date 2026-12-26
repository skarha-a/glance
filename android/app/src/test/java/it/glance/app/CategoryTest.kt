package it.glance.app

import org.junit.Assert.assertEquals
import org.junit.Test

/** Categorie delle metriche personali: ordine di creazione, "Personali" in fondo, file vecchi senza `group`. */
class CategoryTest {
    private fun def(id: String, group: String = "") =
        CustomDef(id = id, name = id, kind = "scale", unit = "", decimals = 0, better = "lower", created = 1, group = group)

    @Test fun categorieInOrdinePersonaliInFondo() {
        val defs = listOf(def("a"), def("b", "Mattino"), def("c", "Sera"), def("d", "Mattino"), def("e", " "))
        val g = groupedByCategory(defs)
        assertEquals(listOf("Mattino", "Sera", "Personali"), g.map { it.first })
        assertEquals(listOf("b", "d"), g[0].second.map { it.id })
        assertEquals(listOf("a", "e"), g[2].second.map { it.id })
        assertEquals(listOf("Mattino", "Sera", "Personali", "Emozioni"), groupOrder(defs).take(4))
    }

    @Test fun senzaCategoriaRestaPersonali() {
        // Il JSON (org.json) non si prova qui: la compatibilità del file è nel test Rust di custom.rs.
        assertEquals("Personali", def("a").groupName)
        assertEquals("Sera", def("b", " Sera ").groupName)
    }

    @Test fun frasiDeiLivelli() {
        val scala = (1..10).map { if (it == 4) "" else "livello $it" }
        assertEquals("livello 1", levelPhrase("scale", scala, 1.0))
        assertEquals("livello 10", levelPhrase("scale", scala, 10.0))
        assertEquals(null, levelPhrase("scale", scala, 4.0)) // voce vuota = nessuna frase
        assertEquals(null, levelPhrase("scale", emptyList(), 5.0)) // senza levels: si usa l'hint
        assertEquals(null, levelPhrase("scale", scala, null))
        assertEquals("no", levelPhrase("yesno", listOf("no", "sì"), 0.0))
        assertEquals("sì", levelPhrase("yesno", listOf("no", "sì"), 1.0))
        assertEquals(null, levelPhrase("number", listOf("x"), 1.0))
        assertEquals(10, levelCount("scale"))
        assertEquals(2, levelCount("yesno"))
    }

    @Test fun varianteIngleseConRitornoAllItaliano() {
        assertEquals("Mental clarity", pick(true, "Chiarezza mentale", "Mental clarity"))
        assertEquals("Chiarezza mentale", pick(true, "Chiarezza mentale", " "))
        assertEquals("Chiarezza mentale", pick(false, "Chiarezza mentale", "Mental clarity"))
        val it = (1..10).map { "liv $it" }
        val en = listOf("lvl 1", "") // incompleta: le altre voci tornano all'italiano
        assertEquals("lvl 1", levelPhrase("scale", it, 1.0, en, en = true))
        assertEquals("liv 2", levelPhrase("scale", it, 2.0, en, en = true))
        assertEquals("liv 7", levelPhrase("scale", it, 7.0, en, en = true))
        assertEquals("liv 1", levelPhrase("scale", it, 1.0, en, en = false))
        assertEquals("yes", levelPhrase("yesno", listOf("no", "sì"), 1.0, listOf("", "yes"), en = true))
        assertEquals("no", levelPhrase("yesno", listOf("no", "sì"), 0.0, listOf("", "yes"), en = true))
    }
}
