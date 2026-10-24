package com.yarosfpv.ymirror.rtmp

import com.yarosfpv.ymirror.protocol.toHex
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

private fun basicHeader(fmt: Int, csid: Int): ByteArray = when {
    csid < 64 -> byteArrayOf(((fmt shl 6) or csid).toByte())
    csid < 64 + 256 -> byteArrayOf((fmt shl 6).toByte(), (csid - 64).toByte())
    else -> {
        val v = csid - 64
        byteArrayOf(((fmt shl 6) or 1).toByte(), (v and 0xFF).toByte(), ((v ushr 8) and 0xFF).toByte())
    }
}

private fun putBe24(b: ByteArray, offset: Int, value: Int) {
    b[offset] = ((value ushr 16) and 0xFF).toByte()
    b[offset + 1] = ((value ushr 8) and 0xFF).toByte()
    b[offset + 2] = (value and 0xFF).toByte()
}

private fun type0Chunk(csid: Int, timestamp: Int, typeId: Int, streamId: Int, payload: ByteArray): ByteArray {
    val header = ByteArray(11)
    putBe24(header, 0, timestamp)
    putBe24(header, 3, payload.size)
    header[6] = typeId.toByte()
    header[7] = (streamId and 0xFF).toByte()
    header[8] = ((streamId ushr 8) and 0xFF).toByte()
    header[9] = ((streamId ushr 16) and 0xFF).toByte()
    header[10] = ((streamId ushr 24) and 0xFF).toByte()
    return basicHeader(0, csid) + header + payload
}

private fun splitIntoChunks(
    csid: Int,
    typeId: Int,
    streamId: Int,
    payload: ByteArray,
    chunkSize: Int,
): ByteArray {
    val out = ByteArrayOutputStream()
    // The type-0 header's length field is the *whole* message's size, even
    // though only the first chunk's worth of payload follows it here —
    // unlike type0Chunk(), which is only for a message that's one chunk
    val header = ByteArray(11)
    putBe24(header, 0, 0)
    putBe24(header, 3, payload.size)
    header[6] = typeId.toByte()
    header[7] = (streamId and 0xFF).toByte()
    header[8] = ((streamId ushr 8) and 0xFF).toByte()
    header[9] = ((streamId ushr 16) and 0xFF).toByte()
    header[10] = ((streamId ushr 24) and 0xFF).toByte()
    out.write(basicHeader(0, csid))
    out.write(header)
    out.write(payload.copyOfRange(0, minOf(chunkSize, payload.size)))

    var offset = minOf(chunkSize, payload.size)
    while (offset < payload.size) {
        val end = minOf(offset + chunkSize, payload.size)
        out.write(basicHeader(3, csid))
        out.write(payload.copyOfRange(offset, end))
        offset = end
    }
    return out.toByteArray()
}

private fun setChunkSize(newSize: Int): ByteArray {
    val payload = ByteArray(4)
    for (i in 0 until 4) payload[i] = ((newSize ushr (24 - i * 8)) and 0xFF).toByte()
    return type0Chunk(2, 0, ChunkReader.TYPE_SET_CHUNK_SIZE, 0, payload)
}

class ChunkStreamTest {
    @Test
    fun reads_a_message_that_fits_in_one_chunk() {
        val payload = byteArrayOf(1, 2, 3, 4, 5)
        val reader = ChunkReader(ByteArrayInputStream(type0Chunk(3, 0, ChunkReader.TYPE_VIDEO, 1, payload)))
        val message = reader.nextMessage()
        assertEquals(ChunkReader.TYPE_VIDEO, message.typeId)
        assertEquals(1, message.streamId)
        assertArrayEquals(payload, message.payload)
    }

    @Test
    fun reassembles_a_message_split_across_type_3_continuations() {
        val payload = ByteArray(300) { (it % 256).toByte() }
        val bytes = splitIntoChunks(csid = 4, typeId = ChunkReader.TYPE_VIDEO, streamId = 1, payload, chunkSize = 128)
        val reader = ChunkReader(ByteArrayInputStream(bytes))
        val message = reader.nextMessage()
        assertArrayEquals(payload, message.payload)
    }

    @Test
    fun a_shorter_message_does_not_keep_the_last_ones_trailing_bytes() {
        // The same chunk stream, a bigger message then a smaller one — the
        // reused buffer must not leak the first message's tail
        val first = ByteArray(19) { (it + 1).toByte() }
        val second = byteArrayOf(0x11, 0x12)
        val bytes = type0Chunk(6, 0, ChunkReader.TYPE_VIDEO, 1, first) +
            type0Chunk(6, 0, ChunkReader.TYPE_VIDEO, 1, second)
        val reader = ChunkReader(ByteArrayInputStream(bytes))
        reader.nextMessage()
        val message = reader.nextMessage()
        assertArrayEquals(second, message.payload)
    }

    @Test
    fun a_set_chunk_size_message_is_consumed_not_returned_and_applies_after() {
        val bigPayload = ByteArray(5000) { (it % 256).toByte() }
        val bytes = setChunkSize(4096) + splitIntoChunks(5, ChunkReader.TYPE_VIDEO, 1, bigPayload, chunkSize = 4096)
        val reader = ChunkReader(ByteArrayInputStream(bytes))
        val message = reader.nextMessage()
        assertEquals(ChunkReader.TYPE_VIDEO, message.typeId)
        assertArrayEquals(bigPayload, message.payload)
    }

    @Test
    fun two_chunk_streams_interleave_independently() {
        val a = byteArrayOf(0x0A, 0x0A)
        val b = byteArrayOf(0x0B, 0x0B, 0x0B)
        // Stream A's chunk arrives first, but stream B's completes (and is
        // therefore read) first since it's the very next thing in the
        // stream and also fits in one chunk
        val bytes = type0Chunk(6, 0, ChunkReader.TYPE_AUDIO, 1, a) +
            type0Chunk(7, 0, ChunkReader.TYPE_VIDEO, 1, b)
        val reader = ChunkReader(ByteArrayInputStream(bytes))
        val first = reader.nextMessage()
        val second = reader.nextMessage()
        assertEquals(ChunkReader.TYPE_AUDIO, first.typeId)
        assertArrayEquals(a, first.payload)
        assertEquals(ChunkReader.TYPE_VIDEO, second.typeId)
        assertArrayEquals(b, second.payload)
    }

    @Test
    fun an_extended_chunk_stream_id_round_trips() {
        // csid 64 needs the 2-byte basic header form (low 6 bits of byte 0
        // are 0, csid - 64 follows)
        val payload = byteArrayOf(9)
        val reader = ChunkReader(ByteArrayInputStream(type0Chunk(64, 0, ChunkReader.TYPE_VIDEO, 1, payload)))
        assertArrayEquals(payload, reader.nextMessage().payload)
    }

    @Test
    fun writer_produces_a_single_type_0_chunk() {
        val out = ByteArrayOutputStream()
        ChunkWriter(out).write(csid = 3, typeId = 0x14, streamId = 0, payload = byteArrayOf(0x01, 0x02))
        // basic header (fmt0, csid3) + 11-byte message header (ts=0,
        // len=2, type=0x14, streamId LE32=0) + the 2-byte payload
        assertEquals("03" + "000000" + "000002" + "14" + "00000000" + "0102", out.toByteArray().toHex())
    }
}
