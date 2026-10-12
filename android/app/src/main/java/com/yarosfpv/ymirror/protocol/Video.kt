package com.yarosfpv.ymirror.protocol

/**
 * Wraps an H.264 access unit into the goggles' video packets. A port of the
 * Pi's `bridge/src/output/video.rs`. The 59-byte header is mostly fixed magic
 * the goggles insist on; the fields that vary are the length, the sequence,
 * the timestamp, the per-picture first/last flags, and two checksums.
 */
object Video {
    /** The most H.264 one packet carries. A bigger picture spans several. */
    const val MAX_CHUNK = 65404

    private const val HEADER = 59

    /** Where a packet sits in its picture. */
    data class Position(val first: Boolean, val last: Boolean)

    /**
     * One video packet, wrapped and ready to send: the header, the H.264 and a
     * CRC-16 over both. `sequence` counts packets, `timestamp` is milliseconds
     * shared by all packets of a picture.
     */
    fun packet(chunk: ByteArray, sequence: Int, timestamp: Int, at: Position): ByteArray {
        val h = ByteArray(HEADER)
        h.put(0, 0x55); h.put(1, 0x18); h.put(2, 0x08)
        h.putLe16(3, HEADER + chunk.size + 2)
        h.put(5, 0x60)
        h.putLe16(7, sequence and 0xFFFF)
        h.put(13, 0x02)
        h.put(15, 0x01)
        h.put(16, 0x01)
        h.put(18, 0x01)
        h.put(19, 0x1C)
        h.put(22, 0x09)
        h.put(24, 0x0B)
        h.put(25, 0x53)
        // Set on every packet of a picture that didn't fit in one
        h.put(28, if (at.first && at.last) 0 else 1)
        h.put(29, if (at.last) 1 else 0)
        h.putLe32(31, sequence)
        h.putLe32(35, timestamp)
        h.put(39, 0xFF); h.put(40, 0xFF); h.put(41, 0xFF); h.put(42, 0xFF)
        h.put(43, 0x20)
        h.putLe32(47, chunk.size)
        h.put(51, if (at.first) 1 else 0)
        // A checksum of the header so far, in the middle of it. The goggles
        // show nothing if it's wrong
        h.put(23, Duml.crc8(h.copyOfRange(0, 23)))

        val inner = h + chunk
        val crc = Duml.crc16(inner)
        return Duml.wrap(Duml.VIDEO_PORT, inner + bytes(crc and 0xFF, (crc ushr 8) and 0xFF))
    }

    /** A picture as the packets that carry it. */
    fun packets(picture: ByteArray, firstSequence: Int, timestamp: Int): List<ByteArray> {
        val count = maxOf(1, (picture.size + MAX_CHUNK - 1) / MAX_CHUNK)
        return (0 until count).map { i ->
            val from = i * MAX_CHUNK
            val chunk = if (from < picture.size) {
                picture.copyOfRange(from, minOf(from + MAX_CHUNK, picture.size))
            } else {
                ByteArray(0)
            }
            val at = Position(first = i == 0, last = i == count - 1)
            // Int addition wraps like the Pi's wrapping_add
            packet(chunk, firstSequence + i, timestamp, at)
        }
    }
}
