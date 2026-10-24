package com.yarosfpv.ymirror.rtmp

class VideoTag {
    /** Bytes in each NAL's length prefix, as the config record announces */
    private var lengthSize = 4

    fun parse(body: ByteArray): Item? {
        // The top bit marks the newer (enhanced RTMP) header layout, unused
        if (body.size <= 5 || (body[0].toInt() and 0x8F) != CODEC_AVC) return null
        return when (body[1].toInt()) {
            0 -> config(body.copyOfRange(5, body.size))
            1 -> Item.Frame(nals(body.copyOfRange(5, body.size)))
            else -> null
        }
    }

    private fun config(record: ByteArray): Item.Config {
        var sps: ByteArray? = null
        var pps: ByteArray? = null
        if (record.size > 5) {
            lengthSize = (record[4].toInt() and 3) + 1
            var pos = 5
            for (which in 0 until 2) {
                if (pos >= record.size) break
                val count = record[pos].toInt() and (if (which == 0) 0x1F else 0xFF)
                pos += 1
                for (i in 0 until count) {
                    if (pos + 2 > record.size) break
                    val len = be16(record, pos)
                    val end = minOf(pos + 2 + len, record.size)
                    val set = record.copyOfRange(pos + 2, end)
                    if (which == 0) sps = sps ?: set else pps = pps ?: set
                    pos += 2 + len
                }
            }
        }
        return Item.Config(sps, pps)
    }

    private fun nals(data: ByteArray): List<ByteArray> {
        val nals = ArrayList<ByteArray>()
        var pos = 0
        while (pos + lengthSize <= data.size) {
            val len = beN(data, pos, lengthSize)
            pos += lengthSize
            val end = minOf(pos + len, data.size)
            if (len > 0) nals.add(data.copyOfRange(pos, end))
            pos += len
        }
        return nals
    }

    sealed class Item {
        data class Config(val sps: ByteArray?, val pps: ByteArray?) : Item() {
            override fun equals(other: Any?): Boolean {
                if (this === other) return true
                if (javaClass != other?.javaClass) return false

                other as Config

                if (!sps.contentEquals(other.sps)) return false
                if (!pps.contentEquals(other.pps)) return false

                return true
            }

            override fun hashCode(): Int {
                var result = sps?.contentHashCode() ?: 0
                result = 31 * result + (pps?.contentHashCode() ?: 0)
                return result
            }
        }

        data class Frame(val nals: List<ByteArray>) : Item()
    }

    companion object {
        private const val CODEC_AVC = 7

        private fun be16(data: ByteArray, pos: Int): Int =
            ((data[pos].toInt() and 0xFF) shl 8) or (data[pos + 1].toInt() and 0xFF)

        private fun beN(data: ByteArray, pos: Int, n: Int): Int {
            var v = 0
            for (i in 0 until n) v = (v shl 8) or (data[pos + i].toInt() and 0xFF)
            return v
        }
    }
}
