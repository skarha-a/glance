package it.glance.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.runtime.DisposableEffect
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.L
import it.glance.app.fogHint
import it.glance.app.kssHint
import it.glance.app.pvt.Band
import it.glance.app.pvt.PvtController
import it.glance.app.pvt.PvtController.Step
import it.glance.app.pvt.PvtEngine
import it.glance.app.pvt.SartEngine
import org.json.JSONObject
import androidx.compose.foundation.Canvas
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.style.TextAlign
import it.glance.app.tr
import it.glance.app.ui.theme.GlTheme
import kotlin.math.roundToInt

/** Contesti salvati nel file (glance-data `pvt::CONTEXTS`) e nome mostrato. */
private val CONTEXTS: List<Pair<String, () -> String>> = listOf(
    "just_woke" to { tr("appena sveglio", "just woke up") },
    "before_lunch" to { tr("prima di pranzo", "before lunch") },
    "after_lunch" to { tr("dopo pranzo", "after lunch") },
    "after_gym" to { tr("dopo palestra", "after gym") },
    "evening" to { tr("sera", "evening") },
)

/** Colori fissi del test (uguali con ogni tema: il contrasto dello stimolo non deve cambiare). */
private val STIMULUS = Color(0xFFFF3B30)
private val FEEDBACK = Color(0xFFBDBDBD)
/** Colore dell'esito di SART e 2-back: verde giusto, rosso sbagliato. */
private val FLASH_OK = Color(0xFF34C759)
private val FLASH_ERR = Color(0xFFFF3B30)

@Composable
private fun Label(text: String) {
    if (!GlTheme.compact) Text(text, color = GlTheme.colors.textMuted, fontSize = 13.sp, modifier = Modifier.padding(start = 8.dp, top = 4.dp))
}

@Composable
private fun Note(text: String) =
    Text(text, color = GlTheme.colors.textMuted, fontSize = 12.sp, modifier = Modifier.padding(start = 8.dp))

/**
 * Pagina "pvt" della barra (come "Tempo al PC"): scelte → «Inizia» → (test a schermo intero) → risultato.
 * Sotto, le sessioni di oggi. [onClose] chiude la barra.
 */
@Composable
fun ColumnScope.PvtRows(pvt: PvtController, onClose: () -> Unit) {
    if (pvt.kind == PvtController.SLEEPY) {
        SleepyRows(pvt)
        PvtToday(pvt)
        return
    }
    when (pvt.step) {
        Step.SETUP -> PvtSetup(pvt)
        Step.TEST -> InfoField(tr("Test in corso…", "Test running…"))
        Step.RESULT -> if (pvt.kind == PvtController.BATTERY) BatteryResult(pvt) { pvt.done(); onClose() } else PvtResult(pvt) { pvt.done(); onClose() }
    }
    if (pvt.step != Step.TEST) PvtToday(pvt)
}

/** "Ho sonno adesso": KSS e «Registra»; ogni tocco è un evento con l'ora. */
@Composable
private fun SleepyRows(pvt: PvtController) {
    if (!GlTheme.compact) Note(tr("Segnalo quando arriva l'ondata di sonno (sbadigli, palpebre pesanti, respiro da sonno). Più volte al giorno va bene.",
        "Log it when the wave of sleepiness hits (yawning, heavy eyelids, sleepy breathing). Several times a day is fine."))
    if (pvt.vaultOk == false) InfoField(tr("Vault di Glance non trovato", "Glance vault not found"), tr("Controlla la cartella nelle impostazioni", "Check the folder in Settings"))
    Label(tr("Quanto sonno adesso (KSS)", "How sleepy now (KSS)"))
    NumberRow(1..9, pvt.kss) { pvt.kss = it }
    Note(kssHint(pvt.kss))
    pvt.sleepySaved?.let { InfoField(tr("Registrato alle $it", "Logged at $it")) }
    pvt.saveError?.let { InfoField(tr("Non salvato", "Not saved"), it) }
    val ready = pvt.kss != null && pvt.vaultOk == true
    PrimaryField(if (ready || pvt.vaultOk != true) tr("Registra", "Log it") else tr("Scegli il KSS", "Pick the KSS"), enabled = ready) { pvt.saveSleepy() }
}

/** Risultato della batteria: due esiti per test, durata reale. */
@Composable
private fun BatteryResult(pvt: PvtController, onDone: () -> Unit) {
    val p = pvt.summary
    val s = pvt.sartSummary
    val n = pvt.nbackSummary
    fun pct(o: JSONObject?, k: String) = o?.takeIf { it.has(k) && !it.isNull(k) }?.let { "${it.getDouble(k).roundToInt()}%" } ?: "–"
    ResultField(tr("PVT: TR mediano", "PVT: median RT"), p?.let { "${it.getDouble("rt_median_ms").roundToInt()} ms · ${it.getInt("lapses_355")} " + tr("lapsus", "lapses") } ?: "–", null, 0.0, true)
    ResultField(tr("SART: errori sul 3", "SART: errors on 3"), pct(s, "commission_pct") + " · " + tr("omissioni ", "misses ") + pct(s, "omission_pct"), null, 0.0, true)
    ResultField(tr("SART: testa altrove / vuota", "SART: mind away / blank"), pct(s, "mind_wandering_pct") + " · " + pct(s, "blank_pct"), null, 0.0, true)
    ResultField("2-back d′", n?.let { "%.2f".format(L.locale, it.getDouble("dprime")) + " · " + pct(it, "hit_pct") } ?: "–", null, 0.0, false)
    pvt.batterySeconds?.let { Note(tr("Durata", "Duration") + " %d:%02d".format(it.toInt() / 60, it.toInt() % 60)) }
    pvt.saveError?.let { InfoField(tr("Non salvato", "Not saved"), it) }
    PrimaryField(tr("Fatto", "Done"), onClick = onDone)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PvtSetup(pvt: PvtController) {
    val c = GlTheme.colors
    if (!GlTheme.compact) Note(
        if (pvt.kind == PvtController.BATTERY) tr(
            "5 minuti, tre test di fila: PVT (2 min, tocca appena compare il numero rosso), SART (tocca a ogni cifra tranne il 3), 2-back (tocca se la lettera è uguale a quella di due prima).",
            "5 minutes, three tests in a row: PVT (2 min, tap as soon as the red number appears), SART (tap on every digit except 3), 2-back (tap if the letter matches the one two back).",
        ) else
        (if (pvt.durationS == PvtEngine.STANDARD_S) tr("3 minuti", "3 minutes") else "${pvt.durationS.roundToInt()} s") + " · " +
            tr("tocca lo schermo appena compare il numero rosso. Non anticipare.", "tap the screen as soon as the red number appears. Don't anticipate."),
    )
    pvt.notice?.let { InfoField(it) }
    if (pvt.vaultOk == false) InfoField(tr("Vault di Glance non trovato", "Glance vault not found"), tr("Controlla la cartella nelle impostazioni", "Check the folder in Settings"))
    Label(tr("Sonnolenza adesso (KSS)", "Sleepiness now (KSS)"))
    NumberRow(1..9, pvt.kss) { pvt.kss = it }
    Note(kssHint(pvt.kss))
    Label(tr("Nebbia mentale adesso", "Brain fog now"))
    NumberRow(0..10, pvt.fog) { pvt.fog = it }
    Note(fogHint(pvt.fog))
    Label(tr("Contesto (facoltativo)", "Context (optional)"))
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        CONTEXTS.forEach { (id, label) ->
            val on = id in pvt.context
            val shape = RoundedCornerShape(20.dp)
            Box(
                Modifier.clip(shape).background(if (on) c.primary.copy(alpha = 0.22f) else c.surfaceHighest)
                    .then(if (on) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
                    .clickable { if (on) pvt.context.remove(id) else pvt.context.add(id) }
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) { Text(label(), color = if (on) c.primary else c.onSurface, fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal) }
        }
    }
    val ready = pvt.kss != null && pvt.fog != null && pvt.vaultOk == true
    PrimaryField(if (ready || pvt.vaultOk != true) tr("Inizia", "Start") else tr("Scegli sonnolenza e nebbia", "Pick sleepiness and fog"), enabled = ready) { pvt.start() }
}

@Composable
private fun PvtResult(pvt: PvtController, onDone: () -> Unit) {
    val s = pvt.summary
    if (s == null) {
        InfoField(tr("Nessuno stimolo valido: niente salvato.", "No valid stimuli: nothing saved."))
    } else {
        val cmp = pvt.comparison
        ResultField(tr("TR mediano", "Median RT"), "${s.getDouble("rt_median_ms").roundToInt()} ms", cmp?.let { it.rtMedianMs to "${it.rtMedianMs.roundToInt()} ms" }, s.getDouble("rt_median_ms"), lowerIsBetter = true)
        ResultField(tr("Lapsus ≥ 355 ms", "Lapses ≥ 355 ms"), "${s.getInt("lapses_355")}", cmp?.let { it.lapses to "%.1f".format(L.locale, it.lapses) }, s.getInt("lapses_355").toDouble(), lowerIsBetter = true)
        ResultField(tr("Performance", "Performance"), "${s.getDouble("score_pct").roundToInt()}%", cmp?.let { it.scorePct to "${it.scorePct.roundToInt()}%" }, s.getDouble("score_pct"), lowerIsBetter = false)
        Note(
            tr("${s.getInt("n_stimuli")} stimoli · ${s.getInt("false_starts")} false partenze · ${s.getInt("lapses_500")} lapsus ≥ 500 ms",
                "${s.getInt("n_stimuli")} stimuli · ${s.getInt("false_starts")} false starts · ${s.getInt("lapses_500")} lapses ≥ 500 ms") + " · " +
                if (cmp != null) tr("media di ${cmp.n} sessioni, fascia ${bandLabel(cmp.band)}", "average of ${cmp.n} sessions, ${bandLabel(cmp.band)}")
                else tr("il confronto compare con 3 sessioni nella stessa fascia", "the comparison appears with 3 sessions in the same band"),
        )
        pvt.saveError?.let { InfoField(tr("Non salvato", "Not saved"), it) }
    }
    PrimaryField(tr("Fatto", "Done"), onClick = onDone)
}

/** Un esito su una riga: nome, valore, e a destra la media della fascia (verde se meglio, rosso se peggio). */
@Composable
private fun ResultField(label: String, value: String, avg: Pair<Double, String>?, current: Double, lowerIsBetter: Boolean) {
    val c = GlTheme.colors
    Field(Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, color = c.textMuted, fontSize = 14.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(value, color = c.onSurface, fontSize = 18.sp, fontWeight = FontWeight.Bold)
            if (avg != null) {
                val same = kotlin.math.abs(current - avg.first) < 1e-9
                val better = if (lowerIsBetter) current < avg.first else current > avg.first
                Text(
                    "  " + tr("media ", "avg ") + avg.second, fontSize = 13.sp, fontWeight = FontWeight.Bold,
                    color = if (same) c.textMuted else if (better) c.positive else c.negative,
                )
            }
        }
    }
}

/** Sessioni di oggi: valori a sinistra, ora e cestino a destra; eliminazione con conferma in riga. */
@Composable
private fun PvtToday(pvt: PvtController) {
    val c = GlTheme.colors
    val rows = pvt.todayRows ?: return
    if (rows.isEmpty()) return
    Label(tr("Oggi", "Today"))
    pvt.deleteError?.let { InfoField(tr("Non eliminata", "Not deleted"), it) }
    rows.forEach { r ->
        if (pvt.confirmDelete == r.key) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                InfoField(
                    tr("Eliminare la voce delle ${r.time}?", "Delete the ${r.time} entry?"), tr("Tocca qui per annullare", "Tap here to cancel"),
                    Modifier.weight(1f), onClick = { pvt.confirmDelete = null },
                )
                CheckButton { pvt.deleteSession(r) }
            }
        } else {
            Field(Modifier.fillMaxWidth()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        r.text,
                        color = c.onSurface, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(r.time, color = c.textMuted, fontSize = 14.sp)
                    Box(
                        Modifier.padding(start = 4.dp).size(40.dp).clip(CircleShape).clickable { pvt.confirmDelete = r.key },
                        contentAlignment = Alignment.Center,
                    ) { Icon(GlIcons.Delete, contentDescription = tr("Elimina", "Delete"), tint = c.textMuted, modifier = Modifier.size(22.dp)) }
                }
            }
        }
    }
}

private fun bandLabel(b: Band) = when (b) {
    Band.MORNING -> tr("mattina", "morning")
    Band.MIDDAY -> "12–15"
    Band.AFTERNOON -> "15–18"
    Band.EVENING -> tr("sera", "evening")
}

/**
 * Il test: la barra si allunga fino a riempire lo schermo (stessa molla delle righe della barra), fondo nero,
 * solo il contatore; alla fine si richiude sulla barra con il risultato. Indietro = conferma di abbandono.
 */
@Composable
fun BoxScope.PvtTestLayer(pvt: PvtController) {
    AnimatedVisibility(
        pvt.running,
        modifier = Modifier.align(Alignment.BottomCenter),
        enter = fadeIn(tween(180, delayMillis = 60)) + expandVertically(spring(dampingRatio = 0.85f, stiffness = 420f), expandFrom = Alignment.Bottom),
        exit = fadeOut(tween(100)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Bottom),
    ) {
        BackHandler(enabled = pvt.running) { pvt.askAbandon() }
        LaunchedEffect(pvt.testKey) { pvt.runFrames() }
        Box(
            Modifier.fillMaxSize().background(Color.Black).onGloballyPositioned {
                val b = it.boundsInWindow()
                pvt.layerTop = b.top
                pvt.layerHeight = b.height
            },
            contentAlignment = Alignment.Center,
        ) {
            when (val s = pvt.screen) {
                // SART: la cifra o la X visibile prendono il colore dell'esito del tocco.
                is PvtEngine.Screen.Digit -> Text("${s.digit}", color = sartColor(pvt.flash), fontSize = s.sizeSp.sp, fontWeight = FontWeight.Bold)
                PvtEngine.Screen.Mask -> MaskSymbol(sartColor(pvt.flash))
                // 2-back: la lettera prende il colore dell'esito; se è già sparita (resta 0,5 s) riappare colorata.
                is PvtEngine.Screen.Letter -> LetterText(s.letter, sartColor(pvt.flash))
                PvtEngine.Screen.Probe -> ProbeScreen(pvt)
                is PvtEngine.Screen.Intro -> IntroScreen(s.stage)
                is PvtEngine.Screen.Counter -> Text("${s.ms}", color = STIMULUS, fontSize = 96.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                is PvtEngine.Screen.Result -> Text("${s.ms}", color = FEEDBACK, fontSize = 96.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                PvtEngine.Screen.TooEarly -> Text(tr("Troppo presto", "Too early"), color = FEEDBACK, fontSize = 36.sp, fontWeight = FontWeight.Bold)
                PvtEngine.Screen.Blank -> {
                    val l = pvt.lastLetter
                    if (pvt.flash != null && l != null) LetterText(l, sartColor(pvt.flash))
                }
                else -> {}
            }
            if (pvt.confirming) ConfirmAbandon(pvt)
        }
    }
}

/** Maschera del SART: cerchio con una X (attribuita a Robertson 1997, NON verificata sul full text), stessa misura della cifra più grande. */
@Composable
private fun MaskSymbol(color: Color) {
    Canvas(Modifier.size(110.dp)) {
        val w = 6.dp.toPx()
        drawCircle(color, radius = size.minDimension / 2 - w, style = Stroke(w))
        val r = size.minDimension / 2 * 0.62f
        drawLine(color, center.copy(center.x - r, center.y - r), center.copy(center.x + r, center.y + r), w)
        drawLine(color, center.copy(center.x - r, center.y + r), center.copy(center.x + r, center.y - r), w)
    }
}

@Composable
private fun LetterText(letter: Char, color: Color) =
    Text("$letter", color = color, fontSize = 96.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)

private fun sartColor(flash: Boolean?) = when (flash) { true -> FLASH_OK; false -> FLASH_ERR; null -> Color.White }

/**
 * Domanda sul pensiero del SART: riquadro fluttuante centrato come le istruzioni (stile barra seamless). I tocchi
 * vanno al motore prima di Compose: la UI comunica dove sono i pulsanti ([PvtController.probeRects]).
 */
@Composable
private fun ProbeScreen(pvt: PvtController) {
    val c = GlTheme.colors
    val labels = listOf(
        tr("Sul compito", "On the task"),
        tr("Altrove (pensieri)", "Elsewhere (thoughts)"),
        tr("Vuota", "Blank"),
        tr("Sonnolenta", "Sleepy"),
    )
    DisposableEffect(Unit) { onDispose { pvt.probeRects.fill(null) } }
    Box(Modifier.fillMaxSize().background(c.background), contentAlignment = Alignment.Center) {
        Surface(
            Modifier.fillMaxWidth().padding(horizontal = Bar.side),
            shape = RoundedCornerShape(32.dp),
            color = c.surfaceRaised,
            shadowElevation = 10.dp,
        ) {
            Column(Modifier.fillMaxWidth().padding(8.dp), verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
                Text(
                    tr("Un attimo prima, la testa era:", "A moment ago, my mind was:"), color = c.onSurface, fontSize = 22.sp,
                    fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 8.dp, top = 8.dp, bottom = 4.dp),
                )
                labels.forEachIndexed { k, l ->
                    Box(
                        Modifier.fillMaxWidth().height(64.dp).clip(RoundedCornerShape(16.dp)).background(c.surfaceHighest)
                            .onGloballyPositioned { pvt.probeRects[k] = it.boundsInWindow() },
                        contentAlignment = Alignment.Center,
                    ) { Text(l, color = c.onSurface, fontSize = 20.sp) }
                }
            }
        }
    }
}

/**
 * Istruzioni fra un test e l'altro della batteria, nello stile seamless e con i colori del tema: riquadro fluttuante
 * al centro, righe sopra il pulsante principale «Tocca per iniziare». Si parte solo con un tocco (ovunque: i tocchi vanno al motore).
 */
@Composable
private fun IntroScreen(stage: Int) {
    val c = GlTheme.colors
    val (title, lines) = when (stage) {
        1 -> "SART" to listOf(
            tr("Tocca a ogni cifra, tranne il 3.", "Tap on every digit, except 3."),
            tr("La cifra resta un attimo, poi diventa un cerchio con la X: puoi toccare anche lì.", "The digit flashes, then turns into a circle with an X: you can still tap."),
            tr("Al tocco la cifra o la X diventano verdi se era giusto, rosse se era un 3.", "On tap the digit or X turns green if right, red if it was a 3."),
            tr("Ogni tanto una domanda: dov'era la testa?", "Now and then a question: where was your mind?"),
        )
        else -> "2-back" to listOf(
            tr("Tocca solo se la lettera è uguale a quella di due prima.", "Tap only if the letter matches the one two back."),
            tr("Al tocco la lettera diventa verde se era giusto, rossa se non lo era; rossa anche se la lasci passare.", "On tap the letter turns green if right, red if wrong; red too if you let a match pass."),
        )
    }
    // Riquadro fluttuante come la barra seamless (angoli 32, ombra 10, 16 dp dai lati), al centro dello schermo.
    Box(Modifier.fillMaxSize().background(c.background), contentAlignment = Alignment.Center) {
        Surface(
            Modifier.fillMaxWidth().padding(horizontal = Bar.side),
            shape = RoundedCornerShape(32.dp),
            color = c.surfaceRaised,
            shadowElevation = 10.dp,
        ) {
        Column(
            Modifier.fillMaxWidth().padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
        ) {
            Text(title, color = c.onSurface, fontSize = 28.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 8.dp, top = 8.dp, bottom = 4.dp))
            lines.forEach { l ->
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.surfaceHighest).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    Text(l, color = c.onSurface, fontSize = 16.sp)
                }
            }
            PrimaryField(tr("Tocca per iniziare", "Tap to start")) {}
        }
        }
    }
}

@Composable
private fun ConfirmAbandon(pvt: PvtController) {
    Column(
        Modifier.fillMaxSize().background(Color.Black).padding(horizontal = Bar.side, vertical = 24.dp),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(tr("Abbandonare il test?", "Abandon the test?"), color = Color.White, fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Text(tr("Non verrà salvato.", "It won't be saved."), color = FEEDBACK, fontSize = 16.sp, modifier = Modifier.padding(bottom = 8.dp))
        PrimaryField(tr("Continua il test", "Continue")) { pvt.continueTest() }
        Box(
            Modifier.fillMaxWidth().height(Bar.field).clip(RoundedCornerShape(16.dp)).background(Color(0xFF2A2A2A)).clickable { pvt.abandonConfirmed() },
            contentAlignment = Alignment.Center,
        ) { Text(tr("Abbandona", "Abandon"), color = Color.White, fontSize = 17.sp) }
    }
}
