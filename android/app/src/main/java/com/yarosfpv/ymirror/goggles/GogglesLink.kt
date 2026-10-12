package com.yarosfpv.ymirror.goggles

import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException


class GogglesLink private constructor(
    private val descriptor: ParcelFileDescriptor,
    private val output: FileOutputStream,
    private val input: FileInputStream,
) {
    @Volatile
    private var open = true
    private val writeLock = Any()
    private var reader: Thread? = null

    fun send(bytes: ByteArray) {
        synchronized(writeLock) {
            output.write(bytes)
            output.flush()
        }
    }

    fun startReading(onData: (ByteArray) -> Unit) {
        reader = Thread {
            val buf = ByteArray(128 * 1024)
            try {
                while (open) {
                    val n = input.read(buf)
                    if (n < 0) break
                    if (n > 0) onData(buf.copyOf(n))
                }
            } catch (_: IOException) {
                // The descriptor closed
            }
        }.apply {
            isDaemon = true
            name = "goggles-reader"
            start()
        }
    }

    fun close() {
        open = false
        reader?.interrupt()
        runCatching { input.close() }
        runCatching { output.close() }
        runCatching { descriptor.close() }
    }

    companion object {
        fun open(manager: UsbManager, accessory: UsbAccessory): GogglesLink {
            val descriptor = manager.openAccessory(accessory)
                ?: throw IOException("openAccessory returned null (permission not granted?)")
            val fd = descriptor.fileDescriptor
            return GogglesLink(descriptor, FileOutputStream(fd), FileInputStream(fd))
        }
    }
}
