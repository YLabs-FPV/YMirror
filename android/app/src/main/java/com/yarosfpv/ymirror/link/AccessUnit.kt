package com.yarosfpv.ymirror.link

/**
 * Turns the NAL units of a Picture message into one access unit the
 * goggles' decoder takes, by keeping only what it understands (parameter
 * sets and slices) and dropping the rest (SEI, access unit delimiters,
 * filler)
 */
object AccessUnit {
    private const val SLICE = 1
    private const val IDR = 5
    private const val SPS = 7
    private const val PPS = 8
    private val KEPT = setOf(SLICE, IDR, SPS, PPS)
    private val START_CODE = byteArrayOf(0, 0, 0, 1)

    /** nal_unit_type, the low 5 bits of the header byte */
    private fun kind(nal: ByteArray): Int = if (nal.isEmpty()) 0 else nal[0].toInt() and 0x1F

    /** How many slice NALs (SLICE or IDR) are in one access unit — more
     * than one means the encoder isn't honouring `slices=1`, which the
     * goggles require (`docs/GOGGLES_PROTOCOL.md` §6). */
    fun sliceCount(nals: List<ByteArray>): Int = nals.count { kind(it) == SLICE || kind(it) == IDR }

    fun build(nals: List<ByteArray>): Pair<ByteArray, Boolean>? {
        val kept = nals.filter { kind(it) in KEPT }
        if (kept.isEmpty()) return null
        val keyframe = kept.any { kind(it) == IDR }
        val size = kept.sumOf { START_CODE.size + it.size }
        val out = ByteArray(size)
        var offset = 0
        for (nal in kept) {
            START_CODE.copyInto(out, offset)
            offset += START_CODE.size
            nal.copyInto(out, offset)
            offset += nal.size
        }
        return out to keyframe
    }
}
