package it.glance.app.att

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import it.glance.app.L
import it.glance.app.Nucleo
import it.glance.app.baseOf
import it.glance.app.deviceIdOf
import it.glance.app.tr
import kotlin.concurrent.thread
import org.json.JSONObject
import java.util.Locale

/**
 * Suona la sessione: chiede i campioni al nucleo e li dà ad Android. Una sola per volta e fuori dall'activity, così
 * continua a schermo spento ([AttService] tiene vivo il processo). Le funzioni si chiamano dal thread principale.
 */
object AttPlayer {
    var status by mutableStateOf<AttStatus?>(null)
        private set
    /** Categoria che si sta preparando all'ascolto, "" = una sessione, null = niente. */
    var preparing by mutableStateOf<String?>(null)
        private set
    /** Ultimo messaggio (finita, errore). */
    var message by mutableStateOf<String?>(null)

    private val main = Handler(Looper.getMainLooper())
    private var run: Run? = null
    /** In pausa perché un'altra app ha preso l'audio: riparte da sola quando lo lascia. */
    private var yielded = false

    /** Respiri della sessione in corso (vuoto se non è respiro lento). */
    var breaths by mutableStateOf<List<Breath>>(emptyList())
        private set

    /** Il collegamento con il bracciale, se l'esercizio usa il battito. */
    var heartbeat by mutableStateOf<Heartbeat?>(null)
        private set

    /** Secondo che si sta sentendo, e quando lo si è misurato. */
    @Volatile private var heard = 0.0
    @Volatile private var heardAt = 0L

    /** Secondo della sessione che si sente adesso: va avanti anche fra una misura e l'altra. */
    fun clock(): Double = heard + if (run?.paused != false) 0.0 else ((System.nanoTime() - heardAt) / 1e9).coerceIn(0.0, 0.3)

    private class Run(val app: Context, val preview: Boolean, val vibrate: Boolean, val calm: CalmSettings?, val onEnd: () -> Unit) {
        @Volatile var stop = false
        @Volatile var paused = false
    }

    val busy get() = run != null

    /** [only] = ascolto di una categoria; [onEnd] quando finisce o si ferma, comunque vada. */
    fun start(ctx: Context, settings: AttSettings, only: String = "", onEnd: () -> Unit = {}) =
        begin(ctx, only, false, null, onEnd) { root, device, lang -> Nucleo.attAvvia(root, device, settings.toJson(), only, lang) }

    fun start(ctx: Context, settings: CalmSettings, onEnd: () -> Unit) =
        begin(ctx, "", settings.exercise == "breath" && settings.vibrate, settings, onEnd) { root, device, lang -> Nucleo.calmaAvvia(root, device, settings.toJson(), lang) }

    /** [build] prepara la sessione nel nucleo: "" o l'errore. */
    private fun begin(ctx: Context, only: String, vibrate: Boolean, calm: CalmSettings?, onEnd: () -> Unit, build: (String, String, String) -> String) {
        stop()
        val app = ctx.applicationContext
        val r = Run(app, only.isNotEmpty(), vibrate, calm, onEnd)
        run = r
        preparing = only
        message = null
        yielded = false
        val (root, device, lang) = Triple(baseOf(app) + "/glance", deviceIdOf(app), if (L.en) "en" else "it")
        thread(name = "att") { play(r) { build(root, device, lang) } }
    }

    fun pause(on: Boolean) {
        val r = run ?: return
        r.paused = on
        yielded = false
        Nucleo.attPausa(on)
        // In pausa il bracciale non misura.
        if (on) heartbeat?.stop() else heartbeat?.start()
        status = status?.copy(paused = on)
    }

    fun stop() {
        run?.stop = true
        run = null
        status = null
        preparing = null
        breaths = emptyList()
        heartbeat?.stop()
        heartbeat = null
    }

    private fun play(r: Run, build: () -> String) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO)
        // Una sessione alla volta anche se quella di prima sta ancora scrivendo il diario.
        synchronized(this) {
            var end: String? = null
            if (!r.stop) {
                val t0 = System.nanoTime()
                val err = build()
                Log.i("GlanceAtt", "pronta in ${(System.nanoTime() - t0) / 1_000_000} ms ${err.ifEmpty { "ok" }}")
                end = if (err.isNotEmpty()) tr("Non partito: ", "Not started: ") + err else runCatching { stream(r) }.getOrElse { tr("Audio: ", "Audio: ") + it.message }
            }
            val heart = if (!r.stop && r.calm?.searching == true) found(r) else null
            if (heart != null) end = heart
            val saved = Nucleo.attFerma()
            if (saved.isNotEmpty()) end = tr("Sessione non registrata: ", "Session not recorded: ") + saved
            main.post {
                if (end != null) message = end
                if (run === r) stop()
                r.onEnd()
            }
        }
    }

    /** Fine della ricerca del ritmo: lo mette nelle impostazioni e dice com'è andata. */
    private fun found(r: Run): String {
        val o = Nucleo.cuoreEsito().takeIf { it.isNotEmpty() }?.let(::JSONObject)
        if (o == null || o.isNull("best")) return tr("Ritmo non trovato: i battiti arrivati non bastano. Riprova con il bracciale un po' più stretto e il braccio fermo.",
            "Pace not found: not enough heartbeats came in. Try again with the band a little tighter and your arm still.")
        val best = o.getInt("best")
        CalmSettings.save(r.app, CalmSettings.load(r.app, "breath").copy(rate = best, heart = "follow"))
        val w = o.getJSONArray("waves")
        val num = { v: Double -> "%.1f".format(if (L.en) Locale.ENGLISH else Locale.ITALIAN, v) }
        val list = (0 until w.length()).joinToString("  ") { i -> w.getJSONArray(i).let { "${num(it.getInt(0) / 10.0)} → ${num(it.getDouble(1))}" } }
        return tr("Il tuo ritmo: ${num(best / 10.0)} respiri al minuto, già impostato. Quanto varia il battito a ogni ritmo: $list",
            "Your pace: ${num(best / 10.0)} breaths per minute, already set. How much the heartbeat varies at each pace: $list")
    }

    private fun listen(r: Run, address: String) {
        if (run !== r) return
        heartbeat = Heartbeat(r.app, address) { ms, exact -> if (!r.paused) Nucleo.cuoreBattito(clock(), ms, exact) }.also { if (!r.paused) it.start() }
    }

    /** Suona fino alla fine o allo stop. Messaggio da mostrare, null = nessuno. */
    private fun stream(r: Run): String? {
        val attrs = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        // I suoni sono già disposti nello spazio: Android non deve rifarlo.
        if (Build.VERSION.SDK_INT >= 32) attrs.setSpatializationBehavior(AudioAttributes.SPATIALIZATION_BEHAVIOR_NEVER)
        val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_FLOAT).setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build()
        val least = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_FLOAT)
        val track = AudioTrack.Builder().setAudioAttributes(attrs.build()).setAudioFormat(format).setBufferSizeInBytes(maxOf(least, RATE * 8 * 3 / 10)).build()
        val audio = r.app.getSystemService(AudioManager::class.java)
        val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attrs.build()).setOnAudioFocusChangeListener({ onFocus(r, it) }, main).build()
        // Cuffie staccate: pausa, come ogni lettore.
        val noisy = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) { if (run === r) pause(true) }
        }
        try {
            if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return tr("L'audio è occupato da un'altra app", "Another app is using the audio")
            r.app.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), Context.RECEIVER_NOT_EXPORTED)
            var list = parseBreaths(Nucleo.attRespiri())
            var version = 0
            heard = 0.0
            heardAt = System.nanoTime()
            main.post { if (run === r) breaths = list }
            if (r.calm != null && r.calm.exercise == "breath" && r.calm.heart != "off") Nucleo.cuoreIndirizzo(baseOf(r.app)).let { a -> main.post { listen(r, a) } }
            val vibrator = if (r.vibrate) r.app.getSystemService(VibratorManager::class.java).defaultVibrator.takeIf { it.hasAmplitudeControl() } else null
            var next = 0
            var written = 0L
            track.play()
            val buf = FloatArray(RATE / 20 * 2)
            var quiet = 0
            var shown = 0L
            while (!r.stop) {
                // In pausa: si suona ancora un attimo (la sfumatura), poi si dorme.
                quiet = if (r.paused) quiet + 1 else 0
                if (quiet > 6) {
                    if (track.playState == AudioTrack.PLAYSTATE_PLAYING) { track.pause(); vibrator?.cancel() }
                    Thread.sleep(50)
                    show(r)
                    continue
                }
                if (track.playState != AudioTrack.PLAYSTATE_PLAYING) track.play()
                val n = Nucleo.attLeggi(buf)
                if (n == 0) break
                val w = track.write(buf, 0, n, AudioTrack.WRITE_BLOCKING)
                if (w < 0) error("AudioTrack $w")
                written += w / 2
                val now = System.nanoTime()
                heard = Nucleo.attSecondi() - (written - (track.playbackHeadPosition.toLong() and 0xffffffffL)).coerceAtLeast(0) / RATE.toDouble()
                heardAt = now
                // Ogni respiro la sua vibrazione, quando lo si sente cominciare.
                while (next < list.size && list[next].at <= heard) {
                    val b = list[next++]
                    if (vibrator != null && !r.paused && heard - b.at < 0.3) vibrate(vibrator, b)
                }
                if (now - shown > 200_000_000) { shown = now
                    val v = show(r)
                    // Il ritmo si è adattato al cuore: cambiano solo i respiri non ancora cominciati.
                    if (v != version) {
                        version = v
                        val new = parseBreaths(Nucleo.attRespiri())
                        list = new
                        main.post { if (run === r) breaths = new }
                    }
                }
            }
            if (r.stop) { track.pause(); track.flush() } else { track.stop(); Thread.sleep(300) }
            Log.i("GlanceAtt", "fine: fermata ${r.stop}, buchi ${track.underrunCount}")
            return if (r.stop || r.preview) null else tr("Esercizio finito", "Exercise finished")
        } finally {
            if (r.vibrate) runCatching { r.app.getSystemService(VibratorManager::class.java).defaultVibrator.cancel() }
            runCatching { r.app.unregisterReceiver(noisy) }
            audio.abandonAudioFocusRequest(focus)
            track.release()
        }
    }

    private fun vibrate(v: Vibrator, b: Breath) {
        val h = haptic(b)
        val wave = VibrationEffect.createWaveform(h.ms, h.level, -1)
        if (Build.VERSION.SDK_INT >= 33) v.vibrate(wave, VibrationAttributes.createForUsage(VibrationAttributes.USAGE_MEDIA)) else v.vibrate(wave)
    }

    /** Aggiorna lo stato mostrato; torna la versione dei respiri. */
    private fun show(r: Run): Int {
        val s = parseStatus(Nucleo.attStato())
        main.post {
            if (run !== r) return@post
            preparing = null
            // La pausa appena toccata vince su uno stato letto un attimo prima.
            status = s?.copy(paused = r.paused)
            s?.error?.let { message = it }
        }
        return s?.breaths ?: 0
    }

    private fun onFocus(r: Run, change: Int) {
        if (run !== r) return
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> pause(true)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (!r.paused) { pause(true); yielded = true }
            AudioManager.AUDIOFOCUS_GAIN -> if (yielded) pause(false)
        }
    }

    private const val RATE = 48_000
}
