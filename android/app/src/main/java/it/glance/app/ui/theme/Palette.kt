package it.glance.app.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance

/**
 * Colori di base di un tema, presi dalla palette ufficiale del tema.
 * Tutto il resto (superfici, bordi, colori dei nutrienti, grafici…) viene derivato da qui in [GlColors].
 */
data class ThemePalette(
    val background: Color,
    val foreground: Color,
    val muted: Color,
    val accent: Color,
    val red: Color,
    val orange: Color,
    val yellow: Color,
    val green: Color,
    val cyan: Color,
    val blue: Color,
    val purple: Color,
)

data class ThemeDef(
    val id: String,
    val name: String,
    val isDark: Boolean,
    val palette: ThemePalette,
    /** Da dove viene la palette (mostrato in Info e in docs/THEMES.md). */
    val source: String,
)

/** Tutti i colori usati dall'interfaccia. Nessun colore deve esistere fuori da qui. */
data class GlColors(
    val isDark: Boolean,
    val background: Color,
    val surface: Color,
    val surfaceRaised: Color,
    val surfaceHighest: Color,
    val onBackground: Color,
    val onSurface: Color,
    val textMuted: Color,
    val outline: Color,
    val outlineStrong: Color,
    val primary: Color,
    val onPrimary: Color,
    val primaryContainer: Color,
    val onPrimaryContainer: Color,
    val secondary: Color,
    val onSecondary: Color,
    val calories: Color,
    val protein: Color,
    val fat: Color,
    val carbs: Color,
    val alcohol: Color,
    val positive: Color,
    val warning: Color,
    val negative: Color,
    val onNegative: Color,
    val scaleWeight: Color,
    val trendWeight: Color,
    val expenditure: Color,
    val chartGrid: Color,
    val chartBand: Color,
    val track: Color,
    val keypadKey: Color,
    val keypadKeyText: Color,
    val scrim: Color,
    /** Colori per le icone vettoriali degli alimenti (riempimento, dettaglio, ombra). */
    val iconPalette: List<Color>,
)

private fun contentOn(bg: Color, palette: ThemePalette): Color {
    // Testo sopra un colore pieno: il colore del tema che contrasta di più.
    val a = palette.background
    val b = palette.foreground
    return if (contrast(bg, a) >= contrast(bg, b)) a else b
}

fun contrast(a: Color, b: Color): Double {
    val la = a.luminance() + 0.05
    val lb = b.luminance() + 0.05
    return if (la > lb) la / lb else lb / la
}

fun ThemeDef.toColors(): GlColors {
    val p = palette
    val bg = p.background
    val fg = p.foreground
    val step = if (isDark) 0.06f else 0.035f
    val surface = lerp(bg, fg, step)
    val raised = lerp(bg, fg, step * 2)
    val highest = lerp(bg, fg, step * 3)
    return GlColors(
        isDark = isDark,
        background = bg,
        surface = surface,
        surfaceRaised = raised,
        surfaceHighest = highest,
        onBackground = fg,
        onSurface = fg,
        textMuted = p.muted,
        outline = lerp(bg, fg, 0.18f),
        outlineStrong = lerp(bg, fg, 0.35f),
        primary = p.accent,
        onPrimary = contentOn(p.accent, p),
        primaryContainer = lerp(bg, p.accent, 0.25f),
        onPrimaryContainer = fg,
        secondary = p.cyan,
        onSecondary = contentOn(p.cyan, p),
        calories = p.blue,
        protein = p.red,
        fat = p.yellow,
        carbs = p.green,
        alcohol = p.purple,
        positive = p.green,
        warning = p.orange,
        negative = p.red,
        onNegative = contentOn(p.red, p),
        scaleWeight = p.green,
        trendWeight = p.purple,
        expenditure = p.orange,
        chartGrid = lerp(bg, fg, 0.12f),
        chartBand = lerp(bg, p.orange, 0.3f),
        track = lerp(bg, fg, 0.1f),
        keypadKey = raised,
        keypadKeyText = fg,
        scrim = bg.copy(alpha = 0.6f),
        iconPalette = listOf(p.red, p.orange, p.yellow, p.green, p.cyan, p.blue, p.purple, fg, p.muted),
    )
}
