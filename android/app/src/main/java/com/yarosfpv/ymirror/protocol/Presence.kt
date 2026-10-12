package com.yarosfpv.ymirror.protocol

enum class Change { ENTERED, LEFT }

class Presence private constructor(
    private val assumed: Boolean,
    private var showing: Boolean,
    private var startsSeen: Int,
    private var pingsSeen: Int,
) {
    private var unanswered = 0

    fun showing(): Boolean = showing

    fun pinged() {
        unanswered++
    }

    /**
     * Takes the counts of accepted start commands and answered pings so far.
     * Entering takes a start accepted since the last look, so one from before
     * they left doesn't count.
     */
    fun watch(starts: Int, pings: Int): Change? {
        if (assumed) return null
        if (pings != pingsSeen) {
            pingsSeen = pings
            unanswered = 0
        }
        val accepted = starts != startsSeen
        startsSeen = starts
        if (!showing && accepted) {
            showing = true
            unanswered = 0
            return Change.ENTERED
        }
        if (showing && unanswered >= LOST_AFTER) {
            showing = false
            return Change.LEFT
        }
        return null
    }

    companion object {
        private const val LOST_AFTER = 6
        fun since(starts: Int, pings: Int) = Presence(
            assumed = false,
            showing = false,
            startsSeen = starts,
            pingsSeen = pings
        )

        fun assumed() = Presence(assumed = true, showing = true, startsSeen = 0, pingsSeen = 0)
    }
}
