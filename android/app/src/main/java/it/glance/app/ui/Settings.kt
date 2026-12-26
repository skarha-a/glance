package it.glance.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import it.glance.app.GlanceState
import it.glance.app.L
import it.glance.app.tr
import it.glance.app.ui.theme.GlTheme
import it.glance.app.ui.theme.ThemePrefs
import it.glance.app.ui.theme.Themes
import kotlinx.coroutines.launch

/**
 * Impostazioni generali, nelle righe della barra (pulsante con l'ingranaggio). Le voci con delle
 * scelte aprono la loro pagina al posto di questa; l'ingranaggio torna indietro di un passo.
 */
@Composable
fun SettingsRows(state: GlanceState, prefs: it.glance.app.DashPrefs, themePrefs: ThemePrefs, onOpen: (String) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val choice = themePrefs.choice.value
    var confirmLock by remember { mutableStateOf(false) }
    val themeName = if (choice.followSystem) tr("Automatico", "Automatic") else Themes.byId(choice.fixedId)?.name ?: "—"

    if (confirmLock) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            InfoField(tr("Bloccare il vault?", "Lock the vault?"), tr("Al prossimo avvio serve la password", "The password is needed on next start"), Modifier.weight(1f))
            CheckButton { scope.launch { state.lockNow(); confirmLock = false } }
        }
    } else if (!state.locked) {
        InfoField(tr("Blocca il vault", "Lock the vault"), tr("Dimentica la chiave su questo telefono", "Forget the key on this phone"), onClick = { confirmLock = true })
    }
    InfoField(tr("Cambia password", "Change password"), tr("Stesse chiavi: il PC continua a scrivere", "Same keys: the PC keeps writing"), onClick = { onOpen("settings/password") })
    InfoField(
        tr("Tempo al PC: app e siti", "PC time: apps and sites"),
        tr("Positivi, neutri, negativi · ", "Positive, neutral, negative · ") + "${state.dataset?.pcApps?.size ?: 0}",
        onClick = { onOpen("settings/pccats") },
    )
    // Serve il vault aperto: i grafici del PC arrivano da lì.
    if (!state.locked) ToggleField(tr("Grafici sincronizzati con il PC", "Charts synced with the PC"), prefs.synced) { prefs.syncCharts(!prefs.synced) }
    InfoField(tr("Cartella", "Folder"), state.base, onClick = { onOpen("settings/folder") })
    InfoField(tr("Tema", "Theme"), themeName, onClick = { onOpen("settings/theme") })
    ToggleField(tr("Modalità compatta", "Compact mode"), choice.compact) { themePrefs.update(choice.copy(compact = !choice.compact)) }
    SeamlessOptions(listOf(false, true), L.en, { if (it) "English" else "Italiano" }) { L.set(ctx, it) }
}

/** Temi: elenco di righe-campo; il primo segue il sistema. */
@Composable
fun ThemeRows(themePrefs: ThemePrefs, onDone: () -> Unit) {
    val choice = themePrefs.choice.value
    val maxH = LocalConfiguration.current.screenHeightDp.dp * 0.6f
    Column(Modifier.fillMaxWidth().heightIn(max = maxH).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        Field(Modifier.fillMaxWidth(), highlighted = choice.followSystem, onClick = { themePrefs.update(choice.copy(followSystem = true)); onDone() }) {
            Text(tr("Automatico (chiaro / scuro del sistema)", "Automatic (system light / dark)"), color = GlTheme.colors.onSurface, fontWeight = if (choice.followSystem) FontWeight.Bold else FontWeight.Normal)
        }
        Themes.all.forEach { t ->
            val on = !choice.followSystem && choice.fixedId == t.id
            Field(Modifier.fillMaxWidth(), highlighted = on, onClick = { themePrefs.update(choice.copy(followSystem = false, fixedId = t.id)); onDone() }) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    listOf(t.palette.background, t.palette.accent, t.palette.green, t.palette.orange).forEach {
                        Box(Modifier.size(14.dp).clip(CircleShape).background(it).border(1.dp, GlTheme.colors.outline, CircleShape))
                        Spacer(Modifier.width(4.dp))
                    }
                    Spacer(Modifier.width(8.dp))
                    Text(t.name, color = GlTheme.colors.onSurface, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal)
                }
            }
        }
    }
}

/** Cartella condivisa di Syncthing (contiene glance/, macrofalco/, ankidata/). */
@Composable
fun FolderRows(state: GlanceState, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    var path by remember { mutableStateOf(state.base) }
    // La nuova cartella si rilegge tutta (qualche secondo): intanto lo si dice e ✓ resta spento.
    var busy by remember { mutableStateOf(false) }
    fun submit() {
        if (path.isBlank() || busy) return
        busy = true
        scope.launch { state.setBase(path); busy = false; onDone() }
    }
    if (!GlTheme.compact) InfoField(tr("Cartella condivisa", "Shared folder"), tr("Deve contenere glance/, macrofalco/, ankidata/", "Must contain glance/, macrofalco/, ankidata/"))
    if (busy) InfoField(tr("Lettura della cartella…", "Reading the folder…"))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        TextFieldIn(path, { path = it }, "/sdcard/syncthing/share", Modifier.weight(1f)) { submit() }
        CheckButton(enabled = path.isNotBlank() && !busy) { submit() }
    }
}

/** Nuova password del vault: due campi e ✓. */
@Composable
fun PasswordRows(state: GlanceState, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    var p1 by remember { mutableStateOf("") }
    var p2 by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val ok = p1.length >= 8 && p1 == p2 && !busy
    fun submit() {
        if (p1 != p2) { error = tr("Le password non coincidono", "Passwords do not match"); return }
        if (p1.length < 8) { error = tr("Minimo 8 caratteri", "At least 8 characters"); return }
        busy = true
        scope.launch {
            val e = state.changePassword(p1)
            busy = false
            if (e.isEmpty()) onDone() else error = e
        }
    }
    if (state.locked) {
        InfoField(tr("Vault bloccato", "Vault locked"), tr("Sbloccalo prima di cambiare password", "Unlock it before changing the password"))
        return
    }
    if (error != null) InfoField(tr("Password non cambiata", "Password not changed"), error)
    if (busy) InfoField(tr("Cifratura…", "Encrypting…"))
    val keyboard = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done)
    PasswordField(p1, { p1 = it; error = null }, tr("Nuova password", "New password"), keyboard, focus = true) { submit() }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) { PasswordField(p2, { p2 = it; error = null }, tr("Ripeti la password", "Repeat the password"), keyboard) { submit() } }
        CheckButton(enabled = ok) { submit() }
    }
}

@Composable
private fun PasswordField(value: String, onValue: (String) -> Unit, hint: String, keyboard: KeyboardOptions, focus: Boolean = false, onDone: () -> Unit) {
    val c = GlTheme.colors
    val requester = remember { androidx.compose.ui.focus.FocusRequester() }
    if (focus) androidx.compose.runtime.LaunchedEffect(Unit) { runCatching { requester.requestFocus() } }
    Field(Modifier.fillMaxWidth()) {
        if (value.isEmpty()) Text(hint, color = c.textMuted)
        androidx.compose.foundation.text.BasicTextField(
            value, onValue, singleLine = true,
            textStyle = androidx.compose.ui.text.TextStyle(color = c.onSurface, fontSize = 16.sp),
            cursorBrush = androidx.compose.ui.graphics.SolidColor(c.primary),
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = keyboard,
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { onDone() }),
            modifier = Modifier.fillMaxWidth().then(if (focus) Modifier.focusRequester(requester) else Modifier),
        )
    }
}

/**
 * Categorie delle app del PC e dei siti: per ogni app vista negli ultimi 30 giorni (dalle più usate)
 * si sceglie positiva (↑, es. Anki), neutra (·) o negativa (↓); poi i siti visti nel browser
 * (`web:<sito>`, ricavati dal titolo della finestra), la cui scelta vince su quella del browser.
 */
@Composable
fun PcCategoryRows(state: GlanceState) {
    val c = GlTheme.colors
    val scope = rememberCoroutineScope()
    val all = state.dataset?.pcApps.orEmpty()
    val (sites, apps) = all.partition { it.app.startsWith("web:") }
    val maxH = LocalConfiguration.current.screenHeightDp.dp * 0.6f
    if (state.locked) { InfoField(tr("Vault bloccato", "Vault locked"), tr("Sbloccalo per vedere le app", "Unlock it to see the apps")); return }
    if (all.isEmpty()) { InfoField(tr("Nessuna app", "No apps"), tr("Il tracker del PC non ha ancora dati", "The PC tracker has no data yet")); return }
    Column(Modifier.fillMaxWidth().heightIn(max = maxH).verticalScroll(rememberScrollState(), reverseScrolling = true), verticalArrangement = Arrangement.spacedBy(Bar.rowGap)) {
        val section: @Composable (String) -> Unit = { t -> Text(t, color = c.textMuted, fontSize = 13.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = 4.dp, top = 4.dp)) }
        if (sites.isNotEmpty()) section(tr("App", "Apps"))
        (apps + sites).forEach { a ->
            if (a === sites.firstOrNull()) section(tr("Siti (dal titolo della finestra del browser) · vincono sul browser", "Sites (from the browser window title) · override the browser"))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(Modifier.weight(1f)) {
                    Column {
                        Text(friendlyApp(a.app), color = c.onSurface, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (!GlTheme.compact) Text(
                            "%.1f h".format(L.locale, a.hours) + if (a.app.startsWith("web:")) "" else " · " + a.app, color = c.textMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                listOf("good" to "↑", "neutral" to "·", "bad" to "↓").forEach { (cat, glyph) ->
                    val on = a.category == cat
                    val col: Color = when (cat) { "good" -> c.positive; "bad" -> c.negative; else -> c.textMuted }
                    Box(
                        Modifier.size(Bar.field - 8.dp).clip(CircleShape)
                            .background(if (on) col.copy(alpha = 0.28f) else c.surfaceHighest)
                            .then(if (on) Modifier.border(1.5.dp, col, CircleShape) else Modifier)
                            .clickable { if (!on) scope.launch { state.setPcCategory(a.app, cat) } },
                        contentAlignment = Alignment.Center,
                    ) { Text(glyph, color = if (on) col else c.textMuted, fontSize = 18.sp, fontWeight = FontWeight.Bold) }
                }
            }
        }
    }
}

/** "org.kde.dolphin" → "Dolphin"; "firefox" → "Firefox". */
private fun friendlyApp(app: String): String =
    if (app.startsWith("web:")) app.removePrefix("web:")
    else app.substringAfterLast('.').replace('-', ' ').replaceFirstChar { it.uppercase() }

/** Password del vault: campo nella riga sopra la barra, ✓ in fondo ("Fatto" sulla tastiera salva). */
@Composable
fun UnlockRows(state: GlanceState, onDone: () -> Unit) {
    val scope = rememberCoroutineScope()
    var pw by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    fun submit() {
        if (pw.isEmpty() || busy) return
        busy = true
        scope.launch {
            val e = state.unlock(pw)
            busy = false
            if (e.isEmpty()) onDone() else error = e
        }
    }
    if (error != null) InfoField(tr("Non sbloccato", "Not unlocked"), error)
    if (busy) InfoField(tr("Sblocco…", "Unlocking…"))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            PasswordField(pw, { pw = it; error = null }, tr("Password del vault di Glance", "Glance vault password"),
                KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done), focus = true) { submit() }
        }
        CheckButton(enabled = pw.isNotEmpty() && !busy) { submit() }
    }
}
