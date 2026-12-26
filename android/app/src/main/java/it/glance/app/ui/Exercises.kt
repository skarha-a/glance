package it.glance.app.ui

import android.Manifest
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.GlanceState
import it.glance.app.L
import it.glance.app.Nucleo
import it.glance.app.att.AttPlayer
import it.glance.app.att.AttService
import it.glance.app.att.AttSettings
import it.glance.app.att.AttSound
import it.glance.app.att.AttStatus
import it.glance.app.att.CalmSettings
import it.glance.app.att.HeartNow
import it.glance.app.att.Heartbeat
import it.glance.app.att.exerciseName
import it.glance.app.att.lungs
import it.glance.app.att.parseSounds
import it.glance.app.pvt.LocalPvt
import it.glance.app.pvt.PvtController
import it.glance.app.tr
import it.glance.app.ui.theme.GlTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.LocalDate

/** [home] cresce quando si ritocca il pulsante della scheda: si torna all'elenco. I test si aprono nella barra con [onOpen].
 *  Scheda Esercizi: l'elenco; toccandone uno, le sue impostazioni e «Inizia»; durante la sessione, solo quella. */
@Composable
fun ExercisesPage(state: GlanceState, active: Boolean, home: Int, onOpen: (String) -> Unit) {
    val c = GlTheme.colors
    val ctx = LocalContext.current
    var pick by rememberSaveable { mutableStateOf<String?>(null) }
    var settings by remember { mutableStateOf<AttSettings?>(null) }
    val calm = remember { mutableStateMapOf<String, CalmSettings>() }
    var sounds by remember { mutableStateOf<List<AttSound>?>(null) }
    // L'elenco si rilegge quando arrivano dati nuovi: i suoni li porta Syncthing.
    LaunchedEffect(state.root, state.dataset) {
        withContext(Dispatchers.IO) {
            if (settings == null) {
                settings = AttSettings.load(ctx)
                listOf("breath", "meditation").forEach { calm[it] = CalmSettings.load(ctx, it) }
            }
            sounds = parseSounds(Nucleo.attSuoni(state.root))
        }
    }
    val status = AttPlayer.status
    val running = status != null && !status.preview || AttPlayer.preparing == ""
    // La ricerca del ritmo cambia le impostazioni da sola.
    LaunchedEffect(running) { if (!running && calm.isNotEmpty()) calm["breath"] = withContext(Dispatchers.IO) { CalmSettings.load(ctx, "breath") } }
    BackHandler(active && pick != null && !running) { pick = null; AttPlayer.stop() }
    var seen by remember { mutableIntStateOf(home) }
    LaunchedEffect(home) {
        if (home != seen) {
            seen = home
            // Una sessione in corso non si tocca: si torna all'elenco quando finisce.
            if (!running) AttPlayer.stop()
            pick = null
        }
    }
    // Il permesso serve solo a vedere la notifica (pausa e ferma): con o senza, si comincia.
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { pick?.let { AttService.start(ctx, it) } }
    val start: () -> Unit = { if (Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) else pick?.let { AttService.start(ctx, it) } }
    val shown = if (running) status?.exercise ?: pick else pick
    val scroll = rememberScrollState()
    LaunchedEffect(pick, running) { scroll.scrollTo(0) }
    Column(
        Modifier.fillMaxSize().verticalScroll(scroll).statusBarsPadding().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
    ) {
        Spacer(Modifier.height(4.dp))
        Column(Modifier.padding(bottom = 4.dp)) {
            Text(tr("Esercizi", "Exercises"), color = c.onBackground, fontSize = 28.sp, fontWeight = FontWeight.Bold)
            Text(shown?.let(::exerciseName) ?: tr("scegli", "choose"), color = c.textMuted, fontSize = 14.sp)
        }
        AttPlayer.message?.let { InfoField(it, onClick = { AttPlayer.message = null }) }
        AnimatedContent(running to pick, transitionSpec = { fadeIn(tween(220, 60)) togetherWith fadeOut(tween(120)) }, label = "sessione") { (on, which) ->
            Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
                val s = settings
                val all = sounds
                when {
                    on -> if (status == null) InfoField(tr("Preparo i suoni…", "Preparing the sounds…")) else if (status.exercise == "att") Running(status) else CalmRunning(status)
                    which == null -> listOf("att", "breath", "meditation").forEach { ExerciseTile(it, state) { pick = it } }.also { Tests(state, onOpen) }
                    s == null || all == null -> InfoField(tr("Caricamento…", "Loading…"))
                    which != "att" -> {
                        CalmSetup(calm.getValue(which), all, start) { calm[which] = it; CalmSettings.save(ctx, it) }
                        InfoField(tr("Tutti gli esercizi", "All the exercises"), onClick = { pick = null })
                    }
                    all.size < 2 -> InfoField(tr("Mancano i suoni", "The sounds are missing"), tr("Li porta Syncthing dal PC: glance/suoni", "Syncthing brings them from the PC: glance/suoni"))
                    else -> {
                        InfoField(tr("Tutti gli esercizi", "All the exercises"), onClick = { pick = null; AttPlayer.stop() })
                        Setup(s, all, start) { settings = it; AttSettings.save(ctx, it) }
                    }
                }
            }
        }
        Spacer(Modifier.navigationBarsPadding().height(Bar.height + Bar.bottom + 24.dp))
    }
}

/** I test (vigilanza e attenzione), in fondo all'elenco: si aprono nella barra. */
@Composable
private fun Tests(state: GlanceState, onOpen: (String) -> Unit) {
    val pvt = LocalPvt.current
    LifecycleResumeEffect(state.locked) {
        pvt.prepare()
        onPauseOrDispose {}
    }
    Text(tr("Test", "Tests"), color = GlTheme.colors.onBackground, fontSize = 18.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 14.dp, start = 4.dp, bottom = 2.dp))
    if (state.locked) {
        InfoField(tr("Vault bloccato", "Vault locked"), tr("Sblocca dal lucchetto nella barra", "Unlock with the padlock in the bar"), onClick = { onOpen("unlock") })
        return
    }
    TestRow(GlIcons.Timer, tr("Test PVT", "PVT test"), pvt.todayCount[PvtController.PVT], tr("3 minuti", "3 minutes")) { onOpen(PvtController.PVT) }
    TestRow(GlIcons.Timer, tr("Batteria 5 min", "5-min battery"), pvt.todayCount[PvtController.BATTERY], "PVT · SART · 2-back") { onOpen(PvtController.BATTERY) }
    TestRow(GlIcons.Timer, tr("Ho sonno adesso", "I'm sleepy now"), pvt.todayCount[PvtController.SLEEPY], tr("un tocco", "one tap")) { onOpen(PvtController.SLEEPY) }
}

/** Riga di un test: a destra quanti oggi (o [idle] se nessuno). */
@Composable
private fun TestRow(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, today: Int?, idle: String, onClick: () -> Unit) {
    val c = GlTheme.colors
    Field(Modifier.fillMaxWidth(), onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, contentDescription = null, tint = c.textMuted, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(12.dp))
            Text(label, color = c.onSurface, fontSize = 15.sp, modifier = Modifier.weight(1f))
            Text(if (today == null || today == 0) idle else "$today " + tr("oggi", "today"), color = c.textMuted, fontSize = 13.sp)
        }
    }
}

/** Un esercizio nell'elenco: a cosa serve e i minuti degli ultimi 7 giorni. */
@Composable
private fun ExerciseTile(id: String, state: GlanceState, onClick: () -> Unit) {
    val c = GlTheme.colors
    val from = LocalDate.now().minusDays(6)
    val week = state.dataset?.metrics?.firstOrNull { it.id == "$id.minutes" }?.days?.tailMap(from)?.values?.sum() ?: 0.0
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = if (GlTheme.compact) 12.dp else 18.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(exerciseName(id), color = c.onSurface, fontSize = 18.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            if (week >= 1) Text(tr("${week.toInt()} min in 7 giorni", "${week.toInt()} min in 7 days"), color = c.primary, fontSize = 13.sp)
        }
        Text(
            when (id) {
                "breath" -> tr("Rallenta il respiro: calma e HRV, meglio la sera", "Slows the breath: calm and HRV, better in the evening")
                "meditation" -> tr("Attenzione sul respiro, con poche frasi", "Attention on the breath, with few words")
                else -> tr("Segui un suono fra tanti: attenzione", "Follow one sound among many: attention")
            },
            color = c.textMuted, fontSize = 14.sp,
        )
    }
}

@Composable
private fun CalmSetup(s: CalmSettings, all: List<AttSound>, start: () -> Unit, change: (CalmSettings) -> Unit) {
    val c = GlTheme.colors
    val breath = s.exercise == "breath"
    PrimaryField(tr("Inizia · ${s.shownMinutes} min", "Start · ${s.shownMinutes} min"), onClick = start)
    if (breath) {
        if (!s.searching) StepperRow(s.minutes, 1, 60, c.primary, { "$it min" }) { change(s.copy(minutes = it)) }
        if (!s.searching) StepperRow(s.rate / 5, 9, 14, c.primary, { tr("${dec(it / 2.0)} respiri al minuto", "${dec(it / 2.0)} breaths per minute") }) { change(s.copy(rate = it * 5)) }
        StepperRow(s.inhale / 5, 6, 10, c.primary, { tr("dentro ${dec(s.inSeconds)} s · fuori ${dec(s.outSeconds)} s", "in ${dec(s.inSeconds)} s · out ${dec(s.outSeconds)} s") }) { change(s.copy(inhale = it * 5)) }
        HeartOptions(s) { change(s.copy(heart = it)) }
        ToggleField(tr("Vibrazione (telefono in mano)", "Vibration (phone in hand)"), s.vibrate) { change(s.copy(vibrate = !s.vibrate)) }
        ToggleField(tr("Suono che guida", "Guide sound"), s.tone) { change(s.copy(tone = !s.tone)) }
    } else {
        StepperRow(s.minutes / 5, 1, 12, c.primary, { "${it * 5} min" }) { change(s.copy(minutes = it * 5)) }
        StepperRow(s.reminders, 0, 10, c.primary, { if (it == 1) tr("1 promemoria", "1 reminder") else tr("$it promemoria", "$it reminders") }) { change(s.copy(reminders = it)) }
    }
    ToggleField(if (breath) tr("Voce all'inizio e alla fine", "Voice at the start and end") else tr("Voce (se no, solo campane)", "Voice (otherwise only bells)"), s.words) { change(s.copy(words = !s.words)) }
    // Il sottofondo c'è solo se i suoni sono arrivati.
    val back = CalmSettings.BACKGROUNDS.filter { b -> b.isEmpty() || all.any { it.id == b } }
    SeamlessOptions(back, s.background, { when (it) { "" -> tr("Silenzio", "Silence"); "pioggia" -> tr("Pioggia", "Rain"); "fuoco" -> tr("Fuoco", "Fire"); else -> tr("Onde", "Waves") } }) { change(s.copy(background = it)) }
    if (s.words) VoiceOptions(s.voice, s.speaker, { change(s.copy(speaker = it)) }) { change(s.copy(voice = it)) }
    Text(
        if (breath) tr("A occhi chiusi, telefono in mano. Due colpetti: inspira dal naso, la vibrazione cresce. Un colpo lungo: espira, con battiti che si spengono. Se gira la testa, fermati e respira normalmente.",
            "Eyes closed, phone in hand. Two taps: breathe in through the nose, the vibration grows. One long tap: breathe out, with beats that fade. If you feel dizzy, stop and breathe normally.")
        else tr("Segui il respiro com'è. Quando ti accorgi di esserti distratto, torna al respiro: è questo l'esercizio.",
            "Follow the breath as it is. When you notice the mind has wandered, come back: that is the exercise."),
        color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 4.dp, vertical = 4.dp),
    )
}

/** Il battito del bracciale: o si segue, o no; a parte, la ricerca del ritmo di partenza. */
@Composable
private fun HeartOptions(s: CalmSettings, onChange: (String) -> Unit) {
    val c = GlTheme.colors
    ToggleField(tr("Segui il mio cuore (bracciale)", "Follow my heart (band)"), s.heart == "follow") { onChange(if (s.heart == "follow") "off" else "follow") }
    ToggleField(tr("Trova il mio ritmo (11 min, una volta)", "Find my pace (11 min, once)"), s.searching) { onChange(if (s.searching) "follow" else "search") }
    val text = when (s.heart) {
        "follow" -> tr("Parte dal ritmo scelto qui sopra e si adatta da solo: si sposta dove il cuore risponde di più.", "Starts from the pace chosen above and adapts by itself: it moves to where the heart responds most.")
        "search" -> tr("Prova cinque ritmi per due minuti ciascuno. Quello a cui il cuore risponde di più diventa il tuo ritmo di partenza.", "Tries five paces for two minutes each. The one your heart responds to most becomes your starting pace.")
        else -> return
    }
    Text(text, color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 4.dp))
}

/** Il cuore durante il respiro: battiti al minuto, onda dell'ultimo minuto e quanto varia; o perché non arriva. */
@Composable
private fun HeartPanel(h: HeartNow) {
    val c = GlTheme.colors
    val state = AttPlayer.heartbeat?.state ?: Heartbeat.State.Asking
    if (h.bpm == null) {
        Text(
            when (state) {
                Heartbeat.State.NoApp -> tr("Gadgetbridge non c'è: niente battito", "Gadgetbridge is missing: no heartbeat")
                Heartbeat.State.NoBand -> tr("Nessun bracciale Garmin nei dati di Gadgetbridge", "No Garmin band in Gadgetbridge's data")
                Heartbeat.State.Silent -> tr("Il battito non arriva. In Gadgetbridge il bracciale dev'essere collegato, con l'API Intent BLE accesa nelle sue impostazioni per sviluppatori.",
                    "No heartbeat coming in. In Gadgetbridge the band must be connected, with the BLE Intent API turned on in its developer settings.")
                Heartbeat.State.On -> tr("Battito perso, aspetto…", "Heartbeat lost, waiting…")
                Heartbeat.State.Asking -> tr("Cerco il battito…", "Looking for the heartbeat…")
            },
            color = c.textMuted, fontSize = 14.sp, textAlign = TextAlign.Center,
        )
        return
    }
    val follows = h.wave != null && h.sync >= 0.5
    if (h.beats.size > 2) Canvas(Modifier.fillMaxWidth().height(64.dp)) {
        val (low, high) = h.beats.minOf { it.second } to h.beats.maxOf { it.second }
        val span = maxOf(high - low, 6.0)
        val end = h.beats.last().first
        val path = Path()
        h.beats.forEachIndexed { i, (t, v) ->
            val x = size.width * (1 - ((end - t) / 60).toFloat())
            val y = size.height * (1 - ((v - (low + high) / 2) / span + 0.5).toFloat())
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        drawPath(path, if (follows) c.primary else c.textMuted, style = Stroke(2.dp.toPx(), join = StrokeJoin.Round, cap = StrokeCap.Round))
    }
    Text(
        tr("${h.bpm.toInt()} battiti al minuto", "${h.bpm.toInt()} beats per minute") + (h.wave?.let { tr(" · varia di ${dec(it)}", " · varies by ${dec(it)}") } ?: ""),
        color = if (follows) c.primary else c.onSurface, fontSize = 15.sp,
    )
    if (h.wave != null) Text(if (follows) tr("il cuore segue il respiro", "the heart follows the breath") else tr("il cuore non segue ancora il respiro", "the heart isn't following the breath yet"), color = c.textMuted, fontSize = 13.sp)
}

private fun dec(v: Double) = "%.1f".format(if (L.en) java.util.Locale.ENGLISH else java.util.Locale.ITALIAN, v)

@Composable
private fun VoiceOptions(voice: String, speaker: String, onSpeaker: (String) -> Unit, onChange: (String) -> Unit) {
    SeamlessOptions(listOf("heart", "bella"), speaker, { tr("Voce ", "Voice ") + it.replaceFirstChar(Char::uppercase) }, onSpeaker)
    SeamlessOptions(listOf("", "it", "en"), voice, { when (it) { "it" -> tr("In italiano", "In Italian"); "en" -> tr("In inglese", "In English"); else -> tr("Come l'app", "Like the app") } }, onChange)
}

/** Respiro e meditazione in corso: il cerchio che segue il respiro (fermo nella meditazione), tempo, pausa e ferma. */
@Composable
private fun CalmRunning(s: AttStatus) {
    val c = GlTheme.colors
    val breaths = AttPlayer.breaths
    val time by produceState(0.0, breaths) { while (true) withFrameNanos { value = AttPlayer.clock() } }
    val inhale by remember(breaths) { derivedStateOf { lungs(breaths, time)?.second } }
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.fillMaxWidth().height(280.dp), contentAlignment = Alignment.Center) {
            // Si legge il tempo solo nel disegno: niente ricomposizioni a ogni fotogramma.
            Canvas(Modifier.size(260.dp)) {
                val v = if (breaths.isEmpty()) 0.35f else (lungs(breaths, time)?.first ?: 0.0).toFloat()
                val r = size.minDimension / 2
                drawCircle(c.primary.copy(alpha = 0.12f), r)
                drawCircle(c.primary.copy(alpha = 0.55f), r * (0.28f + 0.72f * v))
            }
            Text(
                when { s.paused -> tr("in pausa", "paused"); inhale == true -> tr("inspira", "breathe in"); inhale == false -> tr("espira", "breathe out"); else -> "" },
                color = c.onSurface, fontSize = 18.sp, fontWeight = FontWeight.Bold,
            )
        }
        s.heart?.let { HeartPanel(it) }
        Clock(s)
        Buttons(s)
    }
}

@Composable
private fun Setup(s: AttSettings, all: List<AttSound>, start: () -> Unit, change: (AttSettings) -> Unit) {
    val c = GlTheme.colors
    val ctx = LocalContext.current
    var more by remember { mutableStateOf(false) }
    PrimaryField(tr("Inizia · ${s.minutes} min", "Start · ${s.minutes} min"), onClick = start)
    SeamlessOptions(AttSettings.LEVELS.indices.toList(), s.level, { levelName(it) }) { i ->
        val l = AttSettings.LEVELS[i]
        change(s.copy(sounds = l.first, hold = l.second, switch = l.third))
    }
    StepperRow(s.minutes / 3, 1, 20, c.primary, { "${it * 3} min" }) { change(s.copy(minutes = it * 3)) }
    StepperRow(s.sounds, 2, 20, c.primary, { "$it " + tr("suoni", "sounds") }) { change(s.copy(sounds = it)) }
    SeamlessOptions(listOf(true, false), s.headphones, { if (it) tr("Cuffie", "Headphones") else tr("Casse", "Speakers") }) { change(s.copy(headphones = it)) }

    Header(tr("Altre impostazioni", "More settings"), "", more) { more = !more }
    AnimatedVisibility(more) {
        Column(verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
            StepperRow(s.hold / 5, 1, 12, c.primary, { tr("${it * 5} s per suono", "${it * 5} s per sound") }) { change(s.copy(hold = it * 5)) }
            StepperRow(s.switch, 2, 20, c.primary, { tr("poi un cambio ogni $it s", "then a switch every $it s") }) { change(s.copy(switch = it)) }
            StepperRow(s.boost / 3, 0, 4, c.primary, { if (it == 0) tr("Suono detto: come gli altri", "Named sound: like the others") else tr("Suono detto: +${it * 3} dB", "Named sound: +${it * 3} dB") }) { change(s.copy(boost = it * 3)) }
            if (!s.headphones) StepperRow(s.speakers / 5, 2, 14, c.primary, { tr("Casse a ${it * 5}°", "Speakers at ${it * 5}°") }) { change(s.copy(speakers = it * 5)) }
            ToggleField(tr("Razze e specie cambiano durante la sessione", "Breeds and species change during the session"), s.vary) { change(s.copy(vary = !s.vary)) }
            ToggleField(tr("La voce spiega l'esercizio", "The voice explains the exercise"), s.intro) { change(s.copy(intro = !s.intro)) }
            VoiceOptions(s.voice, s.speaker, { change(s.copy(speaker = it)) }) { change(s.copy(voice = it)) }
        }
    }
    Text(tr("Suoni · tocca per a caso, sempre, mai", "Sounds · tap for random, always, never"), color = c.textMuted, fontSize = 13.sp, modifier = Modifier.padding(top = 8.dp, start = 4.dp))
    all.forEach { x -> SoundRow(x, s) { change(s.cycle(x.id)) } }
}

private fun levelName(i: Int) = when (i) {
    0 -> tr("Facile", "Easy")
    1 -> tr("Medio", "Medium")
    2 -> tr("Difficile", "Hard")
    3 -> tr("Più diff.", "Harder")
    else -> tr("Estremo", "Extreme")
}

@Composable
private fun Header(label: String, note: String, open: Boolean, onClick: () -> Unit) {
    val c = GlTheme.colors
    Field(Modifier.fillMaxWidth(), highlighted = open, onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, color = c.onSurface, fontSize = 15.sp, fontWeight = if (open) FontWeight.Bold else FontWeight.Normal, modifier = Modifier.weight(1f))
            Text(note, color = c.textMuted, fontSize = 13.sp)
            Icon(GlIcons.ExpandMore, contentDescription = null, tint = c.textMuted, modifier = Modifier.size(20.dp))
        }
    }
}

/** Una categoria: nome, a caso / sempre / mai, e l'ascolto (10 secondi) a destra. */
@Composable
private fun SoundRow(x: AttSound, s: AttSettings, onCycle: () -> Unit) {
    val c = GlTheme.colors
    val ctx = LocalContext.current
    val always = x.id in s.always
    val never = x.id in s.never
    val status = AttPlayer.status
    val here = AttPlayer.preparing == x.id || status?.preview == true && status.sounds.firstOrNull()?.id == x.id
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Field(Modifier.weight(1f), highlighted = always, onClick = onCycle) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val kind = if (here) status?.sounds?.firstOrNull()?.kind.orEmpty() else ""
                Text(
                    (if (L.en) x.en else x.it) + if (kind.isNotEmpty()) " · $kind" else "",
                    color = if (never) c.textMuted else c.onSurface, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                )
                Text(
                    if (always) tr("sempre", "always") else if (never) tr("mai", "never") else tr("a caso", "random"),
                    color = if (always) c.primary else c.textMuted, fontSize = 13.sp, fontWeight = if (always) FontWeight.Bold else FontWeight.Normal,
                )
            }
        }
        Round(if (here) GlIcons.Stop else GlIcons.Play, if (here) tr("Ferma", "Stop") else tr("Ascolta", "Listen"), here) {
            if (here) AttPlayer.stop() else AttPlayer.start(ctx, s, x.id)
        }
    }
}

@Composable
private fun Round(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, on: Boolean, size: androidx.compose.ui.unit.Dp = Bar.field, onClick: () -> Unit) {
    val c = GlTheme.colors
    Box(Modifier.size(size).clip(CircleShape).background(if (on) c.primary else c.surfaceHighest).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = label, tint = if (on) c.onPrimary else c.onSurface)
    }
}

private fun clock(s: Double) = s.toInt().coerceAtLeast(0).let { "%d:%02d".format(it / 60, it % 60) }

/** La sessione in corso: parte, suono da seguire, tempo, pausa e ferma, e tutti i suoni che ci sono. */
@Composable
private fun Running(s: AttStatus) {
    val c = GlTheme.colors
    val now = s.target?.let { s.sounds.getOrNull(it) }
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            when (s.phase) {
                "switching" -> tr("Alternanza · cambia in fretta", "Switching · move quickly")
                "divided" -> tr("Divisa · tutti insieme", "Divided · all together")
                else -> tr("Selettiva · un suono alla volta", "Selective · one sound at a time")
            },
            color = c.textMuted, fontSize = 14.sp,
        )
        AnimatedContent(now, transitionSpec = { fadeIn(tween(250)) togetherWith fadeOut(tween(150)) }, label = "suono") { x ->
            Column(Modifier.fillMaxWidth().height(96.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Text(
                    x?.name ?: if (s.phase == "divided") tr("Tutti i suoni", "All the sounds") else "…",
                    color = c.onSurface, fontSize = 30.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                if (!x?.kind.isNullOrEmpty()) Text(x.kind, color = c.primary, fontSize = 17.sp, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Clock(s)
        Buttons(s)
    }
    s.sounds.forEachIndexed { i, x ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(if (i == s.target) c.primary else c.outline))
            Spacer(Modifier.width(10.dp))
            Text(x.name, color = if (i == s.target) c.primary else c.onSurface, fontSize = 14.sp, fontWeight = if (i == s.target) FontWeight.Bold else FontWeight.Normal)
            Spacer(Modifier.width(8.dp))
            Text(x.kind, color = c.textMuted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun Clock(s: AttStatus) = Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    val c = GlTheme.colors
    val part by animateFloatAsState((s.seconds / s.total.coerceAtLeast(1.0)).toFloat().coerceIn(0f, 1f), tween(250), label = "tempo")
    Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(c.track)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(part).background(c.primary))
    }
    Row(Modifier.fillMaxWidth()) {
        Text(clock(s.seconds), color = c.textMuted, fontSize = 14.sp, modifier = Modifier.weight(1f))
        if (s.paused) Text(tr("in pausa", "paused"), color = c.primary, fontSize = 14.sp, fontWeight = FontWeight.Bold)
        Text(clock(s.total), color = c.textMuted, fontSize = 14.sp, modifier = Modifier.weight(1f), textAlign = TextAlign.End)
    }
}

@Composable
private fun Buttons(s: AttStatus) {
    Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
        Round(if (s.paused) GlIcons.Play else GlIcons.Pause, if (s.paused) tr("Riprendi", "Resume") else tr("Pausa", "Pause"), true, 64.dp) { AttPlayer.pause(!s.paused) }
        Round(GlIcons.Stop, tr("Ferma", "Stop"), false, 64.dp) { AttPlayer.stop() }
    }
}
