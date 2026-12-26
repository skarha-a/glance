package it.glance.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf

val LocalGlColors = staticCompositionLocalOf<GlColors> { error("GlColors non fornito: usare GlanceTheme") }

/** Modalità compatta (Altro › Temi): righe su un solo livello e spaziature ridotte dove c'è spazio da recuperare. */
val LocalCompact = staticCompositionLocalOf { false }

/** Accesso breve ai colori del tema: `GlTheme.colors.protein`. */
object GlTheme {
    val colors: GlColors
        @Composable get() = LocalGlColors.current
    val compact: Boolean
        @Composable get() = LocalCompact.current
}

/** Scelta del tema: segue il sistema (con una coppia chiaro/scuro) oppure un tema fisso. */
data class ThemeChoice(
    val followSystem: Boolean = true,
    val fixedId: String = Themes.macroFalcoDark.id,
    val lightId: String = Themes.macroFalcoLight.id,
    val darkId: String = Themes.macroFalcoDark.id,
    val compact: Boolean = false,
) {
    fun resolve(systemDark: Boolean): ThemeDef {
        val id = when {
            !followSystem -> fixedId
            systemDark -> darkId
            else -> lightId
        }
        return Themes.byId(id) ?: if (systemDark) Themes.macroFalcoDark else Themes.macroFalcoLight
    }
}

/** Ogni slot di Material viene dal tema: nessun colore di default di Material resta visibile. */
fun GlColors.toMaterial(): ColorScheme {
    val base = if (isDark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = primary,
        onPrimary = onPrimary,
        primaryContainer = primaryContainer,
        onPrimaryContainer = onPrimaryContainer,
        inversePrimary = primary,
        secondary = secondary,
        onSecondary = onSecondary,
        secondaryContainer = surfaceRaised,
        onSecondaryContainer = onSurface,
        tertiary = alcohol,
        onTertiary = background,
        tertiaryContainer = surfaceRaised,
        onTertiaryContainer = onSurface,
        background = background,
        onBackground = onBackground,
        surface = surface,
        onSurface = onSurface,
        surfaceVariant = surfaceRaised,
        onSurfaceVariant = textMuted,
        surfaceTint = primary,
        inverseSurface = onSurface,
        inverseOnSurface = background,
        error = negative,
        onError = onNegative,
        errorContainer = surfaceRaised,
        onErrorContainer = negative,
        outline = outlineStrong,
        outlineVariant = outline,
        scrim = scrim,
        surfaceBright = surfaceHighest,
        surfaceContainer = surface,
        surfaceContainerHigh = surfaceRaised,
        surfaceContainerHighest = surfaceHighest,
        surfaceContainerLow = surface,
        surfaceContainerLowest = background,
        surfaceDim = background,
        primaryFixed = primaryContainer,
        primaryFixedDim = primaryContainer,
        onPrimaryFixed = onPrimaryContainer,
        onPrimaryFixedVariant = onPrimaryContainer,
        secondaryFixed = surfaceRaised,
        secondaryFixedDim = surfaceRaised,
        onSecondaryFixed = onSurface,
        onSecondaryFixedVariant = textMuted,
        tertiaryFixed = surfaceRaised,
        tertiaryFixedDim = surfaceRaised,
        onTertiaryFixed = onSurface,
        onTertiaryFixedVariant = textMuted,
    )
}

@Composable
fun GlanceTheme(choice: ThemeChoice, content: @Composable () -> Unit) {
    val theme = choice.resolve(isSystemInDarkTheme())
    val colors = remember(theme.id) { theme.toColors() }
    CompositionLocalProvider(LocalGlColors provides colors, LocalCompact provides choice.compact) {
        MaterialTheme(colorScheme = colors.toMaterial(), content = content)
    }
}
