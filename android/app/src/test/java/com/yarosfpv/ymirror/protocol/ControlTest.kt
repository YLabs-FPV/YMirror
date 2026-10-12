package com.yarosfpv.ymirror.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ControlTest {
    @Test
    fun starts_a_session_byte_for_byte_like_the_reference() {
        val control = Control()
        val start = control.start().map { it.toHex() }
        assertEquals(
            listOf(
                "55cc49571300000055130403021c00024000000000200000003372",
                "55cc49570e000000550e0466023c01024000ff00efc6",
                "55cc495716000000551604fc02bc020240004f0400000000ffffffff2b35",
                "55cc49571100000055110492021c0302400b1a010100002e07",
            ),
            start,
        )
        assertEquals(
            "55cc49571300000055130403021c0402400000000020000000662c",
            control.due(500).first().toHex(),
        )
    }

    @Test
    fun pings_every_half_second() {
        val control = Control()
        assertTrue(control.due(499).isEmpty())
        assertEquals(1, control.due(500).size)
        assertTrue(control.due(900).isEmpty())
        assertEquals(2, control.due(1600).size)
        assertEquals(2000L, control.nextPing())
    }

    @Test
    fun a_long_stall_is_not_made_up_for_in_a_burst() {
        val control = Control()
        assertEquals(1, control.due(60_000).size)
        assertEquals(60_500L, control.nextPing())
    }
}
