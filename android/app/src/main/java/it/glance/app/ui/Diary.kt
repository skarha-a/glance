package it.glance.app.ui

import it.glance.app.tr
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.EmotionEntry
import it.glance.app.GlEvent
import it.glance.app.GlanceState
import it.glance.app.Wheel
import it.glance.app.ui.theme.GlTheme
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

private val dayFmt get() = DateTimeFormatter.ofPattern("EEEE d MMMM", it.glance.app.L.locale)

/** Le voci del diario raggruppate per giorno (dentro la riga «Diario» della scheda Valori). */
@Composable
fun DiaryList(state: GlanceState, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val events = state.events
    Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        when {
                state.locked -> InfoField(tr("Vault bloccato", "Vault locked"), "Sblocca dal lucchetto nella barra", onClick = { onOpen("unlock") })
                events.isEmpty() -> InfoField(tr("Nessuna voce", "No entries"), "Aggiungi un evento con il + della barra")
                else -> events.groupBy { it.date }.forEach { (day, list) ->
                    val today = LocalDate.now()
                    val label = when (day) {
                        today -> tr("Oggi", "Today")
                        today.minusDays(1) -> tr("Ieri", "Yesterday")
                        else -> day.format(dayFmt).replaceFirstChar { it.uppercase() }
                    }
                    Text(label, color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(top = 8.dp, start = 4.dp))
                    list.forEach { e -> DiaryEntry(e) { onOpen("del:" + e.rel) } }
                }
            }
    }
}

@Composable
private fun DiaryEntry(e: GlEvent, onClick: () -> Unit) {
    val c = GlTheme.colors
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(c.surface).clickable(onClick = onClick)
            .padding(if (GlTheme.compact) 10.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(e.text, color = c.onSurface, fontSize = 16.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            if (e.time != null) Text(e.time, color = c.textMuted, fontSize = 12.sp)
        }
        e.emotions.chunked(2).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { em -> EmotionBar(em, Modifier.weight(1f)) }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        if (e.note.isNotBlank()) Text(e.note, color = c.onSurface, fontSize = 15.sp, lineHeight = 21.sp)
    }
}

/** Un'emozione della voce: nome (con il percorso se è un livello profondo) e intensità come riempimento. */
@Composable
private fun EmotionBar(em: EmotionEntry, modifier: Modifier) {
    val c = GlTheme.colors
    val col = c.emotion(em.path)
    val name = Wheel.chain(em.path).lastOrNull()?.name ?: em.path
    Box(modifier.height(30.dp).clip(RoundedCornerShape(10.dp)).background(col.copy(alpha = 0.12f))) {
        Box(Modifier.fillMaxHeight().fillMaxWidth((em.intensity ?: 0) / 10f).background(col.copy(alpha = 0.45f)))
        Row(Modifier.fillMaxSize().padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(name, color = c.onSurface, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (em.intensity != null) {
                Spacer(Modifier.width(6.dp))
                Text("${em.intensity}", color = c.onSurface, fontSize = 13.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}
