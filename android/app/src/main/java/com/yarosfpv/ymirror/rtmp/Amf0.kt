package com.yarosfpv.ymirror.rtmp

import java.io.ByteArrayOutputStream

object Amf0 {
    private const val NUMBER = 0x00
    private const val BOOLEAN = 0x01
    private const val STRING = 0x02
    private const val OBJECT = 0x03
    private const val NULL = 0x05
    private const val UNDEFINED = 0x06
    private const val ECMA_ARRAY = 0x08
    private const val OBJECT_END_MARKER = 0x000009
    private const val STRICT_ARRAY = 0x0A
    private const val LONG_STRING = 0x0C

    class Writer {
        private val out = ByteArrayOutputStream()

        fun number(v: Double): Writer {
            out.write(NUMBER)
            val bits = v.toRawBits()
            for (shift in 56 downTo 0 step 8) out.write(((bits ushr shift) and 0xFF).toInt())
            return this
        }

        fun string(v: String): Writer {
            out.write(STRING)
            writeRawString(v)
            return this
        }

        fun nullValue(): Writer {
            out.write(NULL)
            return this
        }

        fun obj(vararg pairs: Pair<String, Any>): Writer {
            out.write(OBJECT)
            for ((key, value) in pairs) {
                writeRawString(key)
                when (value) {
                    is Double -> number(value)
                    is Int -> number(value.toDouble())
                    is String -> string(value)
                    is Boolean -> {
                        out.write(BOOLEAN)
                        out.write(if (value) 1 else 0)
                    }

                    else -> nullValue()
                }
            }
            writeRawString("")
            out.write(0x09) // object end
            return this
        }

        private fun writeRawString(v: String) {
            val bytes = v.toByteArray(Charsets.UTF_8)
            out.write((bytes.size ushr 8) and 0xFF)
            out.write(bytes.size and 0xFF)
            out.write(bytes)
        }

        fun build(): ByteArray = out.toByteArray()
    }

    fun decode(body: ByteArray): List<Any?> {
        val values = ArrayList<Any?>()
        var pos = 0
        while (pos < body.size) {
            val (value, next) = readValue(body, pos) ?: break
            values.add(value)
            pos = next
        }
        return values
    }

    private fun readValue(data: ByteArray, pos: Int): Pair<Any?, Int>? {
        if (pos >= data.size) return null
        val type = data[pos].toInt() and 0xFF
        val p = pos + 1
        return when (type) {
            NUMBER -> readNumber(data, p)?.let { (it as Double) to (p + 8) }
            BOOLEAN -> if (p < data.size) (data[p].toInt() != 0) to (p + 1) else null
            STRING -> readRawString(data, p)?.let { (value, next) -> value to next }
            NULL, UNDEFINED -> null to p
            OBJECT -> skipProperties(data, p)?.let { null to it }
            ECMA_ARRAY -> skipProperties(data, p + 4)?.let { null to it }
            STRICT_ARRAY -> skipStrictArray(data, p)
            LONG_STRING -> readLongString(data, p)
            else -> null // an AMF3 marker or something else unrecognized: stop here
        }
    }

    private fun readNumber(data: ByteArray, pos: Int): Any? {
        if (pos + 8 > data.size) return null
        var bits = 0L
        for (i in 0 until 8) bits = (bits shl 8) or (data[pos + i].toLong() and 0xFF)
        return Double.fromBits(bits)
    }

    private fun readRawString(data: ByteArray, pos: Int): Pair<String, Int>? {
        if (pos + 2 > data.size) return null
        val len = ((data[pos].toInt() and 0xFF) shl 8) or (data[pos + 1].toInt() and 0xFF)
        val start = pos + 2
        val end = start + len
        if (end > data.size) return null
        return String(data, start, len, Charsets.UTF_8) to end
    }

    private fun readLongString(data: ByteArray, pos: Int): Pair<String, Int>? {
        if (pos + 4 > data.size) return null
        val len =
            ((data[pos].toInt() and 0xFF) shl 24) or ((data[pos + 1].toInt() and 0xFF) shl 16) or
                    ((data[pos + 2].toInt() and 0xFF) shl 8) or (data[pos + 3].toInt() and 0xFF)
        val start = pos + 4
        val end = start + len
        if (end > data.size) return null
        return String(data, start, len, Charsets.UTF_8) to end
    }

    /** Property name/value pairs until the empty-name + object-end marker.
     * Returns the position right after it, or null if it never arrives. */
    private fun skipProperties(data: ByteArray, startPos: Int): Int? {
        var pos = startPos
        while (true) {
            if (pos + 3 <= data.size) {
                val marker =
                    ((data[pos].toInt() and 0xFF) shl 16) or ((data[pos + 1].toInt() and 0xFF) shl 8) or
                            (data[pos + 2].toInt() and 0xFF)
                if (marker == OBJECT_END_MARKER) return pos + 3
            }
            val (_, afterName) = readRawString(data, pos) ?: return null
            val (_, afterValue) = readValue(data, afterName) ?: return null
            pos = afterValue
        }
    }

    private fun skipStrictArray(data: ByteArray, pos: Int): Pair<Any?, Int>? {
        if (pos + 4 > data.size) return null
        val count =
            ((data[pos].toInt() and 0xFF) shl 24) or ((data[pos + 1].toInt() and 0xFF) shl 16) or
                    ((data[pos + 2].toInt() and 0xFF) shl 8) or (data[pos + 3].toInt() and 0xFF)
        var p = pos + 4
        repeat(count) {
            val (_, next) = readValue(data, p) ?: return null
            p = next
        }
        return null to p
    }
}
