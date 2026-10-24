package com.yarosfpv.ymirror.protocol

import java.util.concurrent.atomic.AtomicInteger

class Counters {
    private val pingsAnswered = AtomicInteger()
    private val startsAccepted = AtomicInteger()

    @Volatile
    private var heard = false

    fun pingsAnswered(): Int = pingsAnswered.get()
    fun startsAccepted(): Int = startsAccepted.get()

    fun heard(): Boolean = heard

    internal fun onPingAck() {
        pingsAnswered.incrementAndGet()
    }

    internal fun onStartAccepted() {
        startsAccepted.incrementAndGet()
    }

    internal fun markHeard() {
        heard = true
    }
}

class Replies(
    private val counters: Counters,
    /** Called once per newly-seen kind of frame, e.g. the firmware line. */
    private val onInfo: (String) -> Unit,
) {
    private val unwrapper = Unwrapper()
    private val seen = HashSet<Triple<Int, Int, Int>>()

    fun push(data: ByteArray) {
        unwrapper.push(data)
        while (true) {
            val payload = unwrapper.nextPayload() ?: break
            Frame.parse(payload)?.let { onFrame(it) }
        }
    }

    private fun onFrame(f: Frame) {
        counters.markHeard()
        if (!f.isResponse) return
        if (f.cmdSet == CMD_SET_GENERAL && f.cmdId == CMD_PING) {
            counters.onPingAck()
        }
        if (f.cmdSet == CMD_SET_VIDEO && f.cmdId == CMD_START &&
            f.payload.size == 1 && f.payload[0].toInt() == 0
        ) {
            counters.onStartAccepted()
        }
        val key = Triple(f.src, f.cmdSet, f.cmdId)
        if (seen.add(key)) onInfo(describe(f))
    }

    private fun describe(f: Frame): String {
        if (f.cmdSet == CMD_SET_GENERAL && f.cmdId == CMD_VERSION) {
            // A status byte, then the text up to its terminator
            val text = f.payload.drop(1).takeWhile { it.toInt() != 0 }.toByteArray()
            return "firmware ${String(text, Charsets.UTF_8)}"
        }
        return "0x%02x answered %02x/%02x with %s".format(
            f.src,
            f.cmdSet,
            f.cmdId,
            f.payload.toHex()
        )
    }

    companion object {
        private const val CMD_SET_GENERAL = 0x00
        private const val CMD_PING = 0x00
        private const val CMD_VERSION = 0xFF
        private const val CMD_SET_VIDEO = 0x0B
        private const val CMD_START = 0x1A
    }
}
