package com.yarosfpv.ymirror.rtmp

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Same byte shapes as the Pi's `bridge/src/input/flv.test.rs` (this is the
 * same AVCVideoPacket format — FLV's video tag body and RTMP's video
 * message payload are identical), so the two are cross-checked against the
 * same understanding of the format. */
class VideoTagTest {
    @Test
    fun reads_the_parameter_sets_from_a_config_record() {
        val body = byteArrayOf(0x17, 0, 0, 0, 0) +
            byteArrayOf(
                1, 100, 0, 42, 0xFF.toByte(), 0xE1.toByte(), 0, 2, 0x67, 0x64, 1, 0, 1, 0x68,
            )
        val item = VideoTag().parse(body) as VideoTag.Item.Config
        assertArrayEquals(byteArrayOf(0x67, 0x64), item.sps)
        assertArrayEquals(byteArrayOf(0x68), item.pps)
    }

    @Test
    fun reads_the_nal_units_of_a_frame() {
        fun lengthPrefixed(nal: ByteArray): ByteArray {
            val len = byteArrayOf(0, 0, 0, nal.size.toByte())
            return len + nal
        }
        val body = byteArrayOf(0x27, 1, 0, 0, 0) +
            lengthPrefixed(byteArrayOf(0x65, 1, 2)) +
            lengthPrefixed(byteArrayOf(0x06, 9))
        val item = VideoTag().parse(body) as VideoTag.Item.Frame
        assertEquals(2, item.nals.size)
        assertArrayEquals(byteArrayOf(0x65, 1, 2), item.nals[0])
        assertArrayEquals(byteArrayOf(0x06, 9), item.nals[1])
    }

    @Test
    fun the_length_size_from_config_applies_to_later_frames() {
        // A 2-byte length prefix (lengthSizeMinusOne = 1), announced by the
        // config record, then a frame using that same size
        val config = byteArrayOf(0x17, 0, 0, 0, 0) +
            byteArrayOf(1, 100, 0, 42, 0x01, 0xE0.toByte(), 0, 0)
        val tag = VideoTag()
        tag.parse(config)

        val nal = byteArrayOf(0x65, 9, 9)
        val body = byteArrayOf(0x27, 1, 0, 0, 0) + byteArrayOf(0, nal.size.toByte()) + nal
        val item = tag.parse(body) as VideoTag.Item.Frame
        assertEquals(1, item.nals.size)
        assertArrayEquals(nal, item.nals[0])
    }

    @Test
    fun skips_a_codec_that_is_not_avc() {
        // Frame type nibble 1 (keyframe), codec id 12 (HEVC) — bit pattern
        // the top-bit check wouldn't catch, the codec id itself has to
        assertNull(VideoTag().parse(byteArrayOf(0x1C, 1, 0, 0, 0, 0, 0)))
    }

    @Test
    fun an_unrecognised_packet_type_is_null() {
        assertNull(VideoTag().parse(byteArrayOf(0x27, 2, 0, 0, 0, 1, 2)))
    }

    @Test
    fun too_short_to_be_a_real_tag_is_null() {
        assertNull(VideoTag().parse(byteArrayOf(0x27, 1, 0, 0)))
    }

    @Test
    fun an_empty_config_record_still_parses_as_empty() {
        val body = byteArrayOf(0x17, 0, 0, 0, 0, 0)
        val item = VideoTag().parse(body) as VideoTag.Item.Config
        assertNull(item.sps)
        assertNull(item.pps)
        assertTrue(true)
    }
}
