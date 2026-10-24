package com.yarosfpv.ymirror.rtmp

import java.io.InputStream
import java.io.OutputStream

data class RtmpMessage(val typeId: Int, val streamId: Int, val payload: ByteArray) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (javaClass != other?.javaClass) return false

        other as RtmpMessage

        if (typeId != other.typeId) return false
        if (streamId != other.streamId) return false
        if (!payload.contentEquals(other.payload)) return false

        return true
    }

    override fun hashCode(): Int {
        var result = typeId
        result = 31 * result + streamId
        result = 31 * result + payload.contentHashCode()
        return result
    }
}

private data class ChunkHeader(
    var timestamp: Int = 0,
    var length: Int = 0,
    var typeId: Int = 0,
    var streamId: Int = 0,
    /** Whether the fmt 0/1/2 chunk that started this message used the
     * 4-byte extended timestamp field */
    var extendedTimestamp: Boolean = false,
)

class ChunkReader(private val input: InputStream) {
    private var chunkSize = 128
    private val headers = HashMap<Int, ChunkHeader>()
    private val partial = HashMap<Int, ByteArray>()
    private val partialLength = HashMap<Int, Int>()

    /** Raw bytes read off the wire so far, for the Acknowledgement a peer
     * that respects its own Window Ack Size expects back */
    var bytesRead = 0L
        private set

    fun nextMessage(): RtmpMessage {
        while (true) {
            val (fmt, csid) = readBasicHeader()
            val previous = headers.getOrPut(csid) { ChunkHeader() }
            val header = readMessageHeader(fmt, previous)
            headers[csid] = header

            val have = partialLength.getOrDefault(csid, 0)
            val want = minOf(chunkSize, header.length - have)
            val piece = readFully(want)

            val buf = partial.getOrPut(csid) { ByteArray(header.length) }
            val target = if (buf.size >= header.length) buf else ByteArray(header.length)
            piece.copyInto(target, have)
            partial[csid] = target
            partialLength[csid] = have + piece.size

            if (have + piece.size < header.length) continue // more chunks to come

            partialLength[csid] = 0
            val payload = if (target.size == header.length) target else target.copyOf(header.length)
            if (header.typeId == TYPE_SET_CHUNK_SIZE) {
                chunkSize = be32(payload).coerceAtLeast(1)
                continue
            }
            return RtmpMessage(header.typeId, header.streamId, payload)
        }
    }

    private fun readBasicHeader(): Pair<Int, Int> {
        val b0 = readFully(1)[0].toInt() and 0xFF
        val fmt = (b0 ushr 6) and 0x03
        return when (val low = b0 and 0x3F) {
            0 -> fmt to (readFully(1)[0].toInt() and 0xFF) + 64
            1 -> {
                val bytes = readFully(2)
                fmt to (((bytes[1].toInt() and 0xFF) shl 8) or (bytes[0].toInt() and 0xFF)) + 64
            }

            else -> fmt to low
        }
    }

    private fun readMessageHeader(fmt: Int, previous: ChunkHeader): ChunkHeader {
        if (fmt == 3) {
            val header = previous.copy()
            if (previous.extendedTimestamp) readFully(4)
            return header
        }

        val header =
            ChunkHeader(previous.timestamp, previous.length, previous.typeId, previous.streamId)
        val timestampField = be24(readFully(3))
        if (fmt <= 1) {
            header.length = be24(readFully(3))
            header.typeId = readFully(1)[0].toInt() and 0xFF
        }
        if (fmt == 0) {
            // Little-endian, unlike every other multibyte header field
            val b = readFully(4)
            header.streamId =
                (b[0].toInt() and 0xFF) or ((b[1].toInt() and 0xFF) shl 8) or
                        ((b[2].toInt() and 0xFF) shl 16) or ((b[3].toInt() and 0xFF) shl 24)
        }

        // Whether the 3-byte field above is a real value or just a flag
        // that it didn't fit, with the actual value following as 4 more
        // bytes, is a property of this specific chunk, not of time passing
        header.extendedTimestamp = timestampField == 0xFFFFFF
        val resolved = if (header.extendedTimestamp) be32(readFully(4)) else timestampField
        // fmt 0 carries an absolute timestamp; 1 and 2 carry a delta
        header.timestamp = if (fmt == 0) resolved else previous.timestamp + resolved
        return header
    }

    private fun readFully(count: Int): ByteArray {
        val buf = ByteArray(count)
        var read = 0
        while (read < count) {
            val n = input.read(buf, read, count - read)
            check(n >= 0) { "connection ended mid-chunk" }
            read += n
        }
        bytesRead += count
        return buf
    }

    companion object {
        const val TYPE_SET_CHUNK_SIZE = 1
        const val TYPE_ACKNOWLEDGEMENT = 3
        const val TYPE_WINDOW_ACK_SIZE = 5
        const val TYPE_SET_PEER_BANDWIDTH = 6
        const val TYPE_USER_CONTROL = 4
        const val TYPE_COMMAND_AMF0 = 20
        const val TYPE_AUDIO = 8
        const val TYPE_VIDEO = 9

        private fun be24(b: ByteArray) =
            ((b[0].toInt() and 0xFF) shl 16) or ((b[1].toInt() and 0xFF) shl 8) or (b[2].toInt() and 0xFF)

        private fun be32(b: ByteArray) =
            ((b[0].toInt() and 0xFF) shl 24) or ((b[1].toInt() and 0xFF) shl 16) or
                    ((b[2].toInt() and 0xFF) shl 8) or (b[3].toInt() and 0xFF)
    }
}

class ChunkWriter(private val output: OutputStream) {
    var chunkSize = 128

    @Synchronized
    fun write(csid: Int, typeId: Int, streamId: Int, payload: ByteArray) {
        val header = ByteArray(11)
        putBe24(header, 0, 0) // timestamp
        putBe24(header, 3, payload.size) // the whole message's length
        header[6] = typeId.toByte()
        header[7] = (streamId and 0xFF).toByte()
        header[8] = ((streamId ushr 8) and 0xFF).toByte()
        header[9] = ((streamId ushr 16) and 0xFF).toByte()
        header[10] = ((streamId ushr 24) and 0xFF).toByte()

        output.write(basicHeader(0, csid))
        output.write(header)
        output.write(payload, 0, minOf(chunkSize, payload.size))

        var offset = minOf(chunkSize, payload.size)
        while (offset < payload.size) {
            val end = minOf(offset + chunkSize, payload.size)
            output.write(basicHeader(3, csid))
            output.write(payload, offset, end - offset)
            offset = end
        }
        output.flush()
    }

    private fun basicHeader(fmt: Int, csid: Int): ByteArray = when {
        csid < 64 -> byteArrayOf(((fmt shl 6) or csid).toByte())
        csid < 64 + 256 -> byteArrayOf((fmt shl 6).toByte(), (csid - 64).toByte())
        else -> {
            val v = csid - 64
            byteArrayOf(
                ((fmt shl 6) or 1).toByte(),
                (v and 0xFF).toByte(),
                ((v ushr 8) and 0xFF).toByte()
            )
        }
    }

    private fun putBe24(b: ByteArray, offset: Int, value: Int) {
        b[offset] = ((value ushr 16) and 0xFF).toByte()
        b[offset + 1] = ((value ushr 8) and 0xFF).toByte()
        b[offset + 2] = (value and 0xFF).toByte()
    }
}
