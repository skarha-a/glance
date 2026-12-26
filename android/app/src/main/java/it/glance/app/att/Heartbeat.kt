package it.glance.app.att

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Il battito dal bracciale Garmin, solo durante l'esercizio. Il bracciale è collegato a Gadgetbridge: con la sua «API Intent
 * BLE» gli si chiede di aprire il canale degli intervalli fra i battiti, e di passare quello che arriva. Se il bracciale li
 * rifiuta si chiedono i battiti al minuto. Si usa dal thread principale.
 *
 * Il canale non deve restare aperto (consuma la batteria del bracciale): la chiusura si ripete finché il bracciale non
 * conferma, anche se la risposta all'apertura arriva dopo lo stop. Se l'app muore a metà ci pensa [cleanUp], da una sveglia
 * o alla prossima apertura dell'app.
 */
class Heartbeat(private val ctx: Context, private val address: String, private val onBeat: (ms: Double, exact: Boolean) -> Unit) {
    enum class State { Asking, On, Silent, NoApp, NoBand }

    var state by mutableStateOf(State.Asking)
        private set

    private val apps = apps(ctx)
    private var service = Garmin.HRV
    private var handle: Int? = null
    private var attempt = 0
    /** Quale delle coppie di caratteristiche usa il bracciale (2820–2824): si scopre provando. */
    private var tx = 0
    /** Ultimo battito, o apertura del canale: il sensore ci mette qualche secondo a partire. */
    private var lastSign = System.nanoTime() - QUIET_NS
    /** Quando si è chiesta un'apertura ancora senza risposta; 0 = nessuna. */
    private var asked = 0L
    private var closes = 0
    /** Si vuole il battito, o si sta chiudendo. */
    private var want = false
    private var listening = false

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) { payload(i, address)?.let(::received) }
    }
    private val again = Runnable { tick() }

    private fun later(ms: Long) {
        main.removeCallbacks(again)
        main.postDelayed(again, ms)
    }

    private fun tick() {
        if (!listening) return
        if (want) keepOpen() else keepClosing()
    }

    private fun keepOpen() {
        val quiet = System.nanoTime() - lastSign >= QUIET_NS
        if (quiet) {
            if (attempt >= Garmin.TX_COUNT) state = State.Silent
            // Aperto ma muto a lungo: si chiude e si ricomincia (bracciale ricollegato).
            val old = handle
            if (old != null) { send(Garmin.close(service, old)); handle = null } else if (attempt > 0) tx = (tx + 1) % Garmin.TX_COUNT
            attempt++
            open()
        }
        later(if (handle != null || !quiet || attempt >= Garmin.TX_COUNT) 12_000 else 2_500)
    }

    private fun keepClosing() {
        val h = handle
        when {
            h != null && closes < CLOSES -> { closes++; send(Garmin.close(service, h)); later(1_500) }
            // La risposta all'apertura può ancora arrivare: allora si chiude quel canale.
            h == null && asked != 0L && System.nanoTime() - asked < 6_000_000_000L -> later(1_000)
            else -> {
                Log.i(TAG, if (h == null) "bracciale spento" else "chiusura non confermata: riprova la sveglia")
                finish(confirmed = h == null)
            }
        }
    }

    /** Anche per riprendere dopo una pausa. */
    fun start() {
        if (want) return
        state = when { apps.isEmpty() -> State.NoApp; address.isEmpty() -> State.NoBand; else -> State.Asking }
        if (state != State.Asking) return
        if (live !== this) live?.giveWay()
        live = this
        want = true
        closes = 0
        attempt = 0
        lastSign = System.nanoTime() - QUIET_NS
        if (!listening) ctx.registerReceiver(receiver, IntentFilter(EVENT), Context.RECEIVER_EXPORTED)
        listening = true
        arm(ctx, 10)
        tick()
    }

    /** Spegne la misura sul bracciale, e continua a provarci finché non è confermato. */
    fun stop() {
        if (!want) return
        want = false
        arm(ctx, 1)
        tick()
    }

    /** Comincia un'altra sessione mentre questa si sta chiudendo. */
    private fun giveWay() {
        handle?.let { send(Garmin.close(service, it)) }
        finish(confirmed = false)
    }

    private fun finish(confirmed: Boolean) {
        main.removeCallbacks(again)
        if (listening) ctx.unregisterReceiver(receiver)
        listening = false
        want = false
        if (live === this) live = null
        if (confirmed) forget(ctx)
        val next = waiting
        waiting = null
        next?.invoke()
    }

    private fun open() {
        asked = System.nanoTime()
        send(Garmin.open(service))
    }

    private fun received(b: ByteArray) {
        val answer = Garmin.opened(b, service)
        if (answer != null) {
            Log.i(TAG, "servizio $service: esito ${answer.status}, canale ${answer.handle}")
            asked = 0
            if (answer.handle != null) {
                handle = answer.handle
                lastSign = System.nanoTime()
                remember(ctx, address, service, answer.handle, tx)
                if (!want) tick()
            } else if (service == Garmin.HRV && want) {
                service = Garmin.HR
                open()
            }
            return
        }
        val h = handle ?: return
        if (Garmin.closed(b, service, h)) {
            Log.i(TAG, "canale $h chiuso dal bracciale")
            handle = null
            if (want) lastSign = System.nanoTime() - QUIET_NS else tick()
            return
        }
        if (!want || b.isEmpty() || (b[0].toInt() and 0xff) != h) return
        val ms = (if (service == Garmin.HRV) Garmin.interval(b) else Garmin.rate(b)?.let { 60_000.0 / it }) ?: return
        if (state != State.On) Log.i(TAG, "battito: ${Garmin.hex(b)}")
        lastSign = System.nanoTime()
        state = State.On
        onBeat(ms, service == Garmin.HRV)
    }

    private fun send(payload: ByteArray) = send(ctx, apps, address, tx, payload)

    companion object {
        private const val TAG = "GlanceCuore"
        private const val EVENT = "nodomain.freeyourgadget.gadgetbridge.ble_api.events.CHARACTERISTIC_CHANGED"
        private const val WRITE = "nodomain.freeyourgadget.gadgetbridge.ble_api.commands.CHARACTERISTIC_WRITE"
        private const val QUIET_NS = 20_000_000_000L
        private const val CLOSES = 6
        /** Anche in <queries> nel manifest. */
        private val APPS = listOf("nodomain.freeyourgadget.gadgetbridge.nightly", "nodomain.freeyourgadget.gadgetbridge")
        private val main = Handler(Looper.getMainLooper())

        /** Quello che tiene aperto il canale o lo sta chiudendo. */
        private var live: Heartbeat? = null
        private var waiting: (() -> Unit)? = null

        /** Subito, o quando il bracciale ha finito di spegnersi: fino ad allora il servizio tiene viva l'app. */
        fun afterClose(then: () -> Unit) {
            if (live?.want != false) then() else waiting = then
        }

        private fun apps(ctx: Context) = APPS.filter { runCatching { ctx.packageManager.getPackageInfo(it, 0) }.isSuccess }

        private fun payload(i: Intent, address: String): ByteArray? =
            if (i.getStringExtra("EXTRA_DEVICE_ADDRESS").equals(address, ignoreCase = true)) Garmin.bytes(i.getStringExtra("EXTRA_PAYLOAD")) else null

        private fun send(ctx: Context, apps: List<String>, address: String, tx: Int, payload: ByteArray) = apps.forEach {
            ctx.sendBroadcast(
                Intent(WRITE).setPackage(it).putExtra("EXTRA_DEVICE_ADDRESS", address)
                    .putExtra("EXTRA_CHARACTERISTIC_UUID", Garmin.tx(tx)).putExtra("EXTRA_PAYLOAD", Garmin.hex(payload)),
            )
        }

        // Il canale aperto, scritto su disco: se l'app muore si sa cosa chiudere.
        private fun prefs(ctx: Context) = ctx.getSharedPreferences("cuore", Context.MODE_PRIVATE)
        private fun remember(ctx: Context, address: String, service: Int, handle: Int, tx: Int) =
            prefs(ctx).edit().putString("address", address).putInt("service", service).putInt("handle", handle).putInt("tx", tx).commit()

        private fun forget(ctx: Context) {
            prefs(ctx).edit().clear().commit()
            ctx.getSystemService(AlarmManager::class.java).cancel(alarm(ctx))
        }

        private fun alarm(ctx: Context) =
            PendingIntent.getBroadcast(ctx, 0, Intent(ctx, HeartbeatAlarm::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

        private fun arm(ctx: Context, minutes: Int) = ctx.getSystemService(AlarmManager::class.java)
            .setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + minutes * 60_000L, alarm(ctx))

        /**
         * Un canale rimasto aperto da un'app morta: se ci passano ancora battiti lo chiude; se per qualche secondo non arriva
         * niente era già chiuso. Si chiude solo un canale che porta davvero battiti: dopo una riconnessione lo stesso numero
         * può essere di un altro servizio.
         */
        fun cleanUp(ctx: Context, done: () -> Unit = {}) {
            val p = prefs(ctx)
            if (live != null) { arm(ctx, 10); done(); return }
            val address = p.getString("address", null) ?: run { done(); return }
            val service = p.getInt("service", Garmin.HRV)
            val handle = p.getInt("handle", 0)
            val apps = apps(ctx)
            var beating = false
            var over = false
            lateinit var receiver: BroadcastReceiver
            val end = { closed: Boolean ->
                if (!over) {
                    over = true
                    ctx.unregisterReceiver(receiver)
                    Log.i(TAG, "canale $handle rimasto aperto: ${if (closed) "chiuso" else if (beating) "non confermato, riprovo" else "era già chiuso"}")
                    // Una sessione nuova, cominciata intanto, ha già scritto il suo.
                    if (live == null) { if (closed || !beating) forget(ctx) else arm(ctx, 5) }
                    done()
                }
            }
            receiver = object : BroadcastReceiver() {
                override fun onReceive(c: Context, i: Intent) {
                    val b = payload(i, address) ?: return
                    if (live != null) return end(false)
                    if (Garmin.closed(b, service, handle)) return end(true)
                    val ms = (if (service == Garmin.HRV) Garmin.interval(b) else Garmin.rate(b)?.let { 60_000.0 / it }) ?: return
                    if (b.size in 5..8 && (b[0].toInt() and 0xff) == handle && ms in 300.0..2000.0) {
                        beating = true
                        send(ctx, apps, address, p.getInt("tx", 0), Garmin.close(service, handle))
                    }
                }
            }
            ctx.registerReceiver(receiver, IntentFilter(EVENT), Context.RECEIVER_EXPORTED)
            main.postDelayed({ end(false) }, 8_000)
        }
    }
}

/** La sveglia che spegne il bracciale se l'app non l'ha fatto. */
class HeartbeatAlarm : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        val pending = goAsync()
        Heartbeat.cleanUp(ctx.applicationContext) { pending.finish() }
    }
}

/** Messaggi del canale «ML» di Garmin, come in Gadgetbridge (`CommunicatorV2.java`): byte piccoli per primi. */
object Garmin {
    const val HR = 6
    const val HRV = 12
    const val TX_COUNT = 5
    /** Lo stesso identificativo di Gadgetbridge, che è chi è collegato. */
    private const val CLIENT = 2L

    fun tx(i: Int) = "6a4e282$i-667b-11e3-949a-0800200c9a66"

    private fun message(type: Int, service: Int, last: Int): ByteArray =
        ByteBuffer.allocate(13).order(ByteOrder.LITTLE_ENDIAN).put(0).put(type.toByte()).putLong(CLIENT).putShort(service.toShort()).put(last.toByte()).array()

    fun open(service: Int) = message(0, service, 0)
    fun close(service: Int, handle: Int) = message(2, service, handle)

    /** Risposta a [open]: il canale, o nessuno se rifiutato. */
    class Opened(val status: Int, val handle: Int?)

    fun opened(b: ByteArray, service: Int): Opened? {
        if (b.size < 13 || b[0].toInt() != 0 || b[1].toInt() != 1) return null
        val m = ByteBuffer.wrap(b).order(ByteOrder.LITTLE_ENDIAN)
        if (m.getLong(2) != CLIENT || m.getShort(10).toInt() != service) return null
        val status = b[12].toInt()
        return Opened(status, if (status == 0 && b.size > 13) b[13].toInt() and 0xff else null)
    }

    /** Conferma di [close]: con qualunque esito quel canale non c'è più. */
    fun closed(b: ByteArray, service: Int, handle: Int): Boolean {
        if (b.size < 13 || b[0].toInt() != 0 || b[1].toInt() != 3) return false
        val m = ByteBuffer.wrap(b).order(ByteOrder.LITTLE_ENDIAN)
        return m.getLong(2) == CLIENT && m.getShort(10).toInt() == service && (b[12].toInt() and 0xff) == handle
    }

    /** Intervallo fra due battiti, in ms. */
    fun interval(b: ByteArray): Double? = if (b.size < 3) null else ((b[1].toInt() and 0xff) or ((b[2].toInt() and 0xff) shl 8)).takeIf { it > 0 }?.toDouble()

    fun rate(b: ByteArray): Double? = if (b.size < 3) null else (b[2].toInt() and 0xff).takeIf { it > 0 }?.toDouble()

    fun hex(b: ByteArray) = b.joinToString("") { "%02X".format(it) }

    fun bytes(s: String?): ByteArray? = s?.takeIf { it.isNotEmpty() && it.length % 2 == 0 }?.let { h -> runCatching { ByteArray(h.length / 2) { h.substring(it * 2, it * 2 + 2).toInt(16).toByte() } }.getOrNull() }
}
