package it.glance.app.ui.theme

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Preferenza del tema, solo su questo dispositivo (è una scelta di interfaccia, non un dato da sincronizzare).
 */
class ThemePrefs(context: Context) {
    private val prefs = context.getSharedPreferences("ui", Context.MODE_PRIVATE)
    private val state = MutableStateFlow(load())
    val choice: StateFlow<ThemeChoice> = state.asStateFlow()

    private fun load() = ThemeChoice(
        followSystem = prefs.getBoolean(KEY_FOLLOW, true),
        fixedId = prefs.getString(KEY_FIXED, null) ?: Themes.macroFalcoDark.id,
        lightId = prefs.getString(KEY_LIGHT, null) ?: Themes.macroFalcoLight.id,
        darkId = prefs.getString(KEY_DARK, null) ?: Themes.macroFalcoDark.id,
        compact = prefs.getBoolean(KEY_COMPACT, false),
    )

    fun update(choice: ThemeChoice) {
        prefs.edit()
            .putBoolean(KEY_FOLLOW, choice.followSystem)
            .putString(KEY_FIXED, choice.fixedId)
            .putString(KEY_LIGHT, choice.lightId)
            .putString(KEY_DARK, choice.darkId)
            .putBoolean(KEY_COMPACT, choice.compact)
            .apply()
        state.value = choice
    }

    private companion object {
        const val KEY_FOLLOW = "theme_follow_system"
        const val KEY_FIXED = "theme_fixed"
        const val KEY_LIGHT = "theme_light"
        const val KEY_DARK = "theme_dark"
        const val KEY_COMPACT = "compact"
    }
}
