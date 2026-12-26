package it.glance.app

import it.glance.app.tr
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.content.pm.ActivityInfo
import android.content.pm.ApplicationInfo
import android.view.MotionEvent
import android.view.WindowManager
import androidx.compose.runtime.CompositionLocalProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import it.glance.app.pvt.LocalPvt
import it.glance.app.pvt.PvtController
import android.os.Environment
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import it.glance.app.ui.BarButton
import it.glance.app.ui.Dashboard
import it.glance.app.ui.GlIcons
import it.glance.app.ui.InfoField
import it.glance.app.ui.SeamlessBar
import it.glance.app.ui.theme.AppIcon
import it.glance.app.ui.theme.GlTheme
import it.glance.app.ui.theme.GlanceTheme
import it.glance.app.ui.theme.ThemePrefs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

class MainActivity : ComponentActivity() {
    /** PVT-B: pagina della barra e test a schermo intero in questa activity (docs/PIANO.md). */
    private lateinit var pvt: PvtController

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        L.load(this)
        it.glance.app.att.Heartbeat.cleanUp(applicationContext)
        pvt = PvtController(applicationContext, lifecycleScope)
        pvt.onRunning = { on -> pvtWindow(on) }
        debugPvt(intent)
        val themePrefs = ThemePrefs(this)
        val dashPrefs = DashPrefs(this)
        val state = GlanceState(applicationContext)
        // Dati dell'ultima volta già nel primo fotogramma: la cache (piccola) si legge in parallelo
        // e la si aspetta al massimo mezzo secondo, intanto resta lo splash di sistema.
        if (Environment.isExternalStorageManager()) {
            val t0 = System.nanoTime()
            val pre = lifecycleScope.async(Dispatchers.IO) { state.readCache() }
            state.applyCache(runBlocking { withTimeoutOrNull(500) { pre.await() } })
            android.util.Log.i("GlanceTempi", "cache all'avvio: ${state.dataset != null} in ${(System.nanoTime() - t0) / 1_000_000} ms")
        }
        setContent {
            val choice by themePrefs.choice.collectAsStateWithLifecycle()
            GlanceTheme(choice) { CompositionLocalProvider(LocalPvt provides pvt) { Root(state, dashPrefs, themePrefs) } }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        debugPvt(intent)
    }

    /**
     * Solo nelle build di debug: `--ei pvt_durata_s N` apre la pagina del PVT con un test di N secondi (5–600);
     * `--es test_apri batteria|sonno|pvt` apre quella pagina (con `--ei batteria_pvt_s N` il PVT della batteria dura N s).
     */
    private fun debugPvt(intent: Intent?) {
        val debuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (!debuggable || pvt.running) return
        val s = intent?.getIntExtra("pvt_durata_s", 0) ?: 0
        if (s in 5..600) {
            pvt.done()
            pvt.durationS = s.toDouble()
            pvt.openRequest = "pvt"
        }
        val b = intent?.getIntExtra("batteria_pvt_s", 0) ?: 0
        if (b in 5..600) pvt.batteryPvtS = b.toDouble()
        intent?.getStringExtra("test_apri")?.takeIf { it in PvtController.PAGES }?.let { pvt.done(); pvt.openRequest = it }
    }

    /** Durante il test i tocchi vanno al motore con il loro istante, prima di Compose. */
    override fun dispatchTouchEvent(ev: MotionEvent): Boolean =
        if (::pvt.isInitialized && pvt.onTouch(ev)) true else super.dispatchTouchEvent(ev)

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (::pvt.isInitialized) pvt.onFocus(hasFocus)
    }

    override fun onStop() {
        super.onStop()
        // App in background durante il test: abbandonato.
        if (::pvt.isInitialized) pvt.onStop()
    }

    /** Finestra del test: immersiva, schermo sempre acceso, orientamento bloccato (una rotazione ricreerebbe l'activity). */
    private fun pvtWindow(on: Boolean) {
        val c = WindowCompat.getInsetsController(window, window.decorView)
        if (on) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_LOCKED
            c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            c.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            c.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    // Icona del tema: si cambia all'uscita (Home/recenti), perché disattivare l'alias di partenza chiude il task.
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        AppIcon.sync(this)
    }

    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing && !isChangingConfigurations) AppIcon.sync(this)
    }
}

@Composable
private fun Root(state: GlanceState, dashPrefs: DashPrefs, themePrefs: ThemePrefs) {
    val scope = rememberCoroutineScope()
    var access by remember { mutableStateOf(Environment.isExternalStorageManager()) }
    // A ogni ritorno nell'app: ricontrolla il permesso e rilegge i dati (Syncthing può averli aggiornati).
    // Durante il test PVT nessuna rilettura: il controllo ogni 8 s si ferma e riparte alla fine.
    val pvtRunning = LocalPvt.current.running
    LifecycleResumeEffect(pvtRunning) {
        access = Environment.isExternalStorageManager()
        val watcher = if (access && !pvtRunning) scope.launch { state.warmStart(); state.refreshIfStale(); state.watch() } else null
        if (pvtRunning) android.util.Log.i("GlancePvt", "controllo delle cartelle sospeso")
        onPauseOrDispose { watcher?.cancel() }
    }
    if (access) Dashboard(state, dashPrefs, themePrefs) else AccessScreen()
}

/** Primo avvio: serve l'accesso a tutti i file per leggere le cartelle di Syncthing. */
@Composable
private fun AccessScreen() {
    val ctx = LocalContext.current
    Box(Modifier.fillMaxSize().background(GlTheme.colors.background)) {
        SeamlessBar(
            open = "access",
            onDismiss = {},
            rows = {
                InfoField(tr("Glance legge le cartelle di Syncthing", "Glance reads the Syncthing folders"), "/sdcard/syncthing/share: glance, macrofalco, ankidata")
                InfoField(tr("Serve l'accesso a tutti i file", "All files access is needed"), "Tocca la cartella qui sotto · nessun accesso a internet")
            },
        ) {
            BarButton(GlIcons.Folder, "Consenti accesso", selected = true) {
                ctx.startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:${ctx.packageName}")))
            }
        }
    }
}
