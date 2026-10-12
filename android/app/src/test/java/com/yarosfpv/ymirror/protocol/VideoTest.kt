package com.yarosfpv.ymirror.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class VideoTest {
    private fun inner(packet: ByteArray): ByteArray = packet.copyOfRange(8, packet.size)

    @Test
    fun matches_the_reference_packet_byte_for_byte() {
        val whole = Video.Position(first = true, last = true)
        val packet = Video.packet(bytes(0, 0, 0, 1, 9, 0xF0), 7, 0x6B2F1234, whole)
        assertEquals(
            "55cc4a5743000000" +
                    "551808430060000700000000000200010100011c000009b20b5300000001000700000034122f6b" +
                    "ffffffff20000000060000000100000000000000" +
                    "0000000109f0" +
                    "240f",
            packet.toHex(),
        )
    }

    @Test
    fun a_picture_that_fits_is_one_packet() {
        val out = Video.packets(ByteArray(1000) { 1 }, 5, 99)
        assertEquals(1, out.size)
        val p = inner(out[0])
        assertEquals(0, p[28].toInt())
        assertEquals(1, p[29].toInt())
        assertEquals(1, p[51].toInt())
    }

    @Test
    fun a_big_picture_is_split_and_flagged() {
        val picture = ByteArray(Video.MAX_CHUNK * 2 + 10) { 7 }
        val out = Video.packets(picture, 40, 1234)
        assertEquals(3, out.size)
        val flags =
            out.map { Triple(inner(it)[28].toInt(), inner(it)[29].toInt(), inner(it)[51].toInt()) }
        assertEquals(listOf(Triple(1, 0, 1), Triple(1, 0, 0), Triple(1, 1, 0)), flags)
        val sequences = out.map { inner(it)[31].toInt() }
        assertEquals(listOf(40, 41, 42), sequences)
        val carried = out.sumOf { inner(it).size - 59 - 2 }
        assertEquals(picture.size, carried)
        // All of one picture, so all one moment
        assertTrue(out.all {
            inner(it).copyOfRange(35, 39).toHex() == bytes(
                1234 and 0xFF,
                (1234 ushr 8) and 0xFF,
                0,
                0
            ).toHex()
        })
    }

    @Test
    fun both_checksums_cover_what_they_should() {
        val out = Video.packets(ByteArray(77) { 3 }, 1, 2)
        val p = inner(out[0])
        assertEquals(Duml.crc8(p.copyOfRange(0, 23)), p[23].toInt() and 0xFF)
        val body = p.copyOfRange(0, p.size - 2)
        val crc = p.copyOfRange(p.size - 2, p.size)
        assertEquals(
            bytes(Duml.crc16(body) and 0xFF, (Duml.crc16(body) ushr 8) and 0xFF).toHex(),
            crc.toHex()
        )
    }
}
