package com.yarosfpv.ymirror.rtmp

import com.yarosfpv.ymirror.protocol.toHex
import java.io.InputStream
import java.io.OutputStream
import java.net.Socket
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private fun readFully(input: InputStream, count: Int): ByteArray {
    val buf = ByteArray(count)
    var read = 0
    while (read < count) {
        val n = input.read(buf, read, count - read)
        check(n >= 0) { "connection ended" }
        read += n
    }
    return buf
}

/** A minimal RTMP *client*, playing OBS's side, to drive [RtmpServer] the
 * way OBS really would: handshake, connect/createStream/publish, then
 * video messages. Doesn't validate the server's responses byte-for-byte —
 * it only needs enough from each to know when it may proceed, same as a
 * real client would. */
private class FakeObs(private val socket: Socket) {
    private val input = socket.getInputStream()
    private val output = socket.getOutputStream()
    private val writer = ChunkWriter(output)
    private var seq = 0

    fun handshake() {
        output.write(byteArrayOf(0x03))
        output.write(ByteArray(1536))
        output.flush()
        readFully(input, 1) // S0
        val s1 = readFully(input, 1536)
        readFully(input, 1536) // S2
        output.write(s1) // C2: echo S1
        output.flush()
    }

    /** Reads and discards chunk-stream messages until one of `typeIds`
     * shows up (a real client would act on each of the others instead; a
     * test only needs to know its one message got there safely). */
    fun waitFor(reader: ChunkReader, vararg typeIds: Int): RtmpMessage {
        while (true) {
            val message = reader.nextMessage()
            if (message.typeId in typeIds) return message
        }
    }

    fun sendCommand(csid: Int, vararg values: Any?) {
        val w = Amf0.Writer()
        for (v in values) {
            when (v) {
                is String -> w.string(v)
                is Double -> w.number(v)
                null -> w.nullValue()
            }
        }
        writer.write(csid, ChunkReader.TYPE_COMMAND_AMF0, 0, w.build())
    }

    fun sendVideo(streamId: Int, payload: ByteArray, chunkSize: Int = 128) {
        writer.chunkSize = chunkSize
        writer.write(6, ChunkReader.TYPE_VIDEO, streamId, payload)
    }

    fun close() = socket.close()
}

class RtmpServerTest {
    private var server: RtmpServer? = null

    @After
    fun tearDown() {
        server?.close()
    }

    @Test
    fun a_real_publish_sequence_delivers_a_keyframe_with_its_parameter_sets() {
        val published = ArrayBlockingQueue<String>(4)
        val pictures = ArrayBlockingQueue<List<ByteArray>>(4)
        val gone = ArrayBlockingQueue<Unit>(4)
        val server = RtmpServer(
            onPublish = { published.add(it) },
            onPicture = { pictures.add(it) },
            onPublisherGone = { gone.add(Unit) },
        )
        this.server = server
        val port = server.listen(0)

        Socket("127.0.0.1", port).use { socket ->
            val obs = FakeObs(socket)
            obs.handshake()
            val reader = ChunkReader(socket.getInputStream())

            obs.sendCommand(3, "connect", 1.0, null)
            obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0) // _result for connect

            obs.sendCommand(3, "createStream", 2.0, null)
            val created = obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0)
            val createdArgs = Amf0.decode(created.payload)
            val streamId = (createdArgs[3] as Double).toInt()
            assertEquals(1, streamId)

            obs.sendCommand(3, "publish", 3.0, null, "mystream", "live")
            obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0) // onStatus Publish.Start
            assertEquals("mystream", published.poll(2, TimeUnit.SECONDS))

            // AVCDecoderConfigurationRecord: SPS [0x67, 0x64], PPS [0x68]
            val config = byteArrayOf(0x17, 0, 0, 0, 0) +
                byteArrayOf(
                    1, 100, 0, 42, 0xFF.toByte(), 0xE1.toByte(), 0, 2, 0x67, 0x64, 1, 0, 1, 0x68,
                )
            obs.sendVideo(streamId, config)

            // One keyframe NAL, 4-byte length prefix
            val idr = byteArrayOf(0x65, 1, 2)
            val frame = byteArrayOf(0x17, 1, 0, 0, 0) + byteArrayOf(0, 0, 0, idr.size.toByte()) + idr
            obs.sendVideo(streamId, frame)

            val nals = pictures.poll(2, TimeUnit.SECONDS)!!
            assertEquals(3, nals.size)
            assertArrayEquals(byteArrayOf(0x67, 0x64), nals[0]) // SPS prepended
            assertArrayEquals(byteArrayOf(0x68), nals[1]) // PPS prepended
            assertArrayEquals(idr, nals[2])
        }

        assertTrue("expected onPublisherGone after a clean disconnect", gone.poll(2, TimeUnit.SECONDS) != null)
    }

    @Test
    fun a_sender_past_its_window_gets_an_acknowledgement_back() {
        val server = RtmpServer(onPublish = {}, onPicture = {}, onPublisherGone = {})
        this.server = server
        val port = server.listen(0)

        Socket("127.0.0.1", port).use { socket ->
            val obs = FakeObs(socket)
            obs.handshake()
            val reader = ChunkReader(socket.getInputStream())

            obs.sendCommand(3, "connect", 1.0, null)
            obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0)
            obs.sendCommand(3, "createStream", 2.0, null)
            val created = obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0)
            val streamId = (Amf0.decode(created.payload)[3] as Double).toInt()
            obs.sendCommand(3, "publish", 3.0, null, "mystream", "live")
            obs.waitFor(reader, ChunkReader.TYPE_COMMAND_AMF0)

            // One NAL well past the Window Ack Size the server announced on
            // connect, so a single message is enough to cross it
            val nal = ByteArray(1_100_000).also { it[0] = 0x21 }
            val length = nal.size
            val lengthPrefix = byteArrayOf(
                ((length ushr 24) and 0xFF).toByte(),
                ((length ushr 16) and 0xFF).toByte(),
                ((length ushr 8) and 0xFF).toByte(),
                (length and 0xFF).toByte(),
            )
            val frame = byteArrayOf(0x17, 1, 0, 0, 0) + lengthPrefix + nal
            obs.sendVideo(streamId, frame, chunkSize = 16384)

            val ack = obs.waitFor(reader, ChunkReader.TYPE_ACKNOWLEDGEMENT)
            val total = ((ack.payload[0].toInt() and 0xFF) shl 24) or
                ((ack.payload[1].toInt() and 0xFF) shl 16) or
                ((ack.payload[2].toInt() and 0xFF) shl 8) or (ack.payload[3].toInt() and 0xFF)
            assertTrue("expected at least 1,000,000 bytes acked, got $total", total >= 1_000_000)
        }
    }

    @Test
    fun a_connection_that_never_publishes_is_not_reported_gone() {
        val gone = ArrayBlockingQueue<Unit>(4)
        val server = RtmpServer(onPublish = {}, onPicture = {}, onPublisherGone = { gone.add(Unit) })
        this.server = server
        val port = server.listen(0)

        Socket("127.0.0.1", port).use { socket ->
            FakeObs(socket).handshake()
        }

        assertTrue(gone.poll(1, TimeUnit.SECONDS) == null)
    }
}
