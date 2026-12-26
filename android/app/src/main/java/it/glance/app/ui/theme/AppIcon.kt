package it.glance.app.ui.theme

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration

/**
 * Icona del launcher che segue il tema. Ogni tema ha un activity-alias nel manifest (".Icona_<id>",
 * generati da icon/make_icon.py) con il filtro LAUNCHER; se ne tiene abilitato uno solo.
 *
 * Disattivare l'alias da cui è partita l'app ne chiude il task, quindi il cambio si fa quando l'utente
 * esce ([sync], da MainActivity). Con "Automatico" vale il tema del momento in cui si esce.
 */
object AppIcon {
    private const val KEY_APPLIED = "app_icon_theme"
    private const val ORIGINAL = "macrofalco-dark"   // abilitata nel manifest

    private fun alias(context: Context, themeId: String) =
        ComponentName(context.packageName, "it.glance.app.Icona_" + themeId.replace('-', '_'))

    fun sync(context: Context) {
        val night = (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        val wanted = ThemePrefs(context).choice.value.resolve(night).id
        val prefs = context.getSharedPreferences("ui", Context.MODE_PRIVATE)
        val applied = prefs.getString(KEY_APPLIED, ORIGINAL)!!
        if (wanted == applied) return
        val pm = context.packageManager
        val target = alias(context, wanted)
        // un tema senza icona generata (aggiunto dopo l'ultimo make_icon.py) lascia quella che c'è
        if (runCatching { pm.getActivityInfo(target, PackageManager.MATCH_DISABLED_COMPONENTS) }.isFailure) return
        // prima abilita la nuova, poi disabilita le altre: l'app non resta mai senza icona nel launcher
        pm.setComponentEnabledSetting(target, PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP)
        Themes.all.filter { it.id != wanted }.forEach {
            val c = alias(context, it.id)
            if (pm.getComponentEnabledSetting(c) != PackageManager.COMPONENT_ENABLED_STATE_DISABLED)
                runCatching { pm.setComponentEnabledSetting(c, PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP) }
        }
        prefs.edit().putString(KEY_APPLIED, wanted).apply()
    }
}
