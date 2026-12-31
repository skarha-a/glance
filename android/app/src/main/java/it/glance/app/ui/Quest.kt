package it.glance.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import it.glance.app.GlanceState
import it.glance.app.L
import it.glance.app.Quest
import it.glance.app.QuestLine
import it.glance.app.QuestStep
import it.glance.app.parseQuestDay
import it.glance.app.progress
import it.glance.app.questWeight
import it.glance.app.tr
import it.glance.app.ui.theme.GlTheme
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

private val dayText = DateTimeFormatter.ofPattern("dd/MM/yyyy")

/** Prima scheda: l'obiettivo principale. In alto a che punto si è e la prossima fermata, poi le colonne (gli anni) e la linea di quella scelta. */
@Composable
fun QuestPage(state: GlanceState, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val q = state.quest
    // null = la colonna della prossima tappa.
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
    ) {
        Spacer(Modifier.height(4.dp))
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).clickable(enabled = q != null) { onOpen("quest:setup") }) {
            Text("Main Quest", color = c.textMuted, fontSize = 14.sp)
            Text(q?.name?.ifBlank { null } ?: tr("Il tuo obiettivo", "Your goal"), color = c.onBackground, fontSize = 28.sp, lineHeight = 32.sp, fontWeight = FontWeight.Bold)
        }
        when {
            state.locked -> InfoField(tr("Vault bloccato", "Vault locked"), tr("Tocca per inserire la password", "Tap to enter the password"), onClick = { onOpen("unlock") })
            state.questError != null -> InfoField(tr("Main Quest non letta", "Main Quest not read"), state.questError)
            q == null -> InfoField(if (state.loading || state.dataset == null) tr("Caricamento…", "Loading…") else tr("Nessun vault nella cartella", "No vault in the folder"))
            else -> {
                if (q.steps.isEmpty()) {
                    Text(
                        tr("Esami, capitoli, livelli: aggiungi le tappe. Tocca il titolo per dargli un nome.", "Exams, chapters, levels: add the steps. Tap the title to name it."),
                        color = c.textMuted, fontSize = 14.sp,
                    )
                } else {
                    Summary(q)
                    q.next?.let { n -> NextStop(q, n) { chosen = n.group } }
                    val lines = q.lines
                    val line = lines.firstOrNull { it.group == chosen } ?: lines.firstOrNull { it.next != null } ?: lines.first()
                    if (lines.size > 1) lines.chunked(3).forEach { row ->
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            row.forEach { l -> LineTile(l, l.group == line.group, Modifier.weight(1f)) { chosen = l.group } }
                            repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                    AnimatedContent(line.group, transitionSpec = { fadeIn(tween(180, 60)) togetherWith fadeOut(tween(100)) }, label = "linea") { g ->
                        lines.firstOrNull { it.group == g }?.let { l -> Metro(q, l, { ids -> state.editQuest { it.reordered(g, ids) } }) { onOpen("quest:" + it.id) } }
                    }
                    if (!GlTheme.compact) Text(tr("Tocca una fermata per aprirla · tieni premuto e trascina per cambiare l'ordine", "Tap a stop to open it · long-press and drag to reorder"), color = c.textMuted, fontSize = 12.sp, modifier = Modifier.padding(start = 4.dp))
                    chosen = chosen?.takeIf { g -> lines.any { it.group == g } }
                }
                val group = chosen ?: q.next?.group ?: q.steps.lastOrNull()?.group.orEmpty()
                Field(Modifier.fillMaxWidth(), highlighted = true, onClick = { onOpen("quest:new:$group") }) {
                    Text(tr("Nuova tappa", "New step"), color = c.onSurface, fontWeight = FontWeight.Bold, modifier = Modifier.align(Alignment.Center))
                }
            }
        }
        Spacer(Modifier.navigationBarsPadding().height(Bar.height + Bar.bottom + 24.dp))
    }
}

/** Barra dell'avanzamento: piena solo se è finita davvero. */
@Composable
private fun Progress(done: Double, total: Double, height: Dp, modifier: Modifier = Modifier) {
    val c = GlTheme.colors
    val k by animateFloatAsState(if (total > 0) (done / total).toFloat() else 0f, spring(dampingRatio = 1f, stiffness = 200f), label = "avanzamento")
    Box(modifier.fillMaxWidth().height(height).clip(CircleShape).background(c.surfaceHighest)) {
        Box(Modifier.fillMaxWidth(k.coerceIn(0f, 1f)).fillMaxHeight().clip(CircleShape).background(c.positive))
    }
}

@Composable
private fun Summary(q: Quest) {
    val c = GlTheme.colors
    val (done, total) = q.steps.progress()
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Progress(done, total, 10.dp, Modifier.weight(1f))
            Spacer(Modifier.width(12.dp))
            Text("${if (total > 0) Math.floor(done / total * 100).toInt() else 0}%", color = c.onBackground, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
        val steps = "${q.steps.count { it.done }}/${q.steps.size} " + tr("tappe", "steps")
        val facts = listOfNotNull(
            if (q.unit.isNotEmpty()) "${questWeight(done)}/${questWeight(total)} ${q.unit}" else null,
            steps,
            q.average?.let { tr("media ", "average ") + "%.1f".format(L.locale, it) },
        )
        Text(facts.joinToString(" · "), color = c.textMuted, fontSize = 14.sp)
    }
}

/** Quello che viene accanto al nome: voto, giorno previsto o peso. */
private fun side(q: Quest, s: QuestStep, today: LocalDate): String = when {
    s.done -> s.result
    s.date != null && s.date >= today -> when (val n = ChronoUnit.DAYS.between(today, s.date)) {
        0L -> tr("oggi", "today")
        1L -> tr("domani", "tomorrow")
        else -> tr("fra $n giorni", "in $n days")
    }
    q.unit.isEmpty() -> ""
    else -> "${questWeight(s.weight)} ${q.unit}"
}

@Composable
private fun NextStop(q: Quest, s: QuestStep, onClick: () -> Unit) {
    val c = GlTheme.colors
    val shape = RoundedCornerShape(24.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.warning.copy(alpha = 0.14f)).border(1.5.dp, c.warning, shape)
            .clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = if (GlTheme.compact) 10.dp else 14.dp),
    ) {
        Text(tr("Prossima fermata", "Next stop"), color = c.textMuted, fontSize = 13.sp)
        Text(s.name, color = c.onSurface, fontSize = 20.sp, lineHeight = 24.sp, fontWeight = FontWeight.Bold)
        Text(listOf(s.group, side(q, s, LocalDate.now())).filter { it.isNotEmpty() }.joinToString(" · "), color = c.textMuted, fontSize = 13.sp)
    }
}

/** Una colonna (un anno): nome, quanto è fatta. */
@Composable
private fun LineTile(l: QuestLine, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = GlTheme.colors
    val shape = RoundedCornerShape(16.dp)
    val (done, total) = l.steps.progress()
    Column(
        modifier.clip(shape).background(if (selected) c.primary.copy(alpha = 0.22f) else c.surface)
            .then(if (selected) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
            .clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = if (GlTheme.compact) 8.dp else 10.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(l.group.ifEmpty { tr("Tappe", "Steps") }, color = c.onSurface, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text("${questWeight(done)}/${questWeight(total)}", color = c.textMuted, fontSize = 12.sp, maxLines = 1)
        Progress(done, total, 4.dp)
    }
}

/**
 * La linea della metro: una riga lunga dall'alto in basso, e da ogni fermata un rametto col pallino e il nome. Verde fin dove
 * si è arrivati, gialla verso la prossima, poi spenta. Le fermate da fare si riordinano tenendole premute e trascinando.
 */
@Composable
private fun Metro(q: Quest, line: QuestLine, onOrder: (List<String>) -> Unit, onStep: (QuestStep) -> Unit) {
    val c = GlTheme.colors
    val haptic = LocalHapticFeedback.current
    val today = LocalDate.now()
    val rowH = if (GlTheme.compact) 46.dp else 56.dp
    val rowPx = with(LocalDensity.current) { rowH.toPx() }
    val done = line.steps.filter { it.done }
    // L'ordine mentre si trascina; ogni volta che la quest cambia si riparte da quello salvato.
    var todo by remember(line) { mutableStateOf(line.steps.filterNot { it.done }) }
    var held by remember(line) { mutableStateOf<String?>(null) }
    var shift by remember(line) { mutableFloatStateOf(0f) }
    val order by rememberUpdatedState(onOrder)
    val all = done + todo
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).padding(horizontal = 14.dp, vertical = 8.dp)) {
        all.forEachIndexed { k, s ->
            key(s.id) {
                val color = if (k < done.size) c.positive else if (k == done.size) c.warning else c.outlineStrong
                // Il tratto dopo la fermata è già quello verso la successiva.
                val after = if (k + 1 < done.size) c.positive else if (k + 1 == done.size) c.warning else c.outlineStrong
                val mine = held == s.id
                val drag = if (s.done) Modifier else Modifier.pointerInput(s.id, line) {
                    detectDragGesturesAfterLongPress(
                        onDragStart = { held = s.id; shift = 0f; haptic.performHapticFeedback(HapticFeedbackType.LongPress) },
                        onDragCancel = { held = null; todo = line.steps.filterNot { it.done } },
                        onDragEnd = {
                            held = null
                            if (todo != line.steps.filterNot { it.done }) order(todo.map { it.id })
                        },
                    ) { change, d ->
                        change.consume()
                        shift += d.y
                        val i = todo.indexOfFirst { it.id == s.id }
                        val to = if (shift > rowPx / 2) i + 1 else if (shift < -rowPx / 2) i - 1 else i
                        if (to != i && to in todo.indices) {
                            todo = todo.toMutableList().apply { add(to, removeAt(i)) }
                            shift -= (to - i) * rowPx
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        }
                    }
                }
                Box(
                    Modifier.fillMaxWidth().height(rowH).zIndex(if (mine) 1f else 0f).drawBehind {
                        val x = 8.dp.toPx()
                        val w = 6.dp.toPx()
                        if (k > 0) drawLine(color, Offset(x, 0f), Offset(x, size.height / 2), w)
                        if (k < all.lastIndex) drawLine(after, Offset(x, size.height / 2), Offset(x, size.height), w)
                        drawCircle(color, w / 2, Offset(x, size.height / 2))
                    },
                ) {
                    Row(
                        Modifier.fillMaxSize().graphicsLayer { if (mine) { translationY = shift; scaleX = 1.02f; scaleY = 1.02f } }
                            .clip(RoundedCornerShape(14.dp)).then(if (mine) Modifier.background(c.surfaceHighest) else Modifier)
                            .then(drag).clickable { onStep(s) }
                            .drawBehind {
                                val y = size.height / 2
                                val dot = Offset(34.dp.toPx(), y)
                                drawLine(color, Offset(8.dp.toPx(), y), dot, 3.dp.toPx(), StrokeCap.Round)
                                if (s.done) drawCircle(color, 7.dp.toPx(), dot) else {
                                    drawCircle(if (mine) c.surfaceHighest else c.surface, 7.dp.toPx(), dot)
                                    drawCircle(color, 7.dp.toPx(), dot, style = androidx.compose.ui.graphics.drawscope.Stroke(2.5.dp.toPx()))
                                    if (k == done.size) drawCircle(color, 3.dp.toPx(), dot)
                                }
                            }
                            .padding(start = 52.dp, end = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val current = k == done.size
                        Text(
                            s.name, color = if (s.done) c.textMuted else c.onSurface, fontSize = if (current) 16.sp else 15.sp, lineHeight = 18.sp,
                            fontWeight = if (current) FontWeight.Bold else FontWeight.Normal, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                        )
                        val t = side(q, s, today)
                        if (t.isNotEmpty()) Text(t, color = if (s.done) c.onSurface else c.textMuted, fontSize = 13.sp, fontWeight = if (s.done) FontWeight.Bold else FontWeight.Normal, maxLines = 1, modifier = Modifier.padding(start = 10.dp))
                    }
                }
            }
        }
    }
}

/** Righe della barra per la Main Quest: "quest:setup" = nome e unità, "quest:new:<colonna>", "quest:<id>" = una tappa. */
@Composable
fun QuestRows(state: GlanceState, key: String, onDone: () -> Unit) {
    val q = state.quest ?: return
    if (key == "quest:setup") {
        var name by remember { mutableStateOf(q.name) }
        var unit by remember { mutableStateOf(q.unit) }
        val save = { state.editQuest { it.copy(name = name.trim().take(100), unit = unit.trim().take(12)) }; onDone() }
        TextFieldIn(unit, { unit = it }, tr("Unità dei pesi (es. CFU, km, pagine)", "Unit of the weights (e.g. credits, km)"), Modifier.fillMaxWidth(), KeyboardOptions(imeAction = ImeAction.Done)) { save() }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            TextFieldIn(name, { name = it }, tr("Nome della tua quest", "Name of your quest"), Modifier.weight(1f)) { save() }
            CheckButton { save() }
        }
        return
    }
    val old = remember(key) { q.steps.firstOrNull { "quest:" + it.id == key } }
    if (old == null && !key.startsWith("quest:new:")) return
    StepRows(state, old, key.removePrefix("quest:new:"), onDone)
}

@Composable
private fun StepRows(state: GlanceState, old: QuestStep?, newGroup: String, onDone: () -> Unit) {
    var name by remember { mutableStateOf(old?.name.orEmpty()) }
    var group by remember { mutableStateOf(old?.group ?: newGroup) }
    var weight by remember { mutableStateOf(old?.weight?.let { if (it == Math.rint(it)) "%.0f".format(it) else it.toString() } ?: "") }
    var date by remember { mutableStateOf(old?.date?.format(dayText).orEmpty()) }
    var result by remember { mutableStateOf(old?.result.orEmpty()) }
    var done by remember { mutableStateOf(old?.done == true) }
    var error by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf(false) }
    fun save() {
        val w = if (weight.isBlank()) 1.0 else weight.trim().replace(',', '.').toDoubleOrNull()?.takeIf { it in 0.0..1e6 }
        val d = parseQuestDay(date)
        error = when {
            name.isBlank() -> tr("Serve un nome", "A name is needed")
            w == null -> tr("Peso non valido", "Invalid weight")
            date.isNotBlank() && d == null -> tr("Data non valida: 28/07/2027", "Invalid date: 28/07/2027")
            done && d != null && d > LocalDate.now() -> tr("È fatta, ma la data deve ancora venire", "It is done, but the date is in the future")
            else -> null
        }
        if (error != null || w == null) return
        val s = QuestStep(old?.id.orEmpty(), name.trim().take(100), group.trim().take(40), w, done, d, result.trim().take(20))
        state.editQuest { it.with(s) }
        onDone()
    }
    if (old != null) {
        if (deleting) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            InfoField(tr("Eliminare «${old.name}»?", "Delete «${old.name}»?"), modifier = Modifier.weight(1f), onClick = { deleting = false })
            CheckButton { state.editQuest { it.without(old.id) }; onDone() }
        } else InfoField(tr("Elimina la tappa", "Delete step"), onClick = { deleting = true })
    }
    val number = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextFieldIn(group, { group = it }, tr("Colonna (es. 1° anno)", "Column (e.g. Year 1)"), Modifier.weight(2f)) { save() }
        TextFieldIn(weight, { weight = it }, state.quest?.unit?.ifEmpty { null } ?: tr("Peso", "Weight"), Modifier.weight(1f), number) { save() }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextFieldIn(date, { date = it }, tr("Data: 28/07/2027", "Date: 28/07/2027"), Modifier.weight(2f), KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done)) { save() }
        TextFieldIn(result, { result = it }, tr("Voto", "Result"), Modifier.weight(1f)) { save() }
    }
    ToggleField(tr("Fatta", "Done"), done) {
        done = !done
        // Senza data, o con quella prevista ancora da venire, è stata fatta oggi.
        if (done && parseQuestDay(date).let { it == null || it > LocalDate.now() }) date = LocalDate.now().format(dayText)
    }
    error?.let { InfoField(tr("Non salvata", "Not saved"), it) }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        TextFieldIn(name, { name = it }, tr("Nome della tappa", "Name of the step"), Modifier.weight(1f)) { save() }
        CheckButton(enabled = name.isNotBlank()) { save() }
    }
}
