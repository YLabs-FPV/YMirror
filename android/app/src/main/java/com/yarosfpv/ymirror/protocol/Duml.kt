package com.yarosfpv.ymirror.protocol

import java.io.ByteArrayOutputStream

/**
 * DUML and its LogicLink wrapper — DJI's protocol, as the goggles speak it over
 * USB. This is a port of the Pi's `bridge/src/output/duml.rs`; the goggles can't
 * tell the phone from the Pi because the bytes are identical. `APP` (0x02) is the
 * phone-app address on the bus, which is exactly the role we play.
 */
object Duml {
    /** Carries our commands to the goggles */
    const val COMMAND_PORT = 0x5749
    /** Carries the video, "Video Stream A" */
    const val VIDEO_PORT = 0x574A

    /** Our own address on the bus, the phone app's */
    const val APP = 0x02

    const val FLAGS_REQUEST = 0x40
    const val FLAGS_RESPONSE = 0x80

    private const val WRAPPER_HEADER = 8
    /** A frame with no payload at all */
    const val MIN_FRAME = 13

    // ---- CRC8: init 0x77, poly 0x8C (reflected) ----
    fun crc8(data: ByteArray): Int {
        var crc = 0x77
        for (b in data) {
            crc = crc xor (b.toInt() and 0xFF)
            repeat(8) {
                crc = if (crc and 1 != 0) (crc ushr 1) xor 0x8C else crc ushr 1
            }
        }
        return crc and 0xFF
    }

    // ---- CRC16: init 0x3692, poly 0x8408 (reflected), by table ----
    private val CRC16_TABLE = IntArray(256) { i ->
        var crc = i
        repeat(8) {
            crc = if (crc and 1 != 0) (crc ushr 1) xor 0x8408 else crc ushr 1
        }
        crc and 0xFFFF
    }

    fun crc16(data: ByteArray): Int {
        var crc = 0x3692
        for (b in data) {
            crc = (crc ushr 8) xor CRC16_TABLE[(crc xor (b.toInt() and 0xFF)) and 0xFF]
        }
        return crc and 0xFFFF
    }

    /** A DUML frame from us (`APP`) to `dst`. */
    fun build(dst: Int, seq: Int, flags: Int, cmdSet: Int, cmdId: Int, payload: ByteArray): ByteArray {
        val len = MIN_FRAME + payload.size
        val out = ByteArrayOutputStream()
        out.write(0x55)
        out.write(len and 0xFF)
        // Version 1 in the top six bits, above the length's top two
        out.write(0x04 or ((len ushr 8) and 0x03))
        out.write(crc8(out.toByteArray()))
        out.write(APP)
        out.write(dst and 0xFF)
        out.write(seq and 0xFF)
        out.write((seq ushr 8) and 0xFF)
        out.write(flags and 0xFF)
        out.write(cmdSet and 0xFF)
        out.write(cmdId and 0xFF)
        out.write(payload)
        val crc = crc16(out.toByteArray())
        out.write(crc and 0xFF)
        out.write((crc ushr 8) and 0xFF)
        return out.toByteArray()
    }

    /** The LogicLink wrapper that says which port a payload is for. */
    fun wrap(port: Int, payload: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(WRAPPER_HEADER + payload.size)
        out.write(0x55)
        out.write(0xCC)
        out.write(port and 0xFF)
        out.write((port ushr 8) and 0xFF)
        out.write(payload.size and 0xFF)
        out.write((payload.size ushr 8) and 0xFF)
        out.write(0)
        out.write(0)
        out.write(payload)
        return out.toByteArray()
    }
}

/** A decoded DUML frame from the goggles. */
class Frame(
    val src: Int,
    val seq: Int,
    val flags: Int,
    val cmdSet: Int,
    val cmdId: Int,
    val payload: ByteArray,
) {
    val isResponse: Boolean get() = flags and Duml.FLAGS_RESPONSE != 0

    companion object {
        fun parse(bytes: ByteArray): Frame? {
            if (bytes.size < Duml.MIN_FRAME || (bytes[0].toInt() and 0xFF) != 0x55) {
                return null
            }
            return Frame(
                src = bytes[4].toInt() and 0xFF,
                seq = (bytes[6].toInt() and 0xFF) or ((bytes[7].toInt() and 0xFF) shl 8),
                flags = bytes[8].toInt() and 0xFF,
                cmdSet = bytes[9].toInt() and 0xFF,
                cmdId = bytes[10].toInt() and 0xFF,
                payload = bytes.copyOfRange(11, bytes.size - 2),
            )
        }
    }
}

/** Cuts the goggles' byte stream back into the payloads they wrapped. */
class Unwrapper {
    private val buf = ArrayDeque<Byte>()

    fun push(data: ByteArray) {
        for (b in data) buf.addLast(b)
    }

    fun nextPayload(): ByteArray? {
        val start = magicAt()
        if (start < 0) {
            // Nothing here, but the last byte may be half a magic
            while (buf.size > 1) buf.removeFirst()
            return null
        }
        repeat(start) { buf.removeFirst() }
        if (buf.size < 8) return null
        val payloadLen = (byteAt(4)) or (byteAt(5) shl 8)
        val end = 8 + payloadLen
        if (buf.size < end) return null
        val payload = ByteArray(payloadLen) { buf.elementAt(8 + it) }
        repeat(end) { buf.removeFirst() }
        return payload
    }

    private fun byteAt(i: Int): Int = buf.elementAt(i).toInt() and 0xFF

    /** Index of the first 0x55 0xCC pair, or -1. */
    private fun magicAt(): Int {
        var i = 0
        while (i + 1 < buf.size) {
            if (byteAt(i) == 0x55 && byteAt(i + 1) == 0xCC) return i
            i++
        }
        return -1
    }
}
