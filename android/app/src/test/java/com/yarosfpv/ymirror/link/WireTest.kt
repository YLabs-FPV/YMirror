package com.yarosfpv.ymirror.link

import com.yarosfpv.ymirror.protocol.toHex
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Byte-exact against the test vectors in `docs/LINK_PROTOCOL.md` §4. */
class WireTest {
    private fun hex(s: String): ByteArray =
        ByteArray(s.length / 2) { ((Character.digit(s[it * 2], 16) shl 4) + Character.digit(s[it * 2 + 1], 16)).toByte() }

    @Test
    fun welcome_matches_the_reference() {
        assertEquals("8102000000" + "0100", Wire.welcome().toHex())
    }

    @Test
    fun status_matches_the_reference() {
        val wire = Wire.status(Wire.State.SHOWING, shown = 1000, skipped = 3)
        assertEquals("8209000000" + "02" + "e8030000" + "03000000", wire.toHex())
    }

    @Test
    fun need_keyframe_matches_the_reference() {
        assertEquals("8300000000", Wire.needKeyframe().toHex())
    }

    @Test
    fun notice_matches_the_reference() {
        val wire = Wire.notice(Wire.Level.FATAL, "no")
        assertEquals("8403000000" + "02" + "6e6f", wire.toHex())
    }

    @Test
    fun parses_the_reference_hello() {
        // version 1, 1920x1080, 60 fps, name "pc"
        val body = hex("594d4952" + "0100" + "8007" + "3804" + "3c00" + "7063")
        val hello = Wire.Hello.parse(body).getOrThrow()
        assertEquals(1920, hello.width)
        assertEquals(1080, hello.height)
        assertEquals(60, hello.fps)
        assertEquals("pc", hello.name)
    }

    @Test
    fun refuses_what_is_not_a_sender() {
        assertTrue(Wire.Hello.parse(hex("00000000" + "0100" + "8007" + "3804" + "3c00")).isFailure)
    }

    @Test
    fun refuses_a_version_it_does_not_speak() {
        val body = hex("594d4952" + "0200" + "8007" + "3804" + "3c00")
        val error = Wire.Hello.parse(body).exceptionOrNull()
        assertEquals("protocol version 2, this ymirror speaks 1", error?.message)
    }

    @Test
    fun parses_the_reference_picture() {
        // keyframe, timestamp 0x01020304, picture bytes 00 00 00 01 09 f0
        val body = hex("01" + "04030201" + "0000000109f0")
        val nals = Wire.picture(body)!!
        assertEquals(1, nals.size)
        assertEquals("09f0", nals[0].toHex())
    }

    @Test
    fun splits_several_nals_of_either_start_code_length() {
        val body = hex("00" + "00000000" + "000001aa" + "00000001bb")
        val nals = Wire.picture(body)!!
        assertEquals(listOf("aa", "bb"), nals.map { it.toHex() })
    }

    @Test
    fun a_message_split_across_reads_waits_for_the_rest() {
        val reader = Wire.Reader()
        val whole = Wire.needKeyframe()
        reader.push(whole.copyOfRange(0, 2))
        assertNull(reader.nextMessage())
        reader.push(whole.copyOfRange(2, whole.size))
        val (kind, body) = reader.nextMessage()!!
        assertEquals(0x83, kind)
        assertEquals(0, body.size)
        assertNull(reader.nextMessage())
    }

    @Test(expected = Wire.TooLong::class)
    fun a_body_too_long_to_be_real_is_an_error() {
        val reader = Wire.Reader()
        val header = ByteArray(5)
        header[0] = 1
        header[1] = 0xFF.toByte()
        header[2] = 0xFF.toByte()
        header[3] = 0xFF.toByte()
        header[4] = 0x7F
        reader.push(header)
        reader.nextMessage()
    }

    @Test
    fun reads_several_messages_queued_in_one_push() {
        val reader = Wire.Reader()
        reader.push(Wire.welcome() + Wire.needKeyframe())
        assertEquals(0x81, reader.nextMessage()!!.first)
        assertEquals(0x83, reader.nextMessage()!!.first)
        assertNull(reader.nextMessage())
    }
}
