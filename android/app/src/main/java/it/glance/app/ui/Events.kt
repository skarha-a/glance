package it.glance.app.ui

import it.glance.app.tr
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.Emotion
import it.glance.app.GlEvent
import it.glance.app.GlanceState
import it.glance.app.Wheel
import it.glance.app.addEvent
import it.glance.app.deleteEvent
import it.glance.app.ui.theme.GlColors
import it.glance.app.ui.theme.GlTheme
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

private val eventDay get() = DateTimeFormatter.ofPattern("EEE d MMM", it.glance.app.L.locale)

/** Colore di un'emozione: quello della sua emozione di base, sempre dal tema. */
fun GlColors.emotion(path: String?): Color = when (path?.substringBefore('/')) {
    "happy" -> fat // giallo
    "sad" -> calories // blu
    "disgusted" -> carbs // verde
    "angry" -> protein // rosso
    "fearful" -> alcohol // viola
    "bad" -> secondary // ciano
    "surprised" -> expenditure // arancione
    else -> textMuted
}

/**
 * Nuovo evento, nelle righe della barra. Dal basso: testo con ✓, giorno, emozioni di base.
 * Ogni emozione è un riquadro con − a sinistra e + a destra: la barra dentro il riquadro si
 * riempie (0–10). Toccando il nome si aprono sopra le sue emozioni più precise, ognuna con il
 * suo −/+. Tutte quelle sopra 0 entrano nell'evento, ognuna con la sua intensità.
 */
@Composable
fun EventRows(state: GlanceState, initialDate: LocalDate = LocalDate.now(), onDone: () -> Unit) {
    val colors = GlTheme.colors
    val scope = rememberCoroutineScope()
    // Quello che si sta scrivendo sopravvive a rotazione e cambio di tema (l'activity si ricrea).
    var text by rememberSaveable { mutableStateOf("") }
    var note by rememberSaveable { mutableStateOf("") }
    var noteOpen by rememberSaveable { mutableStateOf(false) }
    var date by rememberSaveable { mutableStateOf(initialDate) }
    val levels = rememberSaveable(
        saver = listSaver<SnapshotStateMap<String, Int>, Any>(
            save = { m -> m.flatMap { listOf(it.key, it.value) } },
            restore = { l -> mutableStateMapOf<String, Int>().apply { l.chunked(2).forEach { put(it[0] as String, it[1] as Int) } } },
        ),
    ) { mutableStateMapOf() }
    var openCore by remember { mutableStateOf<Emotion?>(null) }
    var openSecond by remember { mutableStateOf<Emotion?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val chosen = levels.filterValues { it > 0 }
    val canSave = text.isNotBlank() && chosen.isNotEmpty() && !busy

    fun submit() {
        if (!canSave) {
            if (chosen.isEmpty() && text.isNotBlank()) error = tr("Dai un valore ad almeno un'emozione", "Give a value to at least one emotion")
            return
        }
        busy = true
        scope.launch {
            val e = state.addEvent(text, date, chosen.entries.sortedBy { it.key }.map { it.key to it.value }, note)
            busy = false
            if (e.isEmpty()) onDone() else error = e
        }
    }

    // Le righe delle emozioni scorrono se con la tastiera aperta non c'è spazio.
    val density = LocalDensity.current
    val ime = with(density) { WindowInsets.ime.getBottom(density).toDp() }
    val maxH = (LocalConfiguration.current.screenHeightDp.dp - ime - 240.dp).coerceAtLeast(140.dp)
    val growth = spring<IntSize>(dampingRatio = 0.85f, stiffness = 420f)
    Column(
        Modifier.fillMaxWidth().heightIn(max = maxH).verticalScroll(rememberScrollState(), reverseScrolling = true),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
    ) {
        // Terzo anello (sopra il secondo), poi secondo anello (sopra le emozioni di base).
        val core = openCore
        AnimatedContent(
            targetState = openSecond?.takeIf { it.children.isNotEmpty() && core?.children?.contains(it) == true },
            transitionSpec = {
                (fadeIn(tween(180, 60)) + expandVertically(growth)) togetherWith (fadeOut(tween(100)) + shrinkVertically(growth)) using
                    SizeTransform(clip = true)
            },
            label = "terzo",
        ) { sec ->
            if (sec != null && core != null) {
                EmotionTiles(sec.children, "${core.id}/${sec.id}", levels, null, colors.emotion(core.id)) {}
            }
        }
        AnimatedContent(
            targetState = core,
            transitionSpec = {
                (fadeIn(tween(180, 60)) + expandVertically(growth)) togetherWith (fadeOut(tween(100)) + shrinkVertically(growth)) using
                    SizeTransform(clip = true)
            },
            label = "secondo",
        ) { k ->
            if (k != null) {
                EmotionTiles(k.children, k.id, levels, openSecond, colors.emotion(k.id)) { em ->
                    openSecond = if (openSecond == em) null else em
                }
            }
        }
        EmotionTiles(Wheel.core, "", levels, openCore, null) { em ->
            openSecond = null
            openCore = if (openCore == em) null else em
        }
    }
    DateRow(date) { date = it }
    if (error != null) InfoField(tr("Non salvato", "Not saved"), error)
    // Commento a parole: si apre sopra la riga in fondo.
    AnimatedVisibility(
        noteOpen,
        enter = fadeIn(tween(180, 60)) + expandVertically(growth),
        exit = fadeOut(tween(100)) + shrinkVertically(growth),
    ) {
        NoteField(note) { note = it }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        TextFieldIn(text, { text = it; error = null }, "Cosa è successo?", Modifier.weight(1f)) { submit() }
        val on = noteOpen || note.isNotBlank()
        Box(
            Modifier.size(Bar.field - 8.dp).clip(CircleShape)
                .background(if (on) colors.primary.copy(alpha = 0.22f) else colors.surfaceHighest)
                .clickable { noteOpen = !noteOpen },
            contentAlignment = Alignment.Center,
        ) { Icon(GlIcons.Comment, contentDescription = tr("Commento", "Comment"), tint = if (on) colors.primary else colors.textMuted, modifier = Modifier.size(20.dp)) }
        CheckButton(enabled = canSave) { submit() }
    }
}

/** Commento libero su più righe (fino a 6, poi scorre). */
@Composable
private fun NoteField(value: String, onValue: (String) -> Unit) {
    val c = GlTheme.colors
    Box(
        Modifier.fillMaxWidth().heightIn(min = Bar.field, max = 160.dp).clip(RoundedCornerShape(16.dp))
            .background(c.surfaceHighest).padding(horizontal = 14.dp, vertical = 12.dp),
    ) {
        if (value.isEmpty()) Text(tr("Scrivi a parole cosa senti…", "Put into words what you feel…"), color = c.textMuted, fontSize = 15.sp)
        BasicTextField(
            value, onValue,
            textStyle = TextStyle(color = c.onSurface, fontSize = 15.sp),
            cursorBrush = SolidColor(c.primary),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            maxLines = 6,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** Riquadri delle emozioni su due colonne. [base] = percorso del genitore ("" per le emozioni di base). */
@Composable
private fun EmotionTiles(
    items: List<Emotion>,
    base: String,
    levels: MutableMap<String, Int>,
    open: Emotion?,
    color: Color?,
    onOpen: (Emotion) -> Unit,
) {
    val colors = GlTheme.colors
    Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        items.chunked(2).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { em ->
                    val path = if (base.isEmpty()) em.id else "$base/${em.id}"
                    val col = color ?: colors.emotion(em.id)
                    val inside = levels.any { (k, v) -> v > 0 && k.startsWith("$path/") }
                    EmotionTile(
                        em, levels[path] ?: 0, col, open == em, inside,
                        Modifier.weight(1f),
                        onOpen = if (em.children.isNotEmpty()) ({ onOpen(em) }) else null,
                    ) { v -> if (v == 0) levels.remove(path) else levels[path] = v }
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/**
 * Un'emozione: − a sinistra, + a destra, il nome al centro. La barra si riempie con una molla
 * (tenendo premuto −/+ il valore scorre). Il numero cambia scorrendo in su o in giù.
 * Bordo = aperta; pallino accanto al numero = ha emozioni più precise con un valore.
 */
@Composable
private fun EmotionTile(
    em: Emotion,
    value: Int,
    color: Color,
    isOpen: Boolean,
    childSet: Boolean,
    modifier: Modifier,
    onOpen: (() -> Unit)?,
    onChange: (Int) -> Unit,
) {
    val c = GlTheme.colors
    val shape = RoundedCornerShape(16.dp)
    val frac by animateFloatAsState(value / 10f, spring(dampingRatio = 0.7f, stiffness = Spring.StiffnessMediumLow), label = "riempimento")
    val current by rememberUpdatedState(value)
    Box(
        modifier.height(Bar.field).clip(shape)
            .background(c.surfaceHighest)
            .background(color.copy(alpha = 0.10f))
            .border(if (isOpen) 1.5.dp else 0.dp, if (isOpen) color else Color.Transparent, shape),
    ) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(frac).background(color.copy(alpha = 0.45f)))
        Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
            RepeatButton("−", value > 0) { onChange((current - 1).coerceAtLeast(0)) }
            Box(
                Modifier.weight(1f).fillMaxHeight()
                    .then(if (onOpen != null) Modifier.clickable(remember { MutableInteractionSource() }, indication = null, onClick = onOpen) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    val oneWord = ' ' !in em.name
                    BasicText(
                        em.name,
                        style = TextStyle(
                            color = c.onSurface, textAlign = TextAlign.Center, lineHeight = 14.sp,
                            fontWeight = if (value > 0 || isOpen) FontWeight.Bold else FontWeight.Normal,
                        ),
                        maxLines = if (oneWord) 1 else 2,
                        softWrap = !oneWord,
                        autoSize = TextAutoSize.StepBased(minFontSize = 9.sp, maxFontSize = 14.sp, stepSize = 0.5.sp),
                    )
                    if (value > 0 || childSet) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            AnimatedContent(
                                targetState = value,
                                transitionSpec = {
                                    val up = targetState > initialState
                                    (slideInVertically { if (up) it else -it } + fadeIn(tween(120))) togetherWith
                                        (slideOutVertically { if (up) -it else it } + fadeOut(tween(90)))
                                },
                                label = "numero",
                            ) { v ->
                                if (v > 0) Text("$v", color = c.onSurface, fontSize = 11.sp, fontWeight = FontWeight.Bold, lineHeight = 12.sp)
                            }
                            if (childSet) {
                                Spacer(Modifier.width(3.dp))
                                Box(Modifier.size(5.dp).clip(CircleShape).background(color))
                            }
                        }
                    }
                }
            }
            RepeatButton("+", value < 10) { onChange((current + 1).coerceAtMost(10)) }
        }
    }
}

/** − o +: un tocco = un passo; tenendo premuto ripete (dopo 0,38 s, ogni 90 ms), con vibrazione leggera. */
@Composable
private fun RepeatButton(label: String, enabled: Boolean, onStep: () -> Unit) {
    val c = GlTheme.colors
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val step by rememberUpdatedState(onStep)
    val on by rememberUpdatedState(enabled)
    Box(
        Modifier.width(40.dp).fillMaxHeight().pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                var job: Job? = null
                if (on) {
                    step()
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    job = scope.launch {
                        delay(380)
                        while (isActive && on) {
                            step()
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            delay(90)
                        }
                    }
                }
                waitForUpOrCancellation()
                job?.cancel()
            }
        },
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = if (enabled) c.onSurface else c.outline, fontSize = 20.sp, fontWeight = FontWeight.Bold)
    }
}

/** Un evento come riga-campo: pallino dell'emozione più intensa, testo, giorno ed emozioni sotto. */
@Composable
fun EventRow(e: GlEvent, highlighted: Boolean = false, onClick: () -> Unit) {
    val c = GlTheme.colors
    Field(Modifier.fillMaxWidth(), highlighted = highlighted, onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(10.dp).clip(CircleShape).background(c.emotion(e.main?.path)))
            Spacer(Modifier.width(12.dp))
            Column {
                Text(e.text, color = c.onSurface, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val emo = e.emotions.joinToString(" · ") { em ->
                    Wheel.chain(em.path).lastOrNull()?.name.orEmpty() + (em.intensity?.let { " $it" } ?: "")
                }.ifEmpty { null }
                val detail = listOfNotNull(e.date.format(eventDay) + (e.time?.let { " $it" } ?: ""), emo)
                Text(detail.joinToString(" · "), color = c.textMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Conferma dell'eliminazione: una riga con il ✓, al posto della finestra. */
@Composable
fun DeleteEventRows(state: GlanceState, e: GlEvent, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    if (error != null) InfoField(tr("Non eliminato", "Not deleted"), error)
    EventRow(e) {}
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        InfoField(tr("Eliminare questo evento?", "Delete this event?"), "Si elimina anche dagli altri dispositivi", Modifier.weight(1f))
        CheckButton {
            scope.launch {
                val r = state.deleteEvent(e)
                if (r.isEmpty()) onDone() else error = r
            }
        }
    }
}
