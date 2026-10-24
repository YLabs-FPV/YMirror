package com.yarosfpv.ymirror.link

import com.yarosfpv.ymirror.protocol.toHex
import java.io.InputStream
import java.net.Socket
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LinkServerTest {
    private var server: LinkServer? = null

    @After
    fun tearDown() {
        server?.close()
    }

    private fun hello(width: Int = 1920, height: Int = 1080, fps: Int = 60, name: String = "test"): ByteArray {
        val nameBytes = name.toByteArray(Charsets.UTF_8)
        val body = ByteArray(12 + nameBytes.size)
        "YMIR".toByteArray(Charsets.US_ASCII).copyInto(body, 0)
        body[4] = 1 // version
        body[6] = (width and 0xFF).toByte(); body[7] = ((width ushr 8) and 0xFF).toByte()
        body[8] = (height and 0xFF).toByte(); body[9] = ((height ushr 8) and 0xFF).toByte()
        body[10] = (fps and 0xFF).toByte(); body[11] = ((fps ushr 8) and 0xFF).toByte()
        nameBytes.copyInto(body, 12)
        val out = ByteArray(5 + body.size)
        out[0] = Wire.HELLO.toByte()
        out[1] = (body.size and 0xFF).toByte()
        body.copyInto(out, 5)
        return out
    }

    private fun readMessage(input: InputStream): Pair<Int, ByteArray> {
        val header = ByteArray(5)
        var read = 0
        while (read < 5) {
            val n = input.read(header, read, 5 - read)
            check(n >= 0) { "connection closed" }
            read += n
        }
        val kind = header[0].toInt() and 0xFF
        val length = (header[1].toInt() and 0xFF) or ((header[2].toInt() and 0xFF) shl 8) or
            ((header[3].toInt() and 0xFF) shl 16) or ((header[4].toInt() and 0xFF) shl 24)
        val body = ByteArray(length)
        read = 0
        while (read < length) {
            val n = input.read(body, read, length - read)
            check(n >= 0) { "connection closed" }
            read += n
        }
        return kind to body
    }

    @Test
    fun greets_and_delivers_pictures() {
        val hellos = ArrayBlockingQueue<Wire.Hello>(4)
        val pictures = ArrayBlockingQueue<List<ByteArray>>(4)
        val gone = ArrayBlockingQueue<Unit>(4)
        val server = LinkServer(
            onHello = { hellos.add(it) },
            onPicture = { pictures.add(it) },
            onSenderGone = { gone.add(Unit) },
        )
        this.server = server
        val port = server.listen(0)

        Socket("127.0.0.1", port).use { socket ->
            socket.getOutputStream().write(hello(name = "pc"))
            socket.getOutputStream().flush()

            val (welcomeKind, welcomeBody) = readMessage(socket.getInputStream())
            assertEquals(0x81, welcomeKind)
            assertEquals("0100", welcomeBody.toHex())

            val sentHello = hellos.poll(2, TimeUnit.SECONDS)
            assertEquals(1920, sentHello?.width)
            assertEquals("pc", sentHello?.name)

            // keyframe, timestamp 0x01020304, picture bytes 00 00 00 01 09 f0
            val body = byteArrayOf(1, 4, 3, 2, 1, 0, 0, 0, 1, 0x09.toByte(), 0xf0.toByte())
            val msg = ByteArray(5 + body.size)
            msg[0] = Wire.PICTURE.toByte()
            msg[1] = (body.size and 0xFF).toByte()
            body.copyInto(msg, 5)
            socket.getOutputStream().write(msg)
            socket.getOutputStream().flush()

            val nals = pictures.poll(2, TimeUnit.SECONDS)
            assertEquals(1, nals?.size)
            assertEquals("09f0", nals?.get(0)?.toHex())

            server.status(Wire.State.SHOWING, 1, 0)
            val (statusKind, _) = readMessage(socket.getInputStream())
            assertEquals(0x82, statusKind)
        }

        assertTrue("expected onSenderGone after a clean disconnect", gone.poll(2, TimeUnit.SECONDS) != null)
    }

    @Test
    fun a_connection_that_never_says_hello_is_not_reported_gone() {
        val gone = ArrayBlockingQueue<Unit>(4)
        val server = LinkServer(onHello = {}, onPicture = {}, onSenderGone = { gone.add(Unit) })
        this.server = server
        val port = server.listen(0)

        Socket("127.0.0.1", port).close()

        assertNull("an ungreeted connection ending shouldn't fire onSenderGone", gone.poll(1, TimeUnit.SECONDS))
    }

    @Test
    fun a_new_connection_replaces_the_old_one_without_reporting_it_gone() {
        val hellos = ArrayBlockingQueue<Wire.Hello>(4)
        val gone = ArrayBlockingQueue<Unit>(4)
        val server = LinkServer(onHello = { hellos.add(it) }, onPicture = {}, onSenderGone = { gone.add(Unit) })
        this.server = server
        val port = server.listen(0)

        val first = Socket("127.0.0.1", port)
        first.getOutputStream().write(hello(name = "first"))
        first.getOutputStream().flush()
        assertEquals("first", hellos.poll(2, TimeUnit.SECONDS)?.name)

        // A second sender connects without the first disconnecting
        Socket("127.0.0.1", port).use { second ->
            second.getOutputStream().write(hello(name = "second"))
            second.getOutputStream().flush()
            assertEquals("second", hellos.poll(2, TimeUnit.SECONDS)?.name)
        }

        // The first socket's own ending shouldn't fire onSenderGone: it was
        // already superseded, not the current connection
        first.close()
        assertTrue(gone.poll(1, TimeUnit.SECONDS) != null) // the second socket's clean close
        assertNull(gone.poll(500, TimeUnit.MILLISECONDS))
    }
}
