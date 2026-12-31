package it.glance.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.ChartDef
import it.glance.app.DashPrefs
import it.glance.app.Dataset
import it.glance.app.FOOD_PREFIX
import it.glance.app.GlanceState
import it.glance.app.groupOrder
import it.glance.app.L
import it.glance.app.Metric
import it.glance.app.Period
import it.glance.app.format
import it.glance.app.groupLabel
import it.glance.app.label
import it.glance.app.nearest
import it.glance.app.normalized
import it.glance.app.rolling
import it.glance.app.summary
import it.glance.app.tr
import it.glance.app.trend
import it.glance.app.ui.theme.GlColors
import it.glance.app.ui.theme.GlTheme
import it.glance.app.ui.theme.ThemePrefs
import it.glance.app.weekly
import it.glance.app.window
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.format.DateTimeFormatter

private fun dayFmt() = DateTimeFormatter.ofPattern("EEE d MMM", L.locale)
private fun shortFmt() = DateTimeFormatter.ofPattern("d MMM", L.locale)

/** Colori delle linee, in ordine di posizione nel grafico (tutti dal tema). */
private fun GlColors.series() = listOf(calories, expenditure, carbs, alcohol, protein, secondary, fat)

/** Valori veri del periodo (settimanali oltre i 90 giorni): per medie e giorno toccato. */
private fun Metric.points(p: Period, from: LocalDate, to: LocalDate) = days.window(from, to).let { if (p.weekly) it.weekly() else it }

/** Quello che si disegna: con [Period.smooth] la media mobile di 7 giorni. */
private fun List<Pair<LocalDate, Double>>.shown(p: Period) = if (p.smooth) rolling() else this

/** Etichetta del periodo nella lingua scelta. */
fun Period.text(): String = if (!L.en) label else when (this) {
    Period.W -> "7d"
    Period.M -> "30d"
    Period.Q -> "90d"
    Period.H -> "6m"
    Period.Y -> "1y"
}

/**
 * Quattro schede (Main Quest, grafici, esercizi, valori) e la barra seamless. La scheda dei grafici mostra solo
 * grafici combinati con un nome; tenendo premuto un grafico si scelgono le sue metriche.
 */
@Composable
fun Dashboard(state: GlanceState, prefs: DashPrefs, themePrefs: ThemePrefs) {
    val c = GlTheme.colors
    val scope = rememberCoroutineScope()
    // PVT: pagina "pvt" della barra; il test vero cresce dalla barra fino a riempire lo schermo.
    val pvt = it.glance.app.pvt.LocalPvt.current
    // La scheda aperta sopravvive a rotazione e cambio di tema (l'activity si ricrea).
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }
    BackHandler(open != null || editing != null) {
        if (open != null) open = backFrom(open) else editing = null
    }

    // Grafici condivisi con il PC: quello che si cambia qui si scrive, quello che arriva si mostra.
    prefs.publish = { state.saveCharts(it) }
    LaunchedEffect(state.sharedCharts) { prefs.adopt(state.sharedCharts) }

    // Si passa da una scheda all'altra con la barra o scorrendo.
    val pager = rememberPagerState { 4 }
    var exercisesHome by remember { mutableIntStateOf(0) }
    val onOpen: (String) -> Unit = { key ->
        when (key) {
            "tab:values" -> { open = null; scope.launch { pager.animateScrollToPage(VALUES) } }
            "tab:exercises" -> { open = null; scope.launch { pager.animateScrollToPage(EXERCISES) } }
            "newchart" -> {
                open = null
                editing = prefs.addChart()
                scope.launch { pager.animateScrollToPage(CHARTS) }
            }
            else -> open = key
        }
    }

    // Apertura chiesta da fuori (extra di debug di MainActivity): scheda Esercizi e pagina "pvt".
    LaunchedEffect(pvt.openRequest) {
        val req = pvt.openRequest ?: return@LaunchedEffect
        pvt.openRequest = null
        pager.scrollToPage(EXERCISES)
        open = req
    }
    // Pagina aperta (PVT, batteria, "Ho sonno"): vault e righe di oggi; chiusa sul risultato: si torna alle scelte.
    LaunchedEffect(open) {
        val o = open
        if (o in it.glance.app.pvt.PvtController.PAGES) pvt.prepare(o) else pvt.done()
    }

    Box(Modifier.fillMaxSize().background(c.background)) {
        // Le schede vicine si preparano solo dopo il primo disegno: l'avvio mostra subito la Main Quest.
        var warm by remember { mutableStateOf(false) }
        LaunchedEffect(Unit) { kotlinx.coroutines.delay(1500); warm = true }
        // Durante il test nessun cambio di scheda.
        HorizontalPager(pager, Modifier.fillMaxSize(), beyondViewportPageCount = if (warm) 1 else 0, userScrollEnabled = !pvt.running) { page ->
          CompositionLocalProvider(LocalPageActive provides (pager.currentPage == page && open == null)) {
            when (page) {
                QUEST -> QuestPage(state, onOpen)
                EXERCISES -> ExercisesPage(state, pager.currentPage == EXERCISES && open == null, exercisesHome, onOpen)
                VALUES -> ValuesPage(state, onOpen)
                else -> ChartsPage(state, prefs, editing, { editing = it }, onOpen)
            }
          }
        }

        SeamlessBar(
            open = open,
            onDismiss = { open = null },
            title = { key -> titleOf(key) },
            onBack = { open = backFrom(open) },
            rows = { key ->
                when (key) {
                    "settings" -> SettingsRows(state, prefs, themePrefs, onOpen)
                    "settings/theme" -> ThemeRows(themePrefs) { open = "settings" }
                    "settings/password" -> PasswordRows(state) { open = "settings" }
                    "settings/folder" -> FolderRows(state) { open = "settings" }
                    "settings/pccats", "pccats" -> PcCategoryRows(state)
                    "unlock" -> UnlockRows(state) { open = null }
                    "event" -> EventRows(state) { open = null }
                    "newmetric" -> MetricSettingsRows(state, null) { open = null }
                    "pvt", "batteria", "sonno" -> PvtRows(pvt) { open = null }
                    else -> when {
                        key.startsWith("quest:") -> QuestRows(state, key) { open = null }
                        key.startsWith("metric:") -> state.dataset?.custom?.firstOrNull { "metric:" + it.id == key }?.let { d -> MetricSettingsRows(state, d) { open = null } }
                        else -> state.events.firstOrNull { "del:" + it.rel == key }?.let { e -> DeleteEventRows(state, e) { open = null } }
                    }
                }
            },
            // Aggiungere si fa solo dalla scheda Valori: una seconda riga, che resta mentre si scrive quello che ha aperto.
            extraVisible = pager.currentPage == VALUES && (open == null || open in ADDING),
            extra = { AddRow(open) { key -> if (open == key) open = null else onOpen(key) } },
        ) {
            val tab = pager.currentPage
            BarButton(GlIcons.Flag, "Main Quest", tab == QUEST && open == null) { open = null; scope.launch { pager.animateScrollToPage(QUEST) } }
            BarButton(GlIcons.Chart, tr("Grafici", "Charts"), tab == CHARTS && open == null) { open = null; scope.launch { pager.animateScrollToPage(CHARTS) } }
            BarButton(GlIcons.Headphones, tr("Esercizi", "Exercises"), tab == EXERCISES && open == null) {
                // Già sulla scheda: torna all'elenco degli esercizi.
                if (tab == EXERCISES && open == null) exercisesHome++
                open = null
                scope.launch { pager.animateScrollToPage(EXERCISES) }
            }
            BarButton(GlIcons.Edit, tr("Valori", "Values"), tab == VALUES && open == null) { open = null; scope.launch { pager.animateScrollToPage(VALUES) } }
            val inSettings = open == "settings" || open?.startsWith("settings/") == true
            BarButton(GlIcons.Gear, tr("Impostazioni", "Settings"), inSettings) {
                open = when {
                    open?.startsWith("settings/") == true -> "settings"
                    open == "settings" -> null
                    else -> "settings"
                }
            }
            if (state.locked) BarButton(GlIcons.Lock, tr("Sblocca", "Unlock"), open == "unlock") { open = if (open == "unlock") null else "unlock" }
        }
        PvtTestLayer(pvt)
    }
}

/** La scheda è quella mostrata (e nessun pannello la copre): solo allora girano le animazioni a riposo. */
val LocalPageActive = androidx.compose.runtime.compositionLocalOf { true }

/** Posto delle schede. */
private const val QUEST = 0
private const val CHARTS = 1
private const val EXERCISES = 2
private const val VALUES = 3

/** Pagine aperte dalla seconda riga della barra. */
private val ADDING = listOf("event", "newmetric")

/** Un passo indietro nella barra: pagina delle impostazioni → impostazioni, il resto si chiude. */
private fun backFrom(open: String?): String? = when {
    open == null -> null
    open.startsWith("settings/") -> "settings"
    else -> null
}

/** Titolo della pagina aperta nella barra. */
private fun titleOf(key: String): String? = when {
    key == "settings" -> tr("Impostazioni", "Settings")
    key == "settings/theme" -> tr("Tema", "Theme")
    key == "settings/password" -> tr("Cambia password", "Change password")
    key == "settings/folder" -> tr("Cartella", "Folder")
    key == "settings/pccats" || key == "pccats" -> tr("Tempo al PC: app e siti", "PC time: apps and sites")
    key == "quest:setup" -> "Main Quest"
    key.startsWith("quest:new") -> tr("Nuova tappa", "New step")
    key.startsWith("quest:") -> tr("Tappa", "Step")
    key == "event" -> tr("Nuovo evento", "New event")
    key == "newmetric" -> tr("Nuova metrica", "New metric")
    key == "pvt" -> tr("Test PVT", "PVT test")
    key == "batteria" -> tr("Batteria 5 min", "5-min battery")
    key == "sonno" -> tr("Ho sonno adesso", "I'm sleepy now")
    key.startsWith("metric:") -> tr("Impostazioni della metrica", "Metric settings")
    key.startsWith("del:") -> tr("Evento", "Event")
    key == "unlock" -> tr("Sblocca", "Unlock")
    else -> null
}

/** Scheda dei grafici: periodo in alto a destra, poi i grafici combinati. */
@Composable
private fun ChartsPage(state: GlanceState, prefs: DashPrefs, editing: String?, onEdit: (String?) -> Unit, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val ds = state.dataset
    val today = remember(ds) { LocalDate.now() }
    val period = prefs.period
    val from = period.from(today)
    var periodOpen by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Spacer(Modifier.height(0.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Glance", color = c.onBackground, fontSize = 28.sp, fontWeight = FontWeight.Bold)
                Text(
                    tr("dal ", "since ") + from.format(shortFmt()) + (if (period.weekly) tr(" · medie settimanali", " · weekly averages") else ""),
                    color = c.textMuted, fontSize = 14.sp,
                )
            }
            val shape = RoundedCornerShape(20.dp)
            Row(
                Modifier.clip(shape).background(if (periodOpen) c.primary.copy(alpha = 0.22f) else c.surface)
                    .clickable { periodOpen = !periodOpen }.padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(GlIcons.Period, contentDescription = tr("Periodo", "Period"), tint = if (periodOpen) c.primary else c.textMuted, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(6.dp))
                Text(period.text(), color = if (periodOpen) c.primary else c.onSurface, fontSize = 15.sp, fontWeight = FontWeight.Bold)
            }
        }
        AnimatedVisibility(
            periodOpen,
            enter = fadeIn(tween(180, 60)) + expandVertically(spring(dampingRatio = 0.85f, stiffness = 420f)),
            exit = fadeOut(tween(100)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f)),
        ) {
            SeamlessOptions(Period.entries, period, { it.text() }) { prefs.choosePeriod(it); periodOpen = false }
        }
        when {
            ds == null -> InfoField(tr("Caricamento…", "Loading…"))
            else -> {
                if (state.locked) InfoField(tr("Dati del PC bloccati", "PC data locked"), tr("Tocca per inserire la password del vault", "Tap to enter the vault password"), onClick = { onOpen("unlock") })
                ds.errors.forEach { e -> InfoField(tr("Sorgente non letta", "Source not read"), e) }
                if (prefs.charts.isEmpty()) InfoField(tr("Nessun grafico", "No charts"), tr("Tocca per aggiungerne uno", "Tap to add one"), onClick = { onOpen("newchart") })
                prefs.charts.forEach { chart ->
                    ChartCard(chart, ds, state, prefs, period, from, today, editing == chart.id) { onEdit(if (editing == chart.id) null else chart.id) }
                }
                // In fondo ai grafici: aggiungerne uno nuovo (si apre subito la scelta delle metriche).
                Field(Modifier.fillMaxWidth(), highlighted = true, onClick = { onOpen("newchart") }) {
                    Row(Modifier.align(Alignment.Center), verticalAlignment = Alignment.CenterVertically) {
                        Icon(GlIcons.Add, contentDescription = null, tint = c.primary, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(tr("Nuovo grafico", "New chart"), color = c.onSurface, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }
        Spacer(Modifier.navigationBarsPadding().height(Bar.height + Bar.bottom + 12.dp))
    }
}

/**
 * Un grafico combinato: nome, metriche sovrapposte (ognuna sul proprio minimo e massimo),
 * legenda. Tenendo premuto si apre sotto, con un'animazione, la scelta delle metriche:
 * nome, riquadri di tutte le metriche (tocco = dentro/fuori), elimina.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChartCard(
    chart: ChartDef,
    ds: Dataset,
    state: GlanceState,
    prefs: DashPrefs,
    period: Period,
    from: LocalDate,
    today: LocalDate,
    editing: Boolean,
    onToggleEdit: () -> Unit,
) {
    val c = GlTheme.colors
    val palette = c.series()
    val selected = chart.metrics.mapNotNull { ds.byId(it) }
    val colorOf = selected.withIndex().associate { (i, m) -> m.id to palette[i % palette.size] }
    var scrub by remember(chart.id) { mutableStateOf<LocalDate?>(null) }
    val shape = RoundedCornerShape(24.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.surface)
            .then(if (editing) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
            .combinedClickable(onLongClick = onToggleEdit, onClick = { if (scrub != null) scrub = null })
            .padding(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(chart.name, color = c.onSurface, fontSize = 16.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (scrub != null) Text(scrub!!.format(dayFmt()), color = c.textMuted, fontSize = 13.sp)
        }
        Spacer(Modifier.height(8.dp))
        if (selected.isEmpty()) {
            InfoField(tr("Nessuna metrica", "No metrics"), tr("Tieni premuto il grafico per sceglierle", "Long-press the chart to choose them"), onClick = onToggleEdit)
        } else {
            val lines = selected.map { m -> ChartLine(colorOf.getValue(m.id), m.points(period, from, today).shown(period).normalized()) }
            val marks = state.events.filter { it.date in from..today }.map { EventMark(it.date, c.emotion(it.main?.path), it.main?.intensity) }
            CompareChart(lines, from, today, scrub, { scrub = it }, events = marks, onLongPress = onToggleEdit)
            Spacer(Modifier.height(8.dp))
            selected.forEach { m ->
                val pts = m.points(period, from, today)
                val value = if (scrub != null) pts.nearest(scrub!!, if (period.weekly) 3 else 0)?.let { m.format(it.second) } ?: "—" else m.summary(pts)
                Row(Modifier.fillMaxWidth().padding(vertical = if (GlTheme.compact) 3.dp else 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(10.dp).clip(CircleShape).background(colorOf.getValue(m.id)))
                    Spacer(Modifier.width(10.dp))
                    Text(m.label(), color = c.onSurface, fontSize = 14.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(value, color = c.onSurface, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                }
            }
            if (!GlTheme.compact) Text(
                (if (period.smooth) tr("Linee: media mobile di 7 giorni · ", "Lines: 7-day moving average · ") else "") +
                    if (scrub == null) tr("valori: media del periodo", "values: period average") else tr("valori del giorno", "values of the day"),
                color = c.textMuted, fontSize = 11.sp,
            )
        }
    }
    AnimatedVisibility(
        editing,
        enter = fadeIn(tween(220, 80)) + expandVertically(spring(dampingRatio = 0.8f, stiffness = 300f), expandFrom = Alignment.Top),
        exit = fadeOut(tween(120)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Top),
    ) {
        ChartEditor(chart, ds, prefs, period, from, today, colorOf, onToggleEdit)
    }
}

/** Sotto il grafico in modifica: nome con ✓, riquadri per gruppo (tocco = dentro/fuori), elimina. */
@Composable
private fun ChartEditor(
    chart: ChartDef,
    ds: Dataset,
    prefs: DashPrefs,
    period: Period,
    from: LocalDate,
    today: LocalDate,
    colorOf: Map<String, Color>,
    onDone: () -> Unit,
) {
    val c = GlTheme.colors
    var name by remember(chart.id) { mutableStateOf(chart.name) }
    var confirmDelete by remember(chart.id) { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            TextFieldIn(name, { name = it }, tr("Nome del grafico", "Chart name"), Modifier.weight(1f)) { prefs.rename(chart.id, name); onDone() }
            CheckButton { prefs.rename(chart.id, name); onDone() }
        }
        // Categorie chiuse: un tocco apre i riquadri della categoria (più categorie aperte insieme).
        var expanded by remember(chart.id) { mutableStateOf(emptySet<String>()) }
        fun flip(g: String) { expanded = if (g in expanded) expanded - g else expanded + g }
        val order = groupOrder(ds.custom)
        val groups = ds.metrics.groupBy { it.group }.toList().sortedBy { (g, _) -> order.indexOf(g).let { if (it < 0) 99 else it } }
        groups.forEach { (group, metrics) ->
            CategoryHeader(groupLabel(group), metrics.mapNotNull { colorOf[it.id] }, metrics.size, group in expanded) { flip(group) }
            AnimatedVisibility(group in expanded, enter = categoryEnter, exit = categoryExit) {
                Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
                    metrics.chunked(2).forEach { pair ->
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            pair.forEach { m ->
                                MetricTile(m, period, m.points(period, from, today), from, today, colorOf[m.id], Modifier.weight(1f)) { prefs.toggle(chart.id, m.id) }
                            }
                            if (pair.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
        if (ds.foods.isNotEmpty()) {
            val foodColors = chart.metrics.filter { it.startsWith(FOOD_PREFIX) }.mapNotNull { colorOf[it] }
            CategoryHeader(groupLabel("Cibi"), foodColors, ds.foods.size, FOODS in expanded) { flip(FOODS) }
            AnimatedVisibility(FOODS in expanded, enter = categoryEnter, exit = categoryExit) {
                FoodPicker(chart, ds, prefs, period, from, today, colorOf)
            }
        }
        if (confirmDelete) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                InfoField(tr("Eliminare «${chart.name}»?", "Delete «${chart.name}»?"), modifier = Modifier.weight(1f))
                CheckButton { prefs.deleteChart(chart.id); onDone() }
            }
        } else {
            InfoField(tr("Elimina grafico", "Delete chart"), onClick = { confirmDelete = true })
        }
    }
}

/**
 * Cibi di MacroFalco nel grafico: i riquadri di quelli già dentro (tocco = fuori), poi «Aggiungi un
 * cibo» che apre una ricerca con i cibi dal più recente; un tocco lo mette nel grafico (grammi al giorno,
 * zero nei giorni registrati senza quel cibo).
 */
@Composable
private fun FoodPicker(
    chart: ChartDef,
    ds: Dataset,
    prefs: DashPrefs,
    period: Period,
    from: LocalDate,
    today: LocalDate,
    colorOf: Map<String, Color>,
) {
    val c = GlTheme.colors
    var open by remember(chart.id) { mutableStateOf(false) }
    var query by remember(chart.id) { mutableStateOf("") }
    val inChart = chart.metrics.filter { it.startsWith(FOOD_PREFIX) }.mapNotNull { ds.food(it) }
    Column(Modifier.fillMaxWidth().animateContentSize(spring(dampingRatio = 0.85f, stiffness = 420f)), verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        inChart.chunked(2).forEach { pair ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                pair.forEach { m ->
                    MetricTile(m, period, m.points(period, from, today), from, today, colorOf[m.id], Modifier.weight(1f)) { prefs.toggle(chart.id, m.id) }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        InfoField(
            if (open) tr("Chiudi la ricerca", "Close search") else tr("Aggiungi un cibo", "Add a food"),
            if (open) null else tr("Da MacroFalco: grammi al giorno", "From MacroFalco: grams per day"),
            onClick = { open = !open; query = "" },
        )
        AnimatedVisibility(
            open,
            enter = fadeIn(tween(180, 60)) + expandVertically(spring(dampingRatio = 0.85f, stiffness = 420f)),
            exit = fadeOut(tween(100)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f)),
        ) {
            Column(Modifier.animateContentSize(spring(dampingRatio = 0.85f, stiffness = 420f)), verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
                TextFieldIn(query, { query = it }, tr("Cerca un cibo", "Search a food"), Modifier.fillMaxWidth()) {}
                val recent = remember(ds) { ds.foods.sortedByDescending { it.days.lastKey() } }
                val q = query.trim()
                val shown = recent.filter { q.isEmpty() || it.name.contains(q, ignoreCase = true) }.take(FOOD_ROWS)
                if (shown.isEmpty()) InfoField(tr("Nessun cibo trovato", "No food found"))
                shown.forEach { f ->
                    val selected = f.id in chart.metrics
                    Field(Modifier.fillMaxWidth(), highlighted = selected, onClick = {
                        prefs.toggle(chart.id, f.id)
                        if (!selected) { open = false; query = "" }
                    }) {
                        Column {
                            Text(f.name, color = c.onSurface, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            if (!GlTheme.compact) Text(
                                tr("ultima volta ", "last ") + f.days.lastKey().format(shortFmt()) + tr(" · ${f.days.size} giorni", " · ${f.days.size} days"),
                                color = c.textMuted, fontSize = 12.sp, maxLines = 1,
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Cibi mostrati nella ricerca (i più recenti che corrispondono). */
private const val FOOD_ROWS = 12

/** Chiave della categoria dei cibi nell'editor (non è un gruppo di metriche). */
private const val FOODS = "\u0000cibi"

private val categoryEnter = fadeIn(tween(180, 60)) + expandVertically(spring(dampingRatio = 0.85f, stiffness = 420f), expandFrom = Alignment.Top)
private val categoryExit = fadeOut(tween(100)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Top)

/**
 * Intestazione di una categoria nell'editor del grafico: nome, pallini delle metriche già nel grafico
 * (col loro colore), quante sono, freccia che gira aprendo. Aperta = evidenziata.
 */
@Composable
private fun CategoryHeader(label: String, selected: List<Color>, count: Int, open: Boolean, onClick: () -> Unit) {
    val c = GlTheme.colors
    val turn by animateFloatAsState(if (open) 180f else 0f, spring(dampingRatio = 0.8f, stiffness = 420f), label = "freccia")
    Field(Modifier.fillMaxWidth(), highlighted = open, onClick = onClick) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                Text(label, color = c.onSurface, fontSize = 15.sp, fontWeight = if (open) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Spacer(Modifier.width(8.dp))
                selected.forEach { col ->
                    Box(Modifier.padding(end = 4.dp).size(8.dp).clip(CircleShape).background(col))
                }
            }
            Text("$count", color = c.textMuted, fontSize = 13.sp)
            Spacer(Modifier.width(6.dp))
            Icon(GlIcons.ExpandMore, contentDescription = null, tint = if (open) c.primary else c.textMuted, modifier = Modifier.size(20.dp).rotate(turn))
        }
    }
}

/**
 * Riquadro di una metrica (nella scelta delle metriche di un grafico): nome, valore del periodo,
 * andamento, mini grafico. In modalità compatta il valore sta a destra del nome, alla stessa misura.
 */
@Composable
private fun MetricTile(
    m: Metric,
    period: Period,
    points: List<Pair<LocalDate, Double>>,
    from: LocalDate,
    to: LocalDate,
    selectedColor: Color?,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val c = GlTheme.colors
    val shape = RoundedCornerShape(if (GlTheme.compact) 14.dp else 20.dp)
    val compact = GlTheme.compact
    // Dentro/fuori dal grafico: il bordo appare e sparisce in dissolvenza.
    val borderColor by animateColorAsState(selectedColor ?: Color.Transparent, tween(180), label = "bordo")
    Column(
        modifier.clip(shape).background(c.surfaceHighest.copy(alpha = 0.6f))
            .border(2.dp, borderColor, shape)
            .clickable(onClick = onClick).padding(if (compact) 8.dp else 12.dp),
    ) {
        val t = points.trend()
        val good = (m.better == "higher" && t > 0) || (m.better == "lower" && t < 0)
        val bad = (m.better == "higher" && t < 0) || (m.better == "lower" && t > 0)
        val arrow = if (t > 0) " ↑" else if (t < 0) " ↓" else ""
        val arrowColor = if (good) c.positive else if (bad) c.negative else c.textMuted
        if (compact) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(m.label(), color = c.textMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(m.summary(points), color = c.onSurface, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                if (arrow.isNotEmpty()) Text(arrow, color = arrowColor, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.height(2.dp))
            Sparkline(points.shown(period), from, to, selectedColor ?: c.outlineStrong, height = 20.dp)
        } else {
            Text(m.label(), color = c.textMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(m.summary(points), color = c.onSurface, fontSize = 18.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (arrow.isNotEmpty()) Text(arrow, color = arrowColor, fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.height(6.dp))
            Sparkline(points.shown(period), from, to, selectedColor ?: c.outlineStrong)
        }
    }
}
