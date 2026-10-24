package com.yarosfpv.ymirror.link

object Wire {
    const val HELLO = 0x01
    const val PICTURE = 0x02
    private const val WELCOME = 0x81
    private const val STATUS = 0x82
    private const val NEED_KEYFRAME = 0x83
    private const val NOTICE = 0x84

    private const val VERSION = 1
    private val MAGIC =
        byteArrayOf('Y'.code.toByte(), 'M'.code.toByte(), 'I'.code.toByte(), 'R'.code.toByte())

    /** Type and the body's length, ahead of every message */
    private const val HEADER = 5
    private const val MAX_BODY = 4 shl 20

    /** A picture's flags and timestamp, ahead of its H.264 */
    private const val PICTURE_HEADER = 5

    private fun message(kind: Int, body: ByteArray): ByteArray {
        val out = ByteArray(HEADER + body.size)
        out.put(0, kind)
        out.putLe32(1, body.size)
        body.copyInto(out, HEADER)
        return out
    }

    fun welcome(): ByteArray {
        val body = ByteArray(2)
        body.putLe16(0, VERSION)
        return message(WELCOME, body)
    }

    fun status(state: State, shown: Int, skipped: Int): ByteArray {
        val body = ByteArray(9)
        body.put(0, state.wire)
        body.putLe32(1, shown)
        body.putLe32(5, skipped)
        return message(STATUS, body)
    }

    fun needKeyframe(): ByteArray = message(NEED_KEYFRAME, ByteArray(0))

    fun notice(level: Level, text: String): ByteArray {
        val textBytes = text.toByteArray(Charsets.UTF_8)
        val body = ByteArray(1 + textBytes.size)
        body.put(0, level.wire)
        textBytes.copyInto(body, 1)
        return message(NOTICE, body)
    }

    enum class State(val wire: Int) {
        NO_GOGGLES(0),
        WAITING(1),
        SHOWING(2),
    }

    enum class Level(val wire: Int) {
        WARNING(1),
        FATAL(2),
    }

    /** How a sender introduces itself */
    data class Hello(val width: Int, val height: Int, val fps: Int, val name: String) {
        companion object {
            /** The reason, for the sender, when it isn't one we can talk to */
            fun parse(body: ByteArray): Result<Hello> {
                if (body.size < 12) return Result.failure(ProtocolError("not a ymirror sender"))
                if (!body.copyOfRange(0, 4).contentEquals(MAGIC)) {
                    return Result.failure(ProtocolError("not a ymirror sender"))
                }
                val version = body.le16(4)
                if (version != VERSION) {
                    return Result.failure(
                        ProtocolError("protocol version $version, this ymirror speaks $VERSION"),
                    )
                }
                val width = body.le16(6)
                val height = body.le16(8)
                val fps = body.le16(10)
                val name = String(body, 12, body.size - 12, Charsets.UTF_8)
                return Result.success(Hello(width, height, fps, name))
            }
        }
    }

    /** The NAL units of a Picture message, or null when there aren't any */
    fun picture(body: ByteArray): List<ByteArray>? {
        if (body.size < PICTURE_HEADER) return null
        val nals = splitAnnexB(body.copyOfRange(PICTURE_HEADER, body.size))
        return nals.ifEmpty { null }
    }

    /** Annex B taken apart at its start codes, of either length */
    private fun splitAnnexB(data: ByteArray): List<ByteArray> {
        val starts = ArrayList<Int>()
        var i = 0
        while (i + 3 <= data.size) {
            if (data[i] == 0.toByte() && data[i + 1] == 0.toByte() && data[i + 2] == 1.toByte()) {
                starts.add(i + 3)
                i += 3
            } else {
                i += 1
            }
        }
        val nals = ArrayList<ByteArray>()
        for ((index, start) in starts.withIndex()) {
            val end = if (index + 1 < starts.size) starts[index + 1] - 3 else data.size
            // Zeros in front of a start code belong to it, not to the NAL
            // unit before, which never ends in one
            var len = end - start
            while (len > 0 && data[start + len - 1] == 0.toByte()) len--
            if (len > 0) nals.add(data.copyOfRange(start, start + len))
        }
        return nals
    }

    class TooLong : Exception("a message too long to be real")

    /** Cuts a sender's byte stream into messages: a type and a body */
    class Reader {
        private var buf = ByteArray(0)

        fun push(data: ByteArray) {
            buf += data
        }

        /** The next complete message, or null while more is needed */
        @Throws(TooLong::class)
        fun nextMessage(): Pair<Int, ByteArray>? {
            if (buf.size < HEADER) return null
            val length = buf.le32(1)
            if (length !in 0..MAX_BODY) throw TooLong()
            val end = HEADER + length
            if (buf.size < end) return null
            val kind = buf[0].toInt() and 0xFF
            val body = buf.copyOfRange(HEADER, end)
            buf = buf.copyOfRange(end, buf.size)
            return kind to body
        }
    }
}

class ProtocolError(message: String) : Exception(message)

private fun ByteArray.put(index: Int, value: Int) {
    this[index] = value.toByte()
}

private fun ByteArray.putLe16(offset: Int, value: Int) {
    this[offset] = (value and 0xFF).toByte()
    this[offset + 1] = ((value ushr 8) and 0xFF).toByte()
}

private fun ByteArray.putLe32(offset: Int, value: Int) {
    this[offset] = (value and 0xFF).toByte()
    this[offset + 1] = ((value ushr 8) and 0xFF).toByte()
    this[offset + 2] = ((value ushr 16) and 0xFF).toByte()
    this[offset + 3] = ((value ushr 24) and 0xFF).toByte()
}

private fun ByteArray.le16(offset: Int): Int =
    (this[offset].toInt() and 0xFF) or ((this[offset + 1].toInt() and 0xFF) shl 8)

private fun ByteArray.le32(offset: Int): Int =
    (this[offset].toInt() and 0xFF) or
            ((this[offset + 1].toInt() and 0xFF) shl 8) or
            ((this[offset + 2].toInt() and 0xFF) shl 16) or
            ((this[offset + 3].toInt() and 0xFF) shl 24)
