package com.yarosfpv.ymirror.rtmp

import java.io.PipedInputStream
import java.io.PipedOutputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class HandshakeTest {
    @Test
    fun exchanges_s0_s1_s2_and_accepts_c2() {
        // Client -> server pipe and server -> client pipe, so both sides can
        // write without the other having read yet (matching two real sockets)
        val toServer = PipedOutputStream()
        val fromClient = PipedInputStream(toServer, 4096)
        val toClient = PipedOutputStream()
        val fromServer = PipedInputStream(toClient, 4096)

        val c1 = ByteArray(1536) { (it % 251).toByte() }
        val serverThread = Thread { Handshake.server(fromClient, toClient) }.apply { start() }

        // C0 + C1
        toServer.write(byteArrayOf(0x03))
        toServer.write(c1)
        toServer.flush()

        val s0 = ByteArray(1)
        readFully(fromServer, s0)
        assertEquals(0x03, s0[0].toInt())

        val s1 = ByteArray(1536)
        readFully(fromServer, s1)
        // time (bytes 0-3) and the "zero" field (bytes 4-7) are both zero
        assertArrayEquals(ByteArray(8), s1.copyOfRange(0, 8))

        val s2 = ByteArray(1536)
        readFully(fromServer, s2)
        assertArrayEquals("S2 should be C1 echoed back", c1, s2)

        // C2: echoing S1 back, as a real client would
        toServer.write(s1)
        toServer.flush()

        serverThread.join(2000)
        assert(!serverThread.isAlive) { "server() should have returned once C2 arrived" }
    }

    private fun readFully(input: java.io.InputStream, into: ByteArray) {
        var read = 0
        while (read < into.size) {
            val n = input.read(into, read, into.size - read)
            check(n >= 0) { "stream ended early" }
            read += n
        }
    }
}
