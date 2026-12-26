package it.glance.app.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import it.glance.app.MainActivity
import it.glance.app.R
import it.glance.app.tr

/**
 * Widget per la home : chiede in ordine i valori
 * personali non ancora inseriti per oggi (per le metriche "del giorno prima", quello di ieri).
 * − valore + ✓ per numeri e scale, Sì / No per i sì-no; confermato uno, passa al successivo.
 *
 * Misura dall'altezza data dal launcher: < 80 dp ultracompatto (una riga di testo, 43 dp),
 * da 80 compatto (due righe), da 120 normale (con il promemoria della scala).
 */
class QuickWidget : AppWidgetProvider() {

    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        background { ids.forEach { render(ctx, mgr, it) } }
    }

    override fun onAppWidgetOptionsChanged(ctx: Context, mgr: AppWidgetManager, id: Int, options: Bundle) {
        background { render(ctx, mgr, id) }
    }

    override fun onReceive(ctx: Context, intent: Intent) {
        val action = intent.action ?: return
        if (!action.startsWith(PREFIX)) return super.onReceive(ctx, intent)
        val asked = intent.getStringExtra(EXTRA_KEY)
        background {
            handle(ctx, action.removePrefix(PREFIX), asked)
            // Il valore vale per tutti i widget (e per il launcher): si ridisegnano tutti.
            refreshAll(ctx)
        }
    }

    /** Il lavoro (decifrare, scrivere) fuori dal thread principale, tenendo vivo il receiver. */
    private fun background(work: () -> Unit) {
        val pending = goAsync()
        Thread {
            try {
                work()
            } finally {
                pending.finish()
            }
        }.start()
    }

    companion object {
        private const val PREFIX = "it.glance.app.widget."
        private const val EXTRA_KEY = "key"
        private const val H_COMPACT = 80f
        private const val H_NORMAL = 120f

        /** Ridisegna tutti i widget (chiamato anche dall'app e dal provider dopo un salvataggio). */
        fun refreshAll(ctx: Context) {
            val mgr = AppWidgetManager.getInstance(ctx)
            val ids = mgr.getAppWidgetIds(ComponentName(ctx, QuickWidget::class.java))
            ids.forEach { render(ctx, mgr, it) }
        }

        private fun handle(ctx: Context, action: String, asked: String?) {
            Quick.act(ctx, action, asked)
            runCatching { ctx.contentResolver.notifyChange(Quick.URI, null) }
        }

        private fun size(mgr: AppWidgetManager, id: Int): SizeF {
            val o = mgr.getAppWidgetOptions(id)
            val sizes = if (Build.VERSION.SDK_INT >= 33) o.getParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, SizeF::class.java)
            else @Suppress("DEPRECATION") o.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES)
            sizes?.firstOrNull()?.let { return it }
            return SizeF(o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250).toFloat(), o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 43).toFloat())
        }

        /** Pulsante del widget: porta anche la domanda mostrata ([asked]), vedi [Quick.act]. */
        private fun pi(ctx: Context, id: Int, action: String, code: Int, asked: String): PendingIntent {
            val i = Intent(ctx, QuickWidget::class.java).setAction(PREFIX + action).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
                .putExtra(EXTRA_KEY, asked)
            return PendingIntent.getBroadcast(ctx, id * 10 + code, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }

        fun render(ctx: Context, mgr: AppWidgetManager, id: Int) {
            val h = size(mgr, id).height
            val layout = when {
                h >= H_NORMAL -> R.layout.widget_normal
                h >= H_COMPACT -> R.layout.widget_compact
                else -> R.layout.widget_ultra
            }
            val v = RemoteViews(ctx.packageName, layout)
            val open = PendingIntent.getActivity(ctx, id, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            v.setOnClickPendingIntent(R.id.root, open)
            val controls = listOf(R.id.minus, R.id.value, R.id.plus, R.id.ok, R.id.no, R.id.yes)
            when (val st = Quick.state(ctx)) {
                is Quick.State.Asking -> {
                    val ask = st.ask
                    val d = ask.def
                    val forDay = if (ask.day.isEmpty()) "" else " · " + ask.day
                    v.setTextViewText(R.id.name, d.shownName + if (layout == R.layout.widget_ultra) "" else forDay)
                    if (layout != R.layout.widget_ultra) v.setTextViewText(R.id.progress, "${ask.index}/${ask.total}")
                    if (layout == R.layout.widget_normal) {
                        v.setViewVisibility(R.id.hint, if (d.shownHint.isEmpty()) View.GONE else View.VISIBLE)
                        v.setTextViewText(R.id.hint, d.shownHint)
                    }
                    val asked = Quick.keyOf(ask)
                    val yesNo = d.kind == "yesno"
                    listOf(R.id.minus, R.id.value, R.id.plus, R.id.ok).forEach { v.setViewVisibility(it, if (yesNo) View.GONE else View.VISIBLE) }
                    listOf(R.id.no, R.id.yes).forEach { v.setViewVisibility(it, if (yesNo) View.VISIBLE else View.GONE) }
                    v.setTextViewText(R.id.value, ask.shown)
                    v.setTextViewText(R.id.yes, tr("Sì", "Yes"))
                    v.setOnClickPendingIntent(R.id.minus, pi(ctx, id, "minus", 1, asked))
                    v.setOnClickPendingIntent(R.id.plus, pi(ctx, id, "plus", 2, asked))
                    v.setOnClickPendingIntent(R.id.ok, pi(ctx, id, "ok", 3, asked))
                    v.setOnClickPendingIntent(R.id.no, pi(ctx, id, "no", 4, asked))
                    v.setOnClickPendingIntent(R.id.yes, pi(ctx, id, "yes", 5, asked))
                }
                else -> {
                    val msg = when (st) {
                        Quick.State.Locked -> tr("Glance: apri l'app per sbloccare", "Glance: open the app to unlock")
                        Quick.State.Empty -> tr("Glance: nessuna metrica", "Glance: no metrics")
                        else -> tr("Valori di oggi inseriti ✓", "Today's values entered ✓")
                    }
                    v.setTextViewText(R.id.name, msg)
                    controls.forEach { v.setViewVisibility(it, View.GONE) }
                    if (layout != R.layout.widget_ultra) v.setTextViewText(R.id.progress, "")
                    if (layout == R.layout.widget_normal) v.setViewVisibility(R.id.hint, View.GONE)
                }
            }
            mgr.updateAppWidget(id, v)
        }
    }
}
