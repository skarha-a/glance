package it.glance.app.att

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.IBinder
import androidx.compose.runtime.snapshotFlow
import it.glance.app.MainActivity
import it.glance.app.R
import it.glance.app.tr
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/** Tiene viva la sessione a schermo spento, con la notifica per metterla in pausa o fermarla. */
class AttService : Service() {
    private val scope = MainScope()
    private var watch: Job? = null
    private var exercise = "att"

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            PAUSE -> AttPlayer.pause(AttPlayer.status?.paused != true)
            STOP -> AttPlayer.stop()
            else -> {
                val nm = getSystemService(NotificationManager::class.java)
                nm.createNotificationChannel(NotificationChannel(CHANNEL, tr("Esercizio in corso", "Exercise running"), NotificationManager.IMPORTANCE_LOW))
                exercise = intent?.getStringExtra(EXERCISE) ?: "att"
                startForeground(ID, notification(false), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
                val end = { Heartbeat.afterClose { if (!AttPlayer.busy) stopSelf() } }
                if (exercise == "att") AttPlayer.start(this, AttSettings.load(this), onEnd = end) else AttPlayer.start(this, CalmSettings.load(this, exercise), end)
                watch?.cancel()
                watch = scope.launch { snapshotFlow { AttPlayer.status?.paused == true }.distinctUntilChanged().collect { nm.notify(ID, notification(it)) } }
            }
        }
        return START_NOT_STICKY
    }

    /** App tolta dai recenti: il respiro (telefono in mano) finisce, e con lui il battito; gli altri continuano ad audio. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (exercise == "breath") AttPlayer.stop()
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private fun notification(paused: Boolean): Notification {
        val act = { a: String -> PendingIntent.getService(this, a.hashCode(), Intent(this, AttService::class.java).setAction(a), PendingIntent.FLAG_IMMUTABLE) }
        val icon = Icon.createWithResource(this, R.drawable.ic_att)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(icon)
            .setContentTitle(exerciseName(exercise))
            .setContentText(if (paused) tr("In pausa", "Paused") else tr("In corso", "Running"))
            .setContentIntent(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(true)
            .addAction(Notification.Action.Builder(icon, if (paused) tr("Riprendi", "Resume") else tr("Pausa", "Pause"), act(PAUSE)).build())
            .addAction(Notification.Action.Builder(icon, tr("Ferma", "Stop"), act(STOP)).build())
            .build()
    }

    companion object {
        private const val CHANNEL = "att"
        private const val ID = 1
        private const val EXERCISE = "exercise"
        private const val PAUSE = "it.glance.app.att.PAUSE"
        private const val STOP = "it.glance.app.att.STOP"

        /** Comincia una sessione con le impostazioni salvate; [exercise] = att | breath | meditation. */
        fun start(ctx: Context, exercise: String) {
            ctx.startForegroundService(Intent(ctx, AttService::class.java).putExtra(EXERCISE, exercise))
        }
    }
}

fun exerciseName(id: String) = when (id) {
    "breath" -> tr("Respiro lento", "Slow breathing")
    "meditation" -> tr("Meditazione", "Meditation")
    else -> "Attention training"
}
