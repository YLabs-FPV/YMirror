package com.yarosfpv.ymirror.rtmp

import java.io.InputStream
import java.io.OutputStream
import kotlin.random.Random

object Handshake {
    private const val VERSION = 0x03
    private const val C1_SIZE = 1536

    @Throws(java.io.IOException::class)
    fun server(input: InputStream, output: OutputStream) {
        readFully(input, 1) // C0

        val c1 = readFully(input, C1_SIZE)

        val s1 = ByteArray(C1_SIZE)
        // time = 0, zero = 0
        Random.nextBytes(s1, 8, C1_SIZE)

        output.write(byteArrayOf(VERSION.toByte()))
        output.write(s1)
        output.write(c1) // S2 is C1 echoed back
        output.flush()

        readFully(input, C1_SIZE) // C2
    }

    private fun readFully(input: InputStream, count: Int): ByteArray {
        val buf = ByteArray(count)
        var read = 0
        while (read < count) {
            val n = input.read(buf, read, count - read)
            check(n >= 0) { "connection ended during the handshake" }
            read += n
        }
        return buf
    }
}
