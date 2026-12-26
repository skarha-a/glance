package it.glance.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.CustomDef
import androidx.compose.runtime.LaunchedEffect
import it.glance.app.DEFAULT_GROUP
import it.glance.app.levelCount
import it.glance.app.groupLabel
import it.glance.app.groupedByCategory
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import it.glance.app.tr
import it.glance.app.GlanceState
import it.glance.app.deleteMetric
import it.glance.app.deleteValue
import it.glance.app.newCustomId
import it.glance.app.saveMetric
import it.glance.app.saveValue
import it.glance.app.ui.theme.GlTheme
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

private val dayFmt get() = DateTimeFormatter.ofPattern("EEE d MMM", it.glance.app.L.locale)

/** Menu del pulsante +: Evento e Nuova metrica (i valori si inseriscono nella seconda scheda). */
@Composable
fun AddRows(onOpen: (String) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf("event" to tr("Evento", "Event"), "newmetric" to tr("Nuova metrica", "New metric"), "newchart" to tr("Nuovo grafico", "New chart")).forEach { (key, label) ->
            Field(Modifier.weight(1f), onClick = { onOpen(key) }) {
                BasicText(
                    label,
                    style = TextStyle(color = GlTheme.colors.onSurface),
                    maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = 15.sp, stepSize = 0.5.sp),
                    modifier = Modifier.align(Alignment.Center),
                )
            }
        }
    }
}

/** Giorno d'inserimento della scheda Valori: quello scelto, altrimenti oggi. */
internal fun entryDay(chosen: LocalDate?, today: LocalDate): LocalDate = chosen ?: today

/** Scelta del giorno: tornare su oggi significa di nuovo "segui oggi". */
internal fun pickDay(picked: LocalDate, today: LocalDate): LocalDate? = picked.takeIf { it != today }

private fun Double.plain(decimals: Int): String =
    if (this == Math.rint(this)) "%.0f".format(it.glance.app.L.locale, this) else "%.${decimals.coerceAtLeast(1)}f".format(it.glance.app.L.locale, this)

/**
 * Seconda scheda: i valori manuali. In alto il giorno d'inserimento (oggi di default); sotto,
 * una sezione per metrica con l'input adatto al tipo. Le metriche "del giorno prima"
 * salvano il valore sul giorno precedente e lo dicono.
 */
@Composable
fun ValuesPage(state: GlanceState, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val defs = state.dataset?.custom.orEmpty()
    // Giorno d'inserimento: null = oggi, che segue la data anche se l'app resta aperta oltre la
    // mezzanotte (D-02); un giorno scelto a mano resta quello finché non si torna su oggi.
    var chosen by rememberSaveable { mutableStateOf<LocalDate?>(null) }
    var today by remember { mutableStateOf(LocalDate.now()) }
    LifecycleResumeEffect(Unit) {
        today = LocalDate.now()
        onPauseOrDispose {}
    }
    val day = entryDay(chosen, today)
    var diaryOpen by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
    ) {
        Spacer(Modifier.height(12.dp))
        Text(tr("Valori", "Values"), color = c.onBackground, fontSize = 28.sp, fontWeight = FontWeight.Bold)
        if (!GlTheme.compact) Text(tr("Inserimento a mano · tieni premuto una metrica per le impostazioni", "Manual entry · long-press a metric for its settings"), color = c.textMuted, fontSize = 14.sp)
        Spacer(Modifier.height(4.dp))
        when {
            state.dataset == null -> InfoField(tr("Caricamento…", "Loading…"))
            state.locked -> InfoField(tr("Vault bloccato", "Vault locked"), "Sblocca dal lucchetto nella barra", onClick = { onOpen("unlock") })
            else -> {
                // Diario: una riga; toccandola si aprono le voci.
                Field(Modifier.fillMaxWidth(), highlighted = diaryOpen, onClick = { diaryOpen = !diaryOpen }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(GlIcons.Book, contentDescription = null, tint = if (diaryOpen) c.primary else c.textMuted, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(12.dp))
                        Text(tr("Diario", "Diary"), color = c.onSurface, fontSize = 15.sp, fontWeight = if (diaryOpen) FontWeight.Bold else FontWeight.Normal, modifier = Modifier.weight(1f))
                        Text("${state.events.size} " + tr("voci", "entries") + if (diaryOpen) "  ▴" else "  ▾", color = c.textMuted, fontSize = 13.sp)
                    }
                }
                AnimatedVisibility(
                    diaryOpen,
                    enter = fadeIn(tween(220, 80)) + expandVertically(spring(dampingRatio = 0.8f, stiffness = 300f), expandFrom = Alignment.Top),
                    exit = fadeOut(tween(120)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Top),
                ) { DiaryList(state, onOpen) }
                // Tempo al PC: quali app e siti contano come tempo positivo o negativo.
                val pc = state.dataset?.pcApps.orEmpty()
                if (pc.isNotEmpty()) Field(Modifier.fillMaxWidth(), onClick = { onOpen("pccats") }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(GlIcons.Monitor, contentDescription = null, tint = c.textMuted, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(12.dp))
                        Text(tr("Tempo al PC", "PC time"), color = c.onSurface, fontSize = 15.sp, modifier = Modifier.weight(1f))
                        Text(
                            "${pc.count { it.category == "good" }} ↑ · ${pc.count { it.category == "bad" }} ↓",
                            color = c.textMuted, fontSize = 13.sp,
                        )
                    }
                }
                DateRow(day) { chosen = pickDay(it, today) }
                if (defs.isEmpty()) InfoField(tr("Nessuna metrica", "No metrics"), "Creane una con «Nuova metrica»")
                // Per categoria (in ordine di creazione), "Personali" in fondo; il titolo solo se ce n'è più d'una.
                val groups = groupedByCategory(defs)
                groups.forEach { (g, list) ->
                    if (groups.size > 1) Text(groupLabel(g), color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp, start = 4.dp))
                    list.forEach { d -> MetricInput(state, d, day, onOpen) }
                }
                Field(Modifier.fillMaxWidth(), highlighted = true, onClick = { onOpen("newmetric") }) {
                    Text(tr("Nuova metrica", "New metric"), color = c.onSurface, fontWeight = FontWeight.Bold, modifier = Modifier.align(Alignment.Center))
                }
            }
        }
        Spacer(Modifier.navigationBarsPadding().height(Bar.height + Bar.bottom + 24.dp))
    }
}

/** Una metrica nella scheda Valori: nome, giorno a cui si riferisce, promemoria, input. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MetricInput(state: GlanceState, def: CustomDef, entryDay: LocalDate, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val scope = rememberCoroutineScope()
    val date = entryDay.minusDays(def.lag.toLong())
    val existing = state.dataset?.byId(def.metricId)?.days?.get(date)
    var text by remember(date, existing) { mutableStateOf(existing?.plain(def.decimals).orEmpty()) }
    // Scelta appena toccata (scala, sì/no): si vede subito, prima che i dati si rileggano.
    var picked by remember(date, existing) { mutableStateOf(existing) }
    var descOpen by remember(def.id) { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var saved by remember(date) { mutableStateOf(false) }
    fun save(v: Double) {
        scope.launch {
            val e = state.saveValue(def, date, v)
            error = e.ifEmpty { null }
            saved = e.isEmpty()
        }
    }
    // Scala e sì/no: ritoccare la scelta già attiva la toglie (il giorno torna "non inserito").
    fun toggle(v: Double) {
        if (picked == v) {
            picked = null
            scope.launch {
                val e = state.deleteValue(def, date)
                error = e.ifEmpty { null }
                saved = false
            }
        } else {
            picked = v
            save(v)
        }
    }
    fun submitText() {
        val v = text.trim().replace(',', '.').toDoubleOrNull()
        if (v == null) error = tr("Scrivi un numero", "Type a number") else save(v)
    }

    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(c.surface)
            // Tenendo premuto la sezione si aprono le impostazioni della metrica.
            // Tocco breve: si apre (o si chiude) la descrizione sotto.
            .combinedClickable(onLongClick = { onOpen("metric:" + def.id) }, onClick = { descOpen = !descOpen })
            .padding(if (GlTheme.compact) 8.dp else 12.dp),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(def.shownName, color = c.onSurface, fontSize = 16.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            val forDay = if (def.lag > 0) tr("per ", "for ") + date.format(dayFmt) else null
            val status = when {
                saved -> tr("salvato ✓", "saved ✓")
                existing != null -> tr("inserito", "entered")
                else -> null
            }
            Text(listOfNotNull(forDay, status).joinToString(" · "), color = if (saved) c.positive else c.textMuted, fontSize = 12.sp)
        }
        // Il promemoria della scala resta finché una frase del livello non lo sostituisce.
        val phrase = def.levelPhrase(picked)
        if (def.shownHint.isNotEmpty() && !GlTheme.compact && phrase == null) Text(def.shownHint, color = c.textMuted, fontSize = 12.sp)
        if (error != null) InfoField(tr("Non salvato", "Not saved"), error)
        when (def.kind) {
                        "yesno" -> SeamlessOptions(listOf(1.0, 0.0), picked ?: -1.0, { if (it == 1.0) tr("Sì", "Yes") else "No" }) { v -> toggle(v) }
            // Dieci pulsanti: un tocco sceglie e salva, ritoccare il valore scelto lo toglie.
            "scale" -> ScaleButtons(picked?.let { Math.round(it).toInt() }) { v -> toggle(v.toDouble()) }
            else -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                val unit = if (def.kind == "percent") "%" else def.unit
                TextFieldIn(
                    text, { text = it; error = null; saved = false },
                    if (unit.isNotEmpty()) tr("Valore", "Value") + " ($unit)" else tr("Valore", "Value"),
                    Modifier.weight(1f),
                    KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done),
                ) { submitText() }
                CheckButton(enabled = text.isNotBlank()) { submitText() }
            }
        }
        if (phrase != null) Text(phrase, color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(start = 4.dp))
        AnimatedVisibility(
            descOpen,
            enter = fadeIn(tween(220, 80)) + expandVertically(spring(dampingRatio = 0.8f, stiffness = 300f), expandFrom = Alignment.Top),
            exit = fadeOut(tween(120)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Top),
        ) {
            Text(
                def.shownDescription.ifBlank { tr("Nessuna descrizione · tieni premuto per aggiungerla", "No description · long-press to add one") },
                color = if (def.shownDescription.isBlank()) c.textMuted else c.onSurface, fontSize = 14.sp,
                modifier = Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, bottom = 4.dp),
            )
        }
    }
}

private val KINDS = listOf("number" to tr("Numero", "Number"), "percent" to tr("Percentuale", "Percentage"), "yesno" to "Sì / No", "scale" to tr("Scala 1–10", "Scale 1–10"))
private val BETTER = listOf("higher" to tr("↑ Più è meglio", "↑ Higher is better"), "lower" to tr("↓ Meno è meglio", "↓ Lower is better"), "none" to tr("Neutra", "Neutral"))

/**
 * Impostazioni di una metrica personalizzata (o nuova, con [existing] = null), nelle righe della
 * barra. Dal basso: nome (e unità, per i numeri) con ✓, tipo, direzione, "il valore di oggi vale
 * per ieri", promemoria della scala; in cima, per una metrica esistente, l'eliminazione con conferma.
 */
@Composable
fun MetricSettingsRows(state: GlanceState, existing: CustomDef?, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(existing?.name.orEmpty()) }
    var unit by remember { mutableStateOf(existing?.unit.orEmpty()) }
    var kind by remember { mutableStateOf(existing?.kind ?: "number") }
    var better by remember { mutableStateOf(existing?.better ?: "higher") }
    var lag by remember { mutableStateOf((existing?.lag ?: 0) > 0) }
    var hint by remember { mutableStateOf(existing?.hint.orEmpty()) }
    // Categoria: "" = Personali. "Nuova…" apre un campo di testo (si scrive una volta sola).
    var group by remember { mutableStateOf(existing?.group?.trim().orEmpty()) }
    var description by remember { mutableStateOf(existing?.description.orEmpty()) }
    var levels by remember { mutableStateOf(existing?.levels.orEmpty()) }
    var level by remember { mutableStateOf(0) }
    // Varianti inglesi, in una sezione "English" che si apre a richiesta (aperta se ce n'è già una).
    var nameEn by remember { mutableStateOf(existing?.nameEn.orEmpty()) }
    var hintEn by remember { mutableStateOf(existing?.hintEn.orEmpty()) }
    var descriptionEn by remember { mutableStateOf(existing?.descriptionEn.orEmpty()) }
    var levelsEn by remember { mutableStateOf(existing?.levelsEn.orEmpty()) }
    var englishOpen by remember {
        mutableStateOf(existing != null && (existing.nameEn + existing.hintEn + existing.descriptionEn).isNotBlank() || existing?.levelsEn?.any { it.isNotBlank() } == true)
    }
    var newGroup by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    // Salvataggio in corso: ✓ spento (un secondo tocco creerebbe una seconda metrica).
    var busy by remember { mutableStateOf(false) }
    fun submit() {
        if (name.isBlank() || busy) return
        busy = true
        val def = CustomDef(
            id = existing?.id ?: newCustomId(), name = name.trim(), kind = kind,
            unit = if (kind == "number") unit.trim() else "", decimals = if (kind == "number") 1 else 0,
            better = better, lag = if (lag) 1 else 0, hint = hint.trim(),
            group = group.trim().takeIf { it != DEFAULT_GROUP }.orEmpty(),
            levels = (0 until levelCount(kind)).map { levels.getOrElse(it) { "" }.trim() }.takeIf { l -> l.any { it.isNotEmpty() } }.orEmpty(),
            description = description.trim(),
            nameEn = nameEn.trim(), hintEn = hintEn.trim(), descriptionEn = descriptionEn.trim(),
            levelsEn = (0 until levelCount(kind)).map { levelsEn.getOrElse(it) { "" }.trim() }.takeIf { l -> l.any { it.isNotEmpty() } }.orEmpty(),
            // La versione più recente vince sugli altri dispositivi.
            created = System.currentTimeMillis() / 1000,
        )
        scope.launch {
            val e = state.saveMetric(def)
            busy = false
            if (e.isEmpty()) onDone() else error = e
        }
    }
    if (existing != null) {
        if (confirmDelete) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                InfoField(tr("Eliminare «${existing.name}»?", "Delete «${existing.name}»?"), "Sparisce da tutti i dispositivi", Modifier.weight(1f))
                CheckButton {
                    scope.launch {
                        val e = state.deleteMetric(existing)
                        if (e.isEmpty()) onDone() else error = e
                    }
                }
            }
        } else {
            InfoField(tr("Elimina la metrica", "Delete metric"), onClick = { confirmDelete = true })
        }
    }
    CategoryRow(state.dataset?.custom.orEmpty(), group, newGroup, { group = it; newGroup = false }, { newGroup = true; group = "" })
    if (newGroup) TextFieldIn(group, { group = it }, tr("Nome della nuova categoria (es. Sera)", "New category name (e.g. Evening)"), Modifier.fillMaxWidth()) { newGroup = false }
    ToggleField(tr("English: testi in inglese (facoltativi)", "English: texts in English (optional)"), englishOpen) { englishOpen = !englishOpen }
    if (englishOpen) {
        TextFieldIn(nameEn, { nameEn = it }, "Name in English", Modifier.fillMaxWidth()) { submit() }
        TextFieldIn(descriptionEn, { descriptionEn = it }, "Description in English", Modifier.fillMaxWidth()) { submit() }
        TextFieldIn(hintEn, { hintEn = it }, "Scale reminder in English", Modifier.fillMaxWidth()) { submit() }
        val n = levelCount(kind)
        if (n > 0) {
            val i = level.coerceIn(0, n - 1)
            val nm = if (kind == "yesno") (if (i == 1) "Yes" else "No") else "${i + 1}"
            // Stesso livello del campo italiano qui sotto (‹ › cambia tutti e due).
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(nm, color = GlTheme.colors.primary, fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 8.dp))
                TextFieldIn(
                    levelsEn.getOrElse(i) { "" },
                    { t -> levelsEn = List(maxOf(n, levelsEn.size)) { j -> if (j == i) t else levelsEn.getOrElse(j) { "" } } },
                    "Phrase for $nm in English",
                    Modifier.weight(1f),
                ) { submit() }
            }
        }
    }
    TextFieldIn(description, { description = it }, tr("Descrizione (facoltativa)", "Description (optional)"), Modifier.fillMaxWidth()) { submit() }
    // Frasi dei livelli: un campo alla volta, ‹ › per cambiare livello.
    val count = levelCount(kind)
    if (count > 0) {
        val i = level.coerceIn(0, count - 1)
        val name = if (kind == "yesno") (if (i == 1) tr("Sì", "Yes") else "No") else "${i + 1}"
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Field(Modifier.width(48.dp), onClick = if (i > 0) ({ level = i - 1 }) else null) {
                Text("‹", color = if (i > 0) GlTheme.colors.onSurface else GlTheme.colors.outline, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
            }
            // Il livello di cui si scrive la frase (si vede anche quando il campo è pieno).
            Text(name, color = GlTheme.colors.primary, fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.align(Alignment.CenterVertically))
            TextFieldIn(
                levels.getOrElse(i) { "" },
                { t -> levels = List(maxOf(count, levels.size)) { j -> if (j == i) t else levels.getOrElse(j) { "" } } },
                tr("Frase per $name (facoltativa)", "Phrase for $name (optional)"),
                Modifier.weight(1f),
            ) { if (i < count - 1) level = i + 1 else submit() }
            Field(Modifier.width(48.dp), onClick = if (i < count - 1) ({ level = i + 1 }) else null) {
                Text("›", color = if (i < count - 1) GlTheme.colors.onSurface else GlTheme.colors.outline, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
            }
        }
    }
    TextFieldIn(hint, { hint = it }, "Promemoria della scala (facoltativo)", Modifier.fillMaxWidth()) { submit() }
    ToggleField(tr("Il valore inserito vale per il giorno prima", "The value entered is for the day before"), lag) { lag = !lag }
    SeamlessOptions(BETTER.map { it.first }, better, { k -> BETTER.first { it.first == k }.second }) { better = it }
    SeamlessOptions(KINDS.map { it.first }, kind, { k -> KINDS.first { it.first == k }.second }) { kind = it }
    if (error != null) InfoField(tr("Non salvata", "Not saved"), error)
    if (busy) InfoField(tr("Salvataggio…", "Saving…"))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        TextFieldIn(name, { name = it; error = null }, "Nome (es. corsa)", Modifier.weight(2f)) { submit() }
        if (kind == "number") {
            TextFieldIn(
                unit, { unit = it }, "Unità", Modifier.weight(1f),
                KeyboardOptions(capitalization = KeyboardCapitalization.None, imeAction = ImeAction.Done),
            ) { submit() }
        }
        CheckButton(enabled = name.isNotBlank() && !busy) { submit() }
    }
}

/** Categoria della metrica: chip con le categorie già usate, "Personali" e "Nuova…". */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CategoryRow(defs: List<CustomDef>, group: String, newGroup: Boolean, onPick: (String) -> Unit, onNew: () -> Unit) {
    val c = GlTheme.colors
    val used = groupedByCategory(defs).map { it.first }.filter { it != DEFAULT_GROUP }
    val current = group.trim().ifEmpty { DEFAULT_GROUP }
    val options = (used + listOf(current, DEFAULT_GROUP)).distinct()
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        @Composable
        fun chip(label: String, on: Boolean, onClick: () -> Unit) {
            val shape = RoundedCornerShape(20.dp)
            Box(
                Modifier.clip(shape).background(if (on) c.primary.copy(alpha = 0.22f) else c.surfaceHighest)
                    .then(if (on) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
                    .clickable(onClick = onClick).padding(horizontal = 14.dp, vertical = 10.dp),
            ) { Text(label, color = if (on) c.primary else c.onSurface, fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal) }
        }
        Text(tr("Categoria", "Category"), color = c.textMuted, fontSize = 13.sp, modifier = Modifier.align(Alignment.CenterVertically).padding(start = 4.dp))
        options.forEach { g -> chip(groupLabel(g), !newGroup && g == current) { onPick(if (g == DEFAULT_GROUP) "" else g) } }
        chip(tr("Nuova…", "New…"), newGroup, onNew)
    }
}

/** Scala 1–10 come dieci pulsanti numerati (stanno in larghezza anche in modalità compatta). */
@Composable
private fun ScaleButtons(value: Int?, onPick: (Int) -> Unit) = NumberRow(1..10, value, onPick)
