package com.yarosfpv.ymirror.goggles

import android.os.SystemClock
import com.yarosfpv.ymirror.protocol.Change
import com.yarosfpv.ymirror.protocol.Control
import com.yarosfpv.ymirror.protocol.Counters
import com.yarosfpv.ymirror.protocol.Presence
import com.yarosfpv.ymirror.protocol.Video

class Session(
    private val send: (ByteArray) -> Unit,
    private val counters: Counters,
    private val live: Boolean,
) {
    private var control = Control()
    private var presence =
        if (live) Presence.since(counters.startsAccepted(), counters.pingsAnswered())
        else Presence.assumed()

    private var startedAt: Long? = null
    private var clockBase = 0
    private var lastTimestamp: Long? = null
    private var packets = 0
    private var pictures = 0L

    @Synchronized
    fun isStarted(): Boolean = startedAt != null

    @Synchronized
    fun isShowing(): Boolean = presence.showing()

    @Synchronized
    fun stop() {
        control = Control()
        startedAt = null
        clockBase = 0
        lastTimestamp = null
        packets = 0
        presence =
            if (live) Presence.since(counters.startsAccepted(), counters.pingsAnswered())
            else Presence.assumed()
    }

    @Synchronized
    fun start() {
        for (command in control.start()) {
            send(command)
        }
        // The goggles stall on a clock that starts near zero; the phone's runs
        // in the billions of milliseconds
        clockBase = (System.currentTimeMillis().toInt()) or CLOCK_FLOOR
        startedAt = SystemClock.elapsedRealtime()
    }

    /**
     * Watches for the goggles entering or leaving the simulator and sends any
     * pings that are due. Pings go by the clock, not the pictures, so they keep
     * coming when the video stalls; goggles not yet showing are asked again
     * with each round. Returns a change if one happened.
     */
    @Synchronized
    fun tick(): Change? {
        val started = startedAt ?: return null
        val change = presence.watch(counters.startsAccepted(), counters.pingsAnswered())
        val elapsed = SystemClock.elapsedRealtime() - started
        val pings = control.due(elapsed)
        for (ping in pings) {
            send(ping)
            presence.pinged()
        }
        if (pings.isNotEmpty() && !presence.showing()) {
            send(control.show())
        }
        return change
    }

    /** How long until the next ping is due, in milliseconds */
    @Synchronized
    fun untilPingMs(): Long {
        val started = startedAt ?: return Control.PING_EVERY_MS
        val elapsed = SystemClock.elapsedRealtime() - started
        return (control.nextPing() - elapsed).coerceAtLeast(0)
    }

    /**
     * Stamped with the moment it is sent: the goggles show a picture when its
     * time comes, and for live video that is now. Never the same stamp twice.
     */
    @Synchronized
    fun sendPicture(picture: ByteArray) {
        val started = startedAt ?: return
        val elapsed = SystemClock.elapsedRealtime() - started
        val timestamp = lastTimestamp?.let { maxOf(elapsed, it + 1) } ?: elapsed
        lastTimestamp = timestamp
        val stamp = clockBase + timestamp.toInt()
        for (packet in Video.packets(picture, packets, stamp)) {
            send(packet)
            packets++
        }
        pictures++
    }

    companion object {
        private const val CLOCK_FLOOR = 0x4000_0000
    }
}
