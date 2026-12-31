package it.glance.app.ui

import it.glance.app.tr
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.ui.theme.GlTheme
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * Misure della barra (seamless design di MacroFalco): 64 dp, angoli 32, 16 dp dai lati, 10 dal fondo.
 * Modalità compatta (Temi): barra 52, pulsanti 44, icone 22, campi 44, righe più fitte.
 */
object Bar {
    val height: Dp @Composable get() = if (GlTheme.compact) 52.dp else 64.dp
    val field: Dp @Composable get() = if (GlTheme.compact) 44.dp else 52.dp
    val rowGap: Dp @Composable get() = if (GlTheme.compact) 4.dp else 8.dp
    val button: Dp @Composable get() = if (GlTheme.compact) 44.dp else 48.dp
    val icon: Dp @Composable get() = if (GlTheme.compact) 22.dp else 24.dp
    val side = 16.dp
    val bottom = 10.dp
}

/**
 * Barra fluttuante in fondo. Quello che si apre ([open] != null) cresce **sopra** la riga dei
 * pulsanti, dentro la stessa superficie; la riga dei pulsanti resta ferma. Velo sul contenuto:
 * un tocco fuori chiude.
 */
@Composable
fun BoxScope.SeamlessBar(
    open: String?,
    onDismiss: () -> Unit,
    /** Titolo della pagina aperta (nascosto in modalità compatta) e freccia indietro a destra. */
    title: (String) -> String? = { null },
    onBack: (() -> Unit)? = null,
    rows: @Composable ColumnScope.(String) -> Unit,
    /** Seconda riga, sopra quella dei pulsanti: compare e sparisce con la scheda a cui serve. */
    extraVisible: Boolean = false,
    extra: @Composable () -> Unit = {},
    buttons: @Composable RowScope.() -> Unit,
) {
    val c = GlTheme.colors
    if (open != null) {
        Box(
            Modifier.fillMaxSize().background(c.scrim)
                .clickable(remember { MutableInteractionSource() }, indication = null, onClick = onDismiss),
        )
    }
    Surface(
        modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
            // Mai sotto la barra di stato: se le righe sono tante, scorrono (sotto).
            .statusBarsPadding().navigationBarsPadding().imePadding()
            .padding(start = Bar.side, end = Bar.side, bottom = Bar.bottom),
        shape = RoundedCornerShape(32.dp),
        color = c.surfaceRaised,
        shadowElevation = 10.dp,
    ) {
        Column {
            AnimatedContent(
                targetState = open,
                transitionSpec = {
                    (fadeIn(tween(180, delayMillis = 60)) togetherWith fadeOut(tween(100)))
                        .using(SizeTransform(clip = true) { _, _ -> spring(dampingRatio = 0.85f, stiffness = 420f) })
                },
                label = "barra",
                // Le righe prendono al massimo lo spazio che resta: la riga dei pulsanti resta sempre visibile.
                modifier = Modifier.weight(1f, fill = false),
            ) { key ->
                if (key != null) {
                    Column(
                        // Si parte dal fondo (la riga principale, es. nome con ✓, è in basso); si scorre verso l'alto.
                        Modifier.fillMaxWidth().verticalScroll(rememberScrollState(), reverseScrolling = true).padding(start = 8.dp, end = 8.dp, top = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(Bar.rowGap),
                    ) {
                        if (onBack != null) {
                            // Intestazione della riga che compare: titolo a sinistra, indietro a destra.
                            Row(Modifier.fillMaxWidth().height(40.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    if (GlTheme.compact) "" else title(key).orEmpty(), color = c.textMuted, fontSize = 13.sp,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 8.dp),
                                )
                                Box(
                                    Modifier.size(40.dp).clip(CircleShape).focusProperties { canFocus = false }.clickable(onClick = onBack),
                                    contentAlignment = Alignment.Center,
                                ) { Icon(GlIcons.Back, contentDescription = "Indietro", tint = c.textMuted, modifier = Modifier.size(22.dp)) }
                            }
                        }
                        rows(key)
                    }
                }
            }
            AnimatedVisibility(
                extraVisible,
                enter = fadeIn(tween(180, delayMillis = 60)) + expandVertically(spring(dampingRatio = 0.85f, stiffness = 420f), expandFrom = Alignment.Bottom),
                exit = fadeOut(tween(100)) + shrinkVertically(spring(dampingRatio = 1f, stiffness = 520f), shrinkTowards = Alignment.Bottom),
            ) { Box(Modifier.padding(start = 8.dp, end = 8.dp, top = 8.dp)) { extra() } }
            Row(Modifier.fillMaxWidth().height(Bar.height).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, content = buttons)
        }
    }
}

/** Pulsante della barra: icona tonda (48 dp), acceso con il colore principale quando ha aperto qualcosa. */
@Composable
fun RowScope.BarButton(icon: ImageVector, label: String, selected: Boolean = false, badge: String? = null, onClick: () -> Unit) {
    val c = GlTheme.colors
    Box(Modifier.weight(1f).height(Bar.height), contentAlignment = Alignment.Center) {
        Box(
            Modifier.size(Bar.button).clip(CircleShape)
                .background(if (selected) c.primary.copy(alpha = 0.22f) else Color.Transparent)
                // Niente fuoco da tastiera: altrimenti il primo pulsante resta "acceso" e Invio lo attiva.
                .focusProperties { canFocus = false }
                .clickable(onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = label, tint = if (selected) c.primary else c.textMuted, modifier = Modifier.size(Bar.icon))
        }
        if (badge != null && !GlTheme.compact) {
            Text(
                badge, fontSize = 10.sp, fontWeight = FontWeight.Bold, color = if (selected) c.primary else c.textMuted,
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 2.dp),
            )
        }
    }
}

/** Campo di una riga: stessa forma e sfondo dei campi dei moduli; evidenziato col colore principale. */
@Composable
fun Field(
    modifier: Modifier = Modifier,
    highlighted: Boolean = false,
    onClick: (() -> Unit)? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val c = GlTheme.colors
    val shape = RoundedCornerShape(16.dp)
    Box(
        modifier.height(Bar.field).clip(shape)
            .background(if (highlighted) c.primary.copy(alpha = 0.22f) else c.surfaceHighest)
            .then(if (highlighted) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 14.dp),
        contentAlignment = Alignment.CenterStart,
        content = content,
    )
}

/** Riga di sola lettura (anche i vuoti e gli avvisi sono righe). */
@Composable
fun InfoField(text: String, detail: String? = null, modifier: Modifier = Modifier.fillMaxWidth(), onClick: (() -> Unit)? = null) {
    val c = GlTheme.colors
    Field(modifier, onClick = onClick) {
        Column {
            Text(text, color = c.onSurface, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail != null && !GlTheme.compact) Text(detail, color = c.textMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Scelte affiancate su una riga, della stessa larghezza, quella attuale evidenziata. */
@Composable
fun <T> SeamlessOptions(options: List<T>, selected: T, label: (T) -> String, onPick: (T) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        options.forEach { o ->
            Field(Modifier.weight(1f), highlighted = o == selected, onClick = { onPick(o) }) {
                BasicText(
                    label(o),
                    style = TextStyle(color = GlTheme.colors.onSurface, fontWeight = if (o == selected) FontWeight.Bold else FontWeight.Normal),
                    maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = 15.sp, stepSize = 0.5.sp),
                    modifier = Modifier.align(Alignment.Center),
                )
            }
        }
    }
}

/** ✓ tondo evidenziato in fondo alla riga (salva / conferma). */
@Composable
fun CheckButton(enabled: Boolean = true, onClick: () -> Unit) {
    val c = GlTheme.colors
    Box(
        Modifier.size(Bar.field).clip(CircleShape).background(if (enabled) c.primary else c.surfaceHighest)
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(GlIcons.Check, contentDescription = tr("Conferma", "Confirm"), tint = if (enabled) c.onPrimary else c.textMuted)
    }
}

/** Acceso/spento come riga-campo: evidenziato quando è acceso. */
@Composable
fun ToggleField(label: String, on: Boolean, modifier: Modifier = Modifier.fillMaxWidth(), onToggle: () -> Unit) {
    Field(modifier, highlighted = on, onClick = onToggle) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, color = GlTheme.colors.onSurface, fontSize = 15.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, modifier = Modifier.weight(1f))
            Text(if (on) tr("Sì", "Yes") else "No", color = if (on) GlTheme.colors.primary else GlTheme.colors.textMuted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/**
 * Contatore ‹ valore › su una riga. Trascinando in orizzontale sul valore si scorre veloce
 * (un passo ogni 14 dp). Il riempimento mostra il valore nella scala.
 */
@Composable
fun StepperRow(value: Int, min: Int, max: Int, color: Color, label: (Int) -> String, onChange: (Int) -> Unit) {
    val c = GlTheme.colors
    val stepPx = with(LocalDensity.current) { 14.dp.toPx() }
    var drag by remember { mutableStateOf(0f) }
    val current by rememberUpdatedState(value)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Field(Modifier.width(64.dp), onClick = if (value > min) ({ onChange(value - 1) }) else null) {
            Text("‹", color = if (value > min) c.onSurface else c.outline, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
        }
        val shape = RoundedCornerShape(16.dp)
        Box(
            Modifier.weight(1f).height(Bar.field).clip(shape).background(c.surfaceHighest)
                .pointerInput(min, max) {
                    detectHorizontalDragGestures(onDragStart = { drag = 0f }) { ch, dx ->
                        ch.consume()
                        drag += dx
                        val steps = (drag / stepPx).toInt()
                        if (steps != 0) {
                            drag -= steps * stepPx
                            onChange((current + steps).coerceIn(min, max))
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            val frac = if (max > min) (value - min).toFloat() / (max - min) else 0f
            Box(Modifier.align(Alignment.CenterStart).fillMaxWidth(if (value == 0 && min == 0) 0f else frac.coerceAtLeast(0.04f)).fillMaxHeight().background(color.copy(alpha = 0.28f)))
            Text(label(value), color = c.onSurface, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }
        Field(Modifier.width(64.dp), onClick = if (value < max) ({ onChange(value + 1) }) else null) {
            Text("›", color = if (value < max) c.onSurface else c.outline, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
        }
    }
}

/** Giorno: ‹ valore ›, non oltre oggi. */
@Composable
fun DateRow(date: LocalDate, onChange: (LocalDate) -> Unit) {
    val c = GlTheme.colors
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Field(Modifier.width(64.dp), onClick = { onChange(date.minusDays(1)) }) {
            Text("‹", color = c.onSurface, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
        }
        Field(Modifier.weight(1f)) {
            val today = LocalDate.now()
            val label = when (date) {
                today -> tr("Oggi", "Today")
                today.minusDays(1) -> tr("Ieri", "Yesterday")
                else -> date.format(DateTimeFormatter.ofPattern("EEE d MMM", it.glance.app.L.locale))
            }
            Text(label, color = c.onSurface, fontSize = 15.sp, modifier = Modifier.align(Alignment.Center))
        }
        val canNext = date < LocalDate.now()
        Field(Modifier.width(64.dp), onClick = if (canNext) ({ onChange(date.plusDays(1)) }) else null) {
            Text("›", color = if (canNext) c.onSurface else c.outline, fontSize = 22.sp, modifier = Modifier.align(Alignment.Center))
        }
    }
}

/** Campo di testo in una riga-campo, con il suggerimento quando è vuoto. */
@Composable
fun TextFieldIn(
    value: String,
    onValue: (String) -> Unit,
    hint: String,
    modifier: Modifier,
    keyboard: KeyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
    onDone: () -> Unit,
) {
    val c = GlTheme.colors
    Field(modifier) {
        if (value.isEmpty()) Text(hint, color = c.textMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        BasicTextField(
            value, onValue,
            singleLine = true,
            textStyle = TextStyle(color = c.onSurface, fontSize = 16.sp),
            cursorBrush = SolidColor(c.primary),
            keyboardOptions = keyboard,
            keyboardActions = KeyboardActions(onDone = { onDone() }),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/**
 * Riga di pulsanti numerati della stessa larghezza (scale 1–10, KSS 1–9, nebbia 0–10): un tocco sceglie,
 * quello scelto è evidenziato col colore principale. Stanno in larghezza anche in modalità compatta.
 */
@Composable
fun NumberRow(range: IntRange, value: Int?, onPick: (Int) -> Unit) {
    val c = GlTheme.colors
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(if (GlTheme.compact) 3.dp else 4.dp)) {
        range.forEach { n ->
            val on = n == value
            val shape = RoundedCornerShape(12.dp)
            Box(
                Modifier.weight(1f).height(Bar.field).clip(shape)
                    .background(if (on) c.primary.copy(alpha = 0.22f) else c.surfaceHighest)
                    .then(if (on) Modifier.border(1.5.dp, c.primary, shape) else Modifier)
                    .clickable { onPick(n) },
                contentAlignment = Alignment.Center,
            ) {
                BasicText(
                    "$n",
                    style = TextStyle(color = if (on) c.primary else c.onSurface, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal),
                    maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = 16.sp, stepSize = 0.5.sp),
                )
            }
        }
    }
}

/** Pulsante principale a tutta larghezza (es. «Inizia», «Fatto»): campo pieno del colore principale. */
@Composable
fun PrimaryField(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    val c = GlTheme.colors
    Box(
        Modifier.fillMaxWidth().height(Bar.field).clip(RoundedCornerShape(16.dp))
            .background(if (enabled) c.primary else c.surfaceHighest).clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Text(text, color = if (enabled) c.onPrimary else c.textMuted, fontSize = 17.sp, fontWeight = FontWeight.Bold) }
}
