package com.yarosfpv.ymirror.goggles

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.IBinder
import android.os.SystemClock
import com.yarosfpv.ymirror.MainActivity
import com.yarosfpv.ymirror.R
import com.yarosfpv.ymirror.link.AccessUnit
import com.yarosfpv.ymirror.link.LinkServer
import com.yarosfpv.ymirror.link.Wire
import com.yarosfpv.ymirror.protocol.Change
import com.yarosfpv.ymirror.protocol.Counters
import com.yarosfpv.ymirror.protocol.Replies
import com.yarosfpv.ymirror.rtmp.RtmpServer
import java.net.Inet4Address
import java.net.NetworkInterface

class BridgeService : Service() {
    private var link: GogglesLink? = null
    private var session: Session? = null
    private var server: LinkServer? = null
    private var rtmpServer: RtmpServer? = null
    private var worker: Thread? = null

    @Volatile
    private var running = false

    @Volatile
    private var stopping = false

    @Volatile
    private var needKeyframe = true

    @Volatile
    private var lastPictureAt = 0L

    @Volatile
    private var shown = 0

    @Volatile
    private var warnedSlices = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        startInForeground()

        // Already running: ignore a duplicate start rather than open a
        // second pipeline
        if (running) {
            return START_NOT_STICKY
        }

        val accessory = accessoryOf(intent)
        if (accessory == null) {
            val message = getString(R.string.error_missing_accessory_or_permission)
            CastState.set { it.copy(phase = Phase.Error, error = message) }
            stopSelf()
            return START_NOT_STICKY
        }

        running = true
        worker = Thread { run(accessory) }.apply { name = "bridge"; start() }
        return START_NOT_STICKY
    }

    private fun run(accessory: UsbAccessory) {
        val manager = getSystemService(USB_SERVICE) as UsbManager
        CastState.set {
            it.copy(
                phase = Phase.Connecting,
                device = "${accessory.manufacturer} ${accessory.model}".trim(),
                error = null,
            )
        }

        val link = try {
            GogglesLink.open(manager, accessory)
        } catch (e: Exception) {
            fail(e.message ?: getString(R.string.error_open_failed))
            return
        }
        this.link = link

        val counters = Counters()
        val replies = Replies(counters) { info ->
            CastState.log(info)
            if (info.startsWith("firmware")) {
                CastState.set { it.copy(firmware = info.removePrefix("firmware").trim()) }
            }
        }
        link.startReading { replies.push(it) }

        val session = Session(send = { link.send(it) }, counters = counters, live = true)
        this.session = session

        val server = LinkServer(
            onHello = { hello ->
                CastState.log(
                    "${hello.name.ifBlank { "a sender" }} connected: " +
                        "${hello.width}x${hello.height} at ${hello.fps} fps",
                )
                onSenderConnected(hello.name.ifBlank { "desktop client" })
            },
            onPicture = { nals -> onPicture(session, nals) },
            onSenderGone = { onSenderGone(session) },
        )
        this.server = server
        val linkPort = try {
            server.listen()
        } catch (e: Exception) {
            fail(e.message ?: getString(R.string.error_listen_failed))
            return
        }

        // A second, independent source: pointing OBS at this instead of
        // the desktop client tells whether a problem is in the client or
        // in this phone's own goggles pipeline. Not fatal if it can't
        // listen (some other app already on 1935, say) — the app's own
        // protocol above still works fine without it
        val rtmp = RtmpServer(
            onPublish = { streamName ->
                CastState.log("OBS connected, publishing \"$streamName\"")
                onSenderConnected("OBS (${streamName.ifBlank { "live" }})")
            },
            onPicture = { nals -> onPicture(session, nals) },
            onPublisherGone = { onSenderGone(session) },
        )
        this.rtmpServer = rtmp
        val rtmpPort = try {
            rtmp.listen()
        } catch (e: Exception) {
            CastState.log("couldn't listen for OBS: ${e.message}")
            null
        }

        val ip = localAddress() ?: "?"
        val address = if (rtmpPort != null) {
            "$ip — :$linkPort (app), :$rtmpPort (OBS)"
        } else {
            "$ip:$linkPort"
        }
        CastState.set { it.copy(phase = Phase.Listening, listenAddress = address) }
        CastState.log("listening on $address")

        try {
            var told: Pair<Wire.State, Long>? = null
            var askedKeyframeAt = 0L
            while (running) {
                val change = session.tick()
                when (change) {
                    Change.ENTERED -> {
                        CastState.log("the goggles are in the simulator, asking for a keyframe")
                        needKeyframe = true
                    }

                    Change.LEFT -> CastState.log("the goggles left the simulator")
                    null -> {}
                }

                val now = SystemClock.elapsedRealtime()
                // Stop pinging once nothing has fed a picture for a while —
                // the same thing a sender disconnecting does, but for one
                // that goes quiet without ever saying so
                if (session.isStarted() && now - lastPictureAt >= IDLE_STOP_MS) {
                    session.stop()
                    CastState.log("no video for ${IDLE_STOP_MS / 1000}s, no longer pinging")
                    CastState.set { it.copy(senderName = "", inSimulator = false) }
                }

                val showing = session.isShowing()
                CastState.set {
                    it.copy(
                        phase = when {
                            showing -> Phase.Streaming
                            it.senderName.isNotEmpty() -> Phase.Handshaking
                            else -> Phase.Listening
                        },
                        inSimulator = showing,
                        pingAcks = counters.pingsAnswered(),
                    )
                }

                // What the sender is owed: how things stand, and a nudge
                // for a keyframe when the goggles could show one now
                val state = when {
                    !counters.heard() -> Wire.State.NO_GOGGLES
                    showing -> Wire.State.SHOWING
                    else -> Wire.State.WAITING
                }
                val due =
                    told == null || told!!.first != state || now - told!!.second >= STATUS_EVERY_MS
                if (due) {
                    server.status(state, shown, 0)
                    told = state to now
                }
                val askedLately = now - askedKeyframeAt < KEYFRAME_ASK_EVERY_MS
                if (needKeyframe && state == Wire.State.SHOWING && !askedLately) {
                    server.needKeyframe()
                    askedKeyframeAt = now
                }

                Thread.sleep(session.untilPingMs().coerceIn(20, 250))
            }
        } catch (_: InterruptedException) {
            // stopSelf() was called
        } catch (e: Exception) {
            fail(e.message ?: getString(R.string.error_cast_failed))
        } finally {
            tearDown()
        }
    }

    /** A sender (either kind) has said hello: whatever was true of the
     * last one no longer applies. */
    private fun onSenderConnected(name: String) {
        needKeyframe = true
        warnedSlices = false
        lastPictureAt = SystemClock.elapsedRealtime()
        CastState.set { it.copy(senderName = name) }
    }

    /** A greeted sender's connection ended, or nothing fed a picture for
     * too long — stop pinging the same way either one does. */
    private fun onSenderGone(session: Session) {
        CastState.log("sender gone, no longer pinging")
        session.stop()
        CastState.set { it.copy(senderName = "", inSimulator = false) }
    }

    /** One access unit from a sender (either kind): filtered to what the
     * goggles' decoder takes, gated the same way the Pi's `send_queued`
     * gates it. */
    private fun onPicture(session: Session, nals: List<ByteArray>) {
        lastPictureAt = SystemClock.elapsedRealtime()
        if (!warnedSlices && AccessUnit.sliceCount(nals) > 1) {
            warnedSlices = true
            val text = "several slices per picture: set slices=1"
            CastState.log("warning: $text")
            server?.notice(Wire.Level.WARNING, text)
        }
        val (bytes, keyframe) = AccessUnit.build(nals) ?: return
        if (needKeyframe && !keyframe) return
        if (!session.isStarted()) {
            session.start()
            CastState.log("first keyframe, session started")
        }
        if (!session.isShowing()) {
            needKeyframe = true
            return
        }
        needKeyframe = false
        try {
            session.sendPicture(bytes)
            shown++
        } catch (_: Exception) {
            linkLost()
        }
    }

    private fun fail(message: String) {
        CastState.set { it.copy(phase = Phase.Error, error = message) }
        running = false
        tearDown()
    }

    private fun linkLost() {
        if (stopping) return
        stopping = true
        CastState.log("goggles disconnected, bridge stopped")
        CastState.set {
            it.copy(
                phase = Phase.Idle,
                inSimulator = false,
                error = null,
                senderName = "",
                listenAddress = ""
            )
        }
        running = false
        stopSelf()
    }

    private fun tearDown() {
        running = false
        runCatching { server?.close() }
        runCatching { rtmpServer?.close() }
        runCatching { link?.close() }
        server = null
        rtmpServer = null
        session = null
        link = null
    }

    override fun onDestroy() {
        super.onDestroy()
        running = false
        worker?.interrupt()
        tearDown()
        CastState.set {
            it.copy(phase = Phase.Idle, inSimulator = false, senderName = "", listenAddress = "")
        }
    }

    private fun startInForeground() {
        val channelId = "bridge"
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(
            NotificationChannel(
                channelId,
                getString(R.string.label_receiving),
                NotificationManager.IMPORTANCE_LOW
            ),
        )
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notification: Notification = Notification.Builder(this, channelId)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(R.string.notification_text_bridge))
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        startForeground(
            NOTIFICATION_ID,
            notification,
            ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
        )
    }

    private fun accessoryOf(intent: Intent?): UsbAccessory? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(EXTRA_ACCESSORY, UsbAccessory::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_ACCESSORY)
        }

    /** This phone's own address on whatever network it's reachable on —
     * what the user types into the desktop client's "Pi" field. */
    private fun localAddress(): String? = try {
        NetworkInterface.getNetworkInterfaces().asSequence()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.inetAddresses.asSequence() }
            .filterIsInstance<Inet4Address>()
            .firstOrNull { !it.isLoopbackAddress }
            ?.hostAddress
    } catch (_: Exception) {
        null
    }

    companion object {
        private const val NOTIFICATION_ID = 2
        // Generous: a WiFi sender (OBS in particular) can stall for a
        // couple of seconds without actually being gone, and tearing the
        // session down on a brief stall forces a fresh keyframe wait that
        // looks just like extra latency
        private const val IDLE_STOP_MS = 10000L
        private const val STATUS_EVERY_MS = 1000L
        private const val KEYFRAME_ASK_EVERY_MS = 500L

        const val ACTION_STOP = "com.yarosfpv.ymirror.BRIDGE_STOP"
        private const val EXTRA_ACCESSORY = "accessory"

        fun start(context: Context, accessory: UsbAccessory) {
            val intent = Intent(context, BridgeService::class.java).apply {
                putExtra(EXTRA_ACCESSORY, accessory)
            }
            context.startForegroundService(intent)
        }

        fun stop(context: Context) {
            context.startService(Intent(context, BridgeService::class.java).setAction(ACTION_STOP))
        }
    }
}
