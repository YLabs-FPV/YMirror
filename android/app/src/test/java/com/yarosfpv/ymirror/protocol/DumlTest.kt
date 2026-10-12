package com.yarosfpv.ymirror.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DumlTest {
    @Test
    fun checksums_match_the_reference() {
        assertEquals(0x03, Duml.crc8(bytes(0x55, 0x13, 0x04)))
        assertEquals(0x7109, Duml.crc16("123456789".toByteArray()))
    }

    @Test
    fun builds_the_ping_byte_for_byte() {
        val ping = Duml.build(0x1C, 0x0200, Duml.FLAGS_REQUEST, 0, 0, bytes(0, 0, 0x20, 0, 0, 0))
        assertEquals("55130403021c00024000000000200000003372", ping.toHex())
        assertEquals(
            "55cc49571300000055130403021c00024000000000200000003372",
            Duml.wrap(Duml.COMMAND_PORT, ping).toHex(),
        )
    }

    @Test
    fun reads_back_what_it_builds() {
        val bytes = Duml.build(0x1C, 0x1234, 0xC0, 0x0B, 0x1A, bytes(0xD6))
        val frame = Frame.parse(bytes)!!
        assertEquals(Duml.APP, frame.src)
        assertEquals(0x1234, frame.seq)
        assertEquals(0xC0, frame.flags)
        assertEquals(0x0B, frame.cmdSet)
        assertEquals(0x1A, frame.cmdId)
        assertEquals("d6", frame.payload.toHex())
        assertTrue(frame.isResponse)
        assertNull(Frame.parse(bytes.copyOfRange(0, 10)))
    }

    @Test
    fun unwraps_payloads_split_across_reads() {
        val stream = bytes(0xAA, 0x55) +
                Duml.wrap(0x7530, bytes(1, 2, 3)) +
                Duml.wrap(0x7530, bytes(4))
        val unwrapper = Unwrapper()
        val out = ArrayList<String>()
        var i = 0
        while (i < stream.size) {
            unwrapper.push(stream.copyOfRange(i, minOf(i + 3, stream.size)))
            i += 3
            while (true) {
                val payload = unwrapper.nextPayload() ?: break
                out.add(payload.toHex())
            }
        }
        assertEquals(listOf("010203", "04"), out)
    }
}
