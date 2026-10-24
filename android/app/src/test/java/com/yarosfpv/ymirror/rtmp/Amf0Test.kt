package com.yarosfpv.ymirror.rtmp

import com.yarosfpv.ymirror.protocol.toHex
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class Amf0Test {
    @Test
    fun writes_a_command_name_and_transaction_id_byte_for_byte() {
        val bytes = Amf0.Writer().string("connect").number(1.0).build()
        assertEquals("02" + "0007" + "636f6e6e656374" + "00" + "3ff0000000000000", bytes.toHex())
    }

    @Test
    fun decodes_what_it_writes() {
        val bytes = Amf0.Writer()
            .string("publish")
            .number(5.0)
            .nullValue()
            .string("mystream")
            .obj("app" to "live", "fine" to true)
            .build()
        val values = Amf0.decode(bytes)
        assertEquals(listOf("publish", 5.0, null, "mystream", null), values)
    }

    @Test
    fun skips_an_ecma_array_to_reach_what_follows() {
        // An empty ECMA array (count 0, straight to the end marker), then a string
        val array = byteArrayOf(0x08.toByte(), 0, 0, 0, 0, 0, 0, 0x09)
        val tail = Amf0.Writer().string("after").build()
        val values = Amf0.decode(array + tail)
        assertEquals(listOf(null, "after"), values)
    }

    @Test
    fun an_unterminated_object_stops_the_read_there() {
        val bytes = byteArrayOf(0x03.toByte(), 0, 1, 'a'.code.toByte(), 0x00) // starts a property, no value, no end
        assertEquals(emptyList<Any?>(), Amf0.decode(bytes))
    }

    @Test
    fun empty_body_decodes_to_nothing() {
        assertNull(Amf0.decode(ByteArray(0)).firstOrNull())
        assertEquals(0, Amf0.decode(ByteArray(0)).size)
    }
}
