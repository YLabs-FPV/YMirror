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
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import com.yarosfpv.ymirror.MainActivity
import com.yarosfpv.ymirror.R
import com.yarosfpv.ymirror.protocol.Change
import com.yarosfpv.ymirror.protocol.Counters
import com.yarosfpv.ymirror.protocol.Replies
import java.io.IOException

class ScreenCastService : Service() {
    private var link: GogglesLink? = null
    private var session: Session? = null
    private var encoder: ScreenEncoder? = null
    private var projection: MediaProjection? = null
    private var worker: Thread? = null

    @Volatile
    private var running = false

    @Volatile
    private var stopping = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        startInForeground()

        // Already casting: ignore a duplicate start rather than open a second pipeline
        if (running) {
            return START_NOT_STICKY
        }

        val accessory = accessoryOf(intent)
        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, 0) ?: 0
        val bitRate = intent?.getIntExtra(EXTRA_BITRATE, DEFAULT_BITRATE) ?: DEFAULT_BITRATE
        val bitrateMode = if (intent?.getStringExtra(EXTRA_BITRATE_MODE) == BitrateMode.CBR.name) {
            BitrateMode.CBR
        } else {
            BitrateMode.VBR
        }
        val data: Intent? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(EXTRA_DATA, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_DATA)
        }
        if (accessory == null || data == null) {
            val message = getString(R.string.error_missing_accessory_or_permission)
            CastState.set { it.copy(phase = Phase.Error, error = message) }
            stopSelf()
            return START_NOT_STICKY
        }

        running = true
        worker = Thread { run(accessory, resultCode, data, bitRate, bitrateMode) }.apply { name = "cast"; start() }
        return START_NOT_STICKY
    }

    private fun run(
        accessory: UsbAccessory,
        resultCode: Int,
        data: Intent,
        bitRate: Int,
        bitrateMode: BitrateMode,
    ) {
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

        val projectionManager = getSystemService(MediaProjectionManager::class.java)
        val projection = projectionManager.getMediaProjection(resultCode, data)
        if (projection == null) {
            fail(getString(R.string.error_capture_failed))
            return
        }
        this.projection = projection
        projection.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() = stopSelf()
        }, Handler(Looper.getMainLooper()))

        val metrics = resources.displayMetrics
        val encoder = ScreenEncoder(
            projection = projection,
            width = WIDTH,
            height = HEIGHT,
            fps = FPS,
            bitRate = bitRate,
            bitrateMode = bitrateMode,
            densityDpi = metrics.densityDpi,
        ) { accessUnit ->
            try {
                session.sendPicture(accessUnit)
            } catch (_: Exception) {
                // The goggles were unplugged mid-picture; stop cleanly
                linkLost()
            }
        }
        this.encoder = encoder

        try {
            CastState.set { it.copy(phase = Phase.Handshaking) }
            session.start()
            CastState.log("sent the start handshake; capturing the screen")
            encoder.start()

            while (running) {
                val change = try {
                    session.tick()
                } catch (_: IOException) {
                    linkLost()
                    break
                }
                when (change) {
                    Change.ENTERED -> {
                        CastState.log("the goggles are in the simulator, sending a keyframe")
                        encoder.requestKeyFrame()
                    }

                    Change.LEFT -> CastState.log("the goggles left the simulator")
                    null -> {}
                }
                val showing = session.isShowing()
                CastState.set {
                    it.copy(
                        phase = if (showing) Phase.Streaming else Phase.Handshaking,
                        inSimulator = showing,
                        pingAcks = counters.pingsAnswered(),
                    )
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

    private fun fail(message: String) {
        CastState.set { it.copy(phase = Phase.Error, error = message) }
        running = false
        tearDown()
    }

    private fun linkLost() {
        if (stopping) return
        stopping = true
        CastState.log("goggles disconnected, casting stopped")
        CastState.set { it.copy(phase = Phase.Idle, inSimulator = false, error = null) }
        running = false
        stopSelf()
    }

    private fun tearDown() {
        running = false
        runCatching { encoder?.stop() }
        runCatching { link?.close() }
        encoder = null
        session = null
        link = null
        projection = null
    }

    override fun onDestroy() {
        super.onDestroy()
        running = false
        worker?.interrupt()
        tearDown()
        CastState.set { it.copy(phase = Phase.Idle, inSimulator = false) }
    }

    private fun startInForeground() {
        val channelId = "cast"
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(
            NotificationChannel(channelId, getString(R.string.label_casting), NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notification: Notification = Notification.Builder(this, channelId)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(R.string.notification_text))
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        startForeground(
            NOTIFICATION_ID,
            notification,
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        )
    }

    private fun accessoryOf(intent: Intent?): UsbAccessory? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(EXTRA_ACCESSORY, UsbAccessory::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_ACCESSORY)
        }

    companion object {
        private const val NOTIFICATION_ID = 1
        private const val WIDTH = 1920
        private const val HEIGHT = 1080
        private const val FPS = 60
        private const val DEFAULT_BITRATE = 16_000_000

        const val ACTION_STOP = "com.yarosfpv.ymirror.CAST_STOP"
        private const val EXTRA_ACCESSORY = "accessory"
        private const val EXTRA_RESULT_CODE = "resultCode"
        private const val EXTRA_DATA = "data"
        private const val EXTRA_BITRATE = "bitRate"
        private const val EXTRA_BITRATE_MODE = "bitRateMode"

        fun start(
            context: Context,
            accessory: UsbAccessory,
            resultCode: Int,
            data: Intent,
            bitRateBps: Int,
            bitrateMode: BitrateMode,
        ) {
            val intent = Intent(context, ScreenCastService::class.java).apply {
                putExtra(EXTRA_ACCESSORY, accessory)
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_DATA, data)
                putExtra(EXTRA_BITRATE, bitRateBps)
                putExtra(EXTRA_BITRATE_MODE, bitrateMode.name)
            }
            context.startForegroundService(intent)
        }

        fun stop(context: Context) {
            context.startService(
                Intent(context, ScreenCastService::class.java).setAction(
                    ACTION_STOP
                )
            )
        }
    }
}
