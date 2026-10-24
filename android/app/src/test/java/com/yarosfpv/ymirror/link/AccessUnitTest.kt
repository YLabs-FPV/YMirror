package com.yarosfpv.ymirror.link

import com.yarosfpv.ymirror.protocol.toHex
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AccessUnitTest {
    private fun nal(type: Int, vararg rest: Int): ByteArray =
        byteArrayOf(type.toByte(), *rest.map { it.toByte() }.toByteArray())

    @Test
    fun keeps_parameter_sets_and_slices_in_order() {
        val sps = nal(7, 0xAA)
        val pps = nal(8, 0xBB)
        val idr = nal(0x65, 0xCC) // ref_idc 3, type 5 (IDR)
        val (bytes, keyframe) = AccessUnit.build(listOf(sps, pps, idr))!!
        assertTrue(keyframe)
        assertEquals(
            "00000001" + "07aa" + "00000001" + "08bb" + "00000001" + "65cc",
            bytes.toHex(),
        )
    }

    @Test
    fun drops_sei_and_other_extras() {
        val aud = nal(9, 0xF0) // access unit delimiter
        val sei = nal(6, 0x01)
        val slice = nal(0x21, 0xDD) // ref_idc 1, type 1 (non-IDR slice)
        val (bytes, keyframe) = AccessUnit.build(listOf(aud, sei, slice))!!
        assertTrue(!keyframe)
        assertEquals("00000001" + "21dd", bytes.toHex())
    }

    @Test
    fun nothing_worth_showing_is_null() {
        assertNull(AccessUnit.build(listOf(nal(9), nal(6))))
        assertNull(AccessUnit.build(emptyList()))
    }

    @Test
    fun counts_slice_nals_only() {
        val sps = nal(7, 0xAA)
        val slice1 = nal(0x21, 0xDD)
        val slice2 = nal(0x21, 0xEE)
        assertEquals(0, AccessUnit.sliceCount(listOf(sps, nal(9), nal(6))))
        assertEquals(1, AccessUnit.sliceCount(listOf(sps, slice1)))
        assertEquals(2, AccessUnit.sliceCount(listOf(sps, slice1, slice2)))
    }
}
