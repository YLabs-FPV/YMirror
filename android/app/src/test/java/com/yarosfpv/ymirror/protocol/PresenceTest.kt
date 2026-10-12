package com.yarosfpv.ymirror.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PresenceTest {
    @Test
    fun enters_on_an_accepted_start_then_leaves_after_unanswered_pings() {
        val presence = Presence.since(starts = 0, pings = 0)
        assertFalse(presence.showing())

        // A start command gets accepted: the goggles are in the simulator
        assertEquals(Change.ENTERED, presence.watch(starts = 1, pings = 0))
        assertTrue(presence.showing())

        // Six pings go out with no new answer: they have left
        repeat(6) { presence.pinged() }
        assertEquals(Change.LEFT, presence.watch(starts = 1, pings = 0))
        assertFalse(presence.showing())
    }

    @Test
    fun an_answered_ping_clears_the_unanswered_run() {
        val presence = Presence.since(0, 0)
        presence.watch(1, 0) // entered
        repeat(5) { presence.pinged() }
        // An answer arrives (pings count moved), so the run resets
        assertNull(presence.watch(1, 1))
        repeat(5) { presence.pinged() }
        assertNull(presence.watch(1, 1)) // only five unanswered since, still showing
        assertTrue(presence.showing())
    }

    @Test
    fun assumed_never_changes() {
        val presence = Presence.assumed()
        assertTrue(presence.showing())
        assertNull(presence.watch(5, 5))
    }
}
