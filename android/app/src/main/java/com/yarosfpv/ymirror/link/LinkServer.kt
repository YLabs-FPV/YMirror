package com.yarosfpv.ymirror.link

import java.io.IOException
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException

const val DEFAULT_PORT = 9735

/** A sender that says nothing for this long is gone */
private const val SILENCE_MS = 5000

class LinkServer(
    private val onHello: (Wire.Hello) -> Unit,
    private val onPicture: (List<ByteArray>) -> Unit,
    private val onSenderGone: () -> Unit,
) {
    private var serverSocket: ServerSocket? = null
    private var acceptThread: Thread? = null

    private val connectionLock = Any()
    private var connection: Socket? = null
    private var connectionId = 0L

    @Volatile
    private var closed = false

    fun listen(port: Int = DEFAULT_PORT): Int {
        val socket = ServerSocket()
        socket.reuseAddress = true
        socket.bind(InetSocketAddress(port))
        serverSocket = socket
        acceptThread = Thread {
            while (!closed) {
                val client = try {
                    socket.accept()
                } catch (_: IOException) {
                    break
                }
                Thread { serve(client) }.apply {
                    isDaemon = true
                    name = "link-sender"
                    start()
                }
            }
        }.apply {
            isDaemon = true
            name = "link-accept"
            start()
        }
        return socket.localPort
    }

    fun close() {
        closed = true
        runCatching { serverSocket?.close() }
        synchronized(connectionLock) {
            runCatching { connection?.close() }
            connection = null
        }
        acceptThread?.interrupt()
    }

    fun status(state: Wire.State, shown: Int, skipped: Int) =
        send(Wire.status(state, shown, skipped))

    fun needKeyframe() = send(Wire.needKeyframe())

    fun notice(level: Wire.Level, text: String) = send(Wire.notice(level, text))

    private fun send(message: ByteArray) {
        val stream: OutputStream
        synchronized(connectionLock) {
            stream = connection?.getOutputStream() ?: return
        }
        try {
            stream.write(message)
            stream.flush()
        } catch (_: IOException) {
            synchronized(connectionLock) { connection = null }
        }
    }

    private fun replace(socket: Socket): Long = synchronized(connectionLock) {
        runCatching { connection?.close() }
        connection = socket
        connectionId += 1
        connectionId
    }

    private fun closeIfCurrent(id: Long, socket: Socket): Boolean = synchronized(connectionLock) {
        if (connectionId != id) return@synchronized false
        connection = null
        runCatching { socket.close() }
        true
    }

    private fun serve(socket: Socket) {
        socket.tcpNoDelay = true
        socket.soTimeout = SILENCE_MS
        val id = replace(socket)
        val greeted = read(socket)
        if (closeIfCurrent(id, socket) && greeted) {
            onSenderGone()
        }
    }

    private fun read(socket: Socket): Boolean {
        val input = socket.getInputStream()
        val reader = Wire.Reader()
        val chunk = ByteArray(64 * 1024)
        var greeted = false
        try {
            while (true) {
                val n = try {
                    input.read(chunk)
                } catch (_: SocketTimeoutException) {
                    return greeted
                }
                if (n < 0) return greeted
                if (n == 0) continue
                reader.push(chunk.copyOf(n))
                while (true) {
                    val (kind, body) = try {
                        reader.nextMessage() ?: break
                    } catch (_: Wire.TooLong) {
                        return greeted
                    }
                    when {
                        kind == Wire.HELLO -> {
                            val result = Wire.Hello.parse(body)
                            if (result.isFailure) return greeted
                            greeted = true
                            send(Wire.welcome())
                            onHello(result.getOrThrow())
                        }

                        !greeted -> return false
                        kind == Wire.PICTURE -> Wire.picture(body)?.let(onPicture)
                        else -> {}
                    }
                }
            }
        } catch (_: IOException) {
            return greeted
        }
    }
}
