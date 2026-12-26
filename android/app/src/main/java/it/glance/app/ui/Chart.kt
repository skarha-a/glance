package it.glance.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.ui.theme.GlTheme
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor

/** Un evento sul grafico. */
data class EventMark(val date: LocalDate, val color: Color, val intensity: Int?)

/** Una linea del grafico: punti con valori già scalati fra 0 e 1. */
data class ChartLine(val color: Color, val points: List<Pair<LocalDate, Double>>)

private val axisDate get() = DateTimeFormatter.ofPattern("d MMM", it.glance.app.L.locale)
private val axisDay get() = DateTimeFormatter.ofPattern("EEE", it.glance.app.L.locale)

/**
 * Grafico di confronto: più metriche sovrapposte, ognuna scalata sul proprio minimo e massimo
 * del periodo (si confrontano gli andamenti, non le unità). Tocco o trascinamento = giorno
 * evidenziato ([scrub]), i valori veri si leggono nella legenda.
 */
@Composable
fun CompareChart(
    lines: List<ChartLine>,
    from: LocalDate,
    to: LocalDate,
    scrub: LocalDate?,
    onScrub: (LocalDate?) -> Unit,
    height: Dp = 200.dp,
    modifier: Modifier = Modifier,
    /** Eventi: pallini in alto nel loro giorno, del colore dell'emozione, più grandi se più intensi. */
    events: List<EventMark> = emptyList(),
    /** Pressione lunga sul grafico (es. scegliere le metriche). */
    onLongPress: (() -> Unit)? = null,
) {
    val c = GlTheme.colors
    val measurer = rememberTextMeasurer()
    val labelStyle = TextStyle(color = c.textMuted, fontSize = 11.sp)
    val d0 = from.toEpochDay()
    val d1 = to.toEpochDay().coerceAtLeast(d0 + 1)
    val n = (d1 - d0 + 1).toFloat()
    fun dayAt(x: Float, w: Float): LocalDate = LocalDate.ofEpochDay(d0 + floor(x / w * n).toLong().coerceIn(0, d1 - d0))
    Canvas(
        modifier.fillMaxWidth().height(height + 20.dp)
            .pointerInput(d0, d1, onLongPress) {
                detectTapGestures(
                    onLongPress = onLongPress?.let { f -> { _ -> f() } },
                ) { p -> onScrub(dayAt(p.x, size.width.toFloat())) }
            }
            .pointerInput(d0, d1) {
                detectHorizontalDragGestures { change, _ -> onScrub(dayAt(change.position.x, size.width.toFloat())) }
            },
    ) {
        val w = size.width
        val plotH = size.height - 20.dp.toPx()
        fun x(d: LocalDate) = ((d.toEpochDay() - d0 + 0.5f) / n) * w
        fun y(v: Double) = (plotH * (1 - (0.08 + 0.84 * v))).toFloat()
        for (t in listOf(0.0, 0.5, 1.0)) {
            drawLine(c.chartGrid, Offset(0f, y(t)), Offset(w, y(t)), strokeWidth = 1f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 8f)))
        }
        val days = (d1 - d0).toInt()
        val marks = if (days <= 7) (0..days).map { d0 + it } else (0..4).map { d0 + (d1 - d0) * it / 4 }
        marks.forEach { e ->
            val d = LocalDate.ofEpochDay(e)
            val label = measurer.measure(d.format(if (days <= 7) axisDay else axisDate), labelStyle)
            drawText(label, topLeft = Offset((x(d) - label.size.width / 2f).coerceIn(0f, w - label.size.width), plotH + 4.dp.toPx()))
        }
        for (l in lines) {
            val pts = l.points.map { (d, v) -> Offset(x(d), y(v)) }
            drawSmooth(pts, l.color, 2.5.dp.toPx())
            if (pts.size <= 45) pts.forEach { drawCircle(l.color, 2.5.dp.toPx(), it) }
        }
        events.groupBy { it.date }.forEach { (d, list) ->
            if (d.toEpochDay() !in d0..d1) return@forEach
            var top = 0f
            list.forEach { m ->
                // 3 dp senza intensità o con 1, fino a 6 dp con 10.
                val r = (3f + 3f * ((m.intensity ?: 1) - 1) / 9f).dp.toPx()
                val at = Offset(x(d), top + r + 1.5.dp.toPx())
                drawCircle(c.surface, r + 1.5.dp.toPx(), at)
                drawCircle(m.color, r, at)
                top = at.y + r + 1.5.dp.toPx()
            }
        }
        if (scrub != null) {
            val sx = x(scrub)
            drawLine(c.outlineStrong, Offset(sx, 0f), Offset(sx, plotH), strokeWidth = 1.5.dp.toPx())
            for (l in lines) {
                val p = l.points.minByOrNull { abs(it.first.toEpochDay() - scrub.toEpochDay()) } ?: continue
                if (abs(p.first.toEpochDay() - scrub.toEpochDay()) > 3) continue
                drawCircle(c.background, 6.dp.toPx(), Offset(x(p.first), y(p.second)))
                drawCircle(l.color, 4.5.dp.toPx(), Offset(x(p.first), y(p.second)))
            }
        }
    }
}

/** Mini grafico dei riquadri: solo la linea. */
@Composable
fun Sparkline(points: List<Pair<LocalDate, Double>>, from: LocalDate, to: LocalDate, color: Color, modifier: Modifier = Modifier, height: Dp = 36.dp) {
    val d0 = from.toEpochDay()
    val n = (to.toEpochDay() - d0 + 1).coerceAtLeast(2).toFloat()
    Canvas(modifier.fillMaxWidth().height(height)) {
        if (points.isEmpty()) return@Canvas
        val lo = points.minOf { it.second }
        val hi = points.maxOf { it.second }
        val span = (hi - lo).takeIf { it > 1e-9 } ?: 1.0
        val pad = 3.dp.toPx()
        val pts = points.map { (d, v) ->
            Offset(((d.toEpochDay() - d0 + 0.5f) / n) * size.width, (pad + (size.height - 2 * pad) * (1 - (v - lo) / span)).toFloat())
        }
        if (pts.size == 1) drawCircle(color, 2.5.dp.toPx(), pts[0]) else drawSmooth(pts, color, 2.dp.toPx())
    }
}

/** Curva monotona (Steffen) come in MacroFalco: non sale né scende oltre i punti. */
private fun DrawScope.drawSmooth(pts: List<Offset>, color: Color, width: Float) {
    if (pts.size < 2) return
    val m = monotoneSlopes(pts)
    val path = Path().apply {
        moveTo(pts[0].x, pts[0].y)
        for (i in 1 until pts.size) {
            val p1 = pts[i - 1]
            val p2 = pts[i]
            val dx = p2.x - p1.x
            if (dx > 0f) cubicTo(p1.x + dx / 3f, p1.y + m[i - 1] * dx / 3f, p2.x - dx / 3f, p2.y - m[i] * dx / 3f, p2.x, p2.y)
            else lineTo(p2.x, p2.y)
        }
    }
    drawPath(path, color, style = Stroke(width = width, cap = StrokeCap.Round))
}

internal fun monotoneSlopes(pts: List<Offset>): FloatArray {
    val n = pts.size
    val s = FloatArray(n - 1) { i -> val dx = pts[i + 1].x - pts[i].x; if (dx > 0f) (pts[i + 1].y - pts[i].y) / dx else 0f }
    return FloatArray(n) { i ->
        when (i) {
            0 -> s[0]
            n - 1 -> s[n - 2]
            else -> {
                val a = s[i - 1]
                val b = s[i]
                if (a * b <= 0f) 0f else {
                    val h0 = pts[i].x - pts[i - 1].x
                    val h1 = pts[i + 1].x - pts[i].x
                    val p = (a * h1 + b * h0) / (h0 + h1)
                    Math.signum(a) * minOf(abs(a), abs(b), 0.5f * abs(p)) * 2f
                }
            }
        }
    }
}
