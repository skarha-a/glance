package it.glance.app.widget

import android.content.ContentProvider
import android.content.ContentValues
import android.content.pm.PackageManager
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Bundle
import it.glance.app.Unlocks

/**
 * Riga "Valori" del launcher: il launcher legge la domanda corrente con
 * `query` e manda − + ✓ Sì No con `call`. Protetto dal permesso di firma
 * `it.glance.app.permission.QUICK`: solo app firmate con la stessa chiave (il launcher) lo usano.
 *
 * Colonne: state (ask | done | locked | empty), name, day ("ieri", "mer 11", ""), hint,
 * kind (number | percent | yesno | scale), value (testo), index, total.
 *
 * Con il percorso `/unlocks` (riga "Sblocchi" del launcher): state (ok | noaccess), count (sblocchi di oggi).
 */
class QuickProvider : ContentProvider() {
    override fun onCreate() = true

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, args: Array<out String>?, sort: String?): Cursor {
        if (uri.path == "/unlocks") {
            val n = context?.let { Unlocks.today(it) }
            return MatrixCursor(arrayOf("state", "count")).apply { addRow(arrayOf<Any>(if (n == null) "noaccess" else "ok", n ?: 0)) }
        }
        val c = MatrixCursor(COLUMNS)
        val ctx = context ?: return c
        when (val s = Quick.state(ctx)) {
            is Quick.State.Asking -> s.ask.let { a ->
                c.addRow(arrayOf<Any>("ask", a.def.shownName, a.day, a.def.shownHint, a.def.kind, a.shown, a.index, a.total))
            }
            is Quick.State.Done -> c.addRow(arrayOf<Any>("done", "", "", "", "", "", s.total, s.total))
            Quick.State.Locked -> c.addRow(arrayOf<Any>("locked", "", "", "", "", "", 0, 0))
            Quick.State.Empty -> c.addRow(arrayOf<Any>("empty", "", "", "", "", "", 0, 0))
        }
        c.setNotificationUri(ctx.contentResolver, Quick.URI)
        return c
    }

    /** method = minus | plus | ok | yes | no → Bundle("error" = "" se va bene). */
    override fun call(method: String, arg: String?, extras: Bundle?): Bundle {
        val ctx = context ?: return Bundle()
        // `call` non è coperto da readPermission/writePermission: il controllo va fatto qui.
        if (ctx.checkCallingOrSelfPermission(PERMISSION) != PackageManager.PERMISSION_GRANTED) {
            throw SecurityException("manca $PERMISSION")
        }
        val err = Quick.act(ctx, method)
        Quick.changed(ctx)
        return Bundle().apply { putString("error", err) }
    }

    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, args: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?) = 0

    companion object {
        const val PERMISSION = "it.glance.app.permission.QUICK"
        val COLUMNS = arrayOf("state", "name", "day", "hint", "kind", "value", "index", "total")
    }
}
