package com.yarosfpv.ymirror.rtmp

import java.io.BufferedInputStream
import java.io.IOException
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException

const val DEFAULT_RTMP_PORT = 1935

private const val SILENCE_MS = 5000

private const val WINDOW_ACK_SIZE = 1_000_000

class RtmpServer(
    private val onPublish: (streamName: String) -> Unit,
    private val onPicture: (List<ByteArray>) -> Unit,
    private val onPublisherGone: () -> Unit,
) {
    private var serverSocket: ServerSocket? = null
    private var acceptThread: Thread? = null

    private val connectionLock = Any()
    private var connection: Socket? = null
    private var connectionId = 0L

    @Volatile
    private var closed = false

    fun listen(port: Int = DEFAULT_RTMP_PORT): Int {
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
                    name = "rtmp-sender"
                    start()
                }
            }
        }.apply {
            isDaemon = true
            name = "rtmp-accept"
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
        val id = replace(socket)
        var published = false
        try {
            run(socket) { published = true }
        } catch (_: IOException) {
        } catch (_: IllegalStateException) {
        }
        if (closeIfCurrent(id, socket) && published) {
            onPublisherGone()
        }
    }

    private fun run(socket: Socket, onPublished: () -> Unit) {
        socket.tcpNoDelay = true
        val input = BufferedInputStream(socket.getInputStream(), 1 shl 16)
        val output = socket.getOutputStream()

        Handshake.server(input, output)
        socket.soTimeout = SILENCE_MS

        val chunks = ChunkReader(input)
        val writer = ChunkWriter(output)
        val video = VideoTag()
        var streamId = 0.0
        var sps: ByteArray? = null
        var pps: ByteArray? = null
        var acked = 0L

        while (true) {
            val message = try {
                chunks.nextMessage()
            } catch (_: SocketTimeoutException) {
                return
            }
            if (chunks.bytesRead - acked >= WINDOW_ACK_SIZE) {
                writer.write(2, ChunkReader.TYPE_ACKNOWLEDGEMENT, 0, be32(chunks.bytesRead.toInt()))
                acked = chunks.bytesRead
            }
            when (message.typeId) {
                ChunkReader.TYPE_COMMAND_AMF0 -> {
                    val args = Amf0.decode(message.payload)
                    val name = args.getOrNull(0) as? String ?: continue
                    val transactionId = (args.getOrNull(1) as? Double) ?: 0.0
                    when (name) {
                        "connect" -> {
                            writer.write(
                                2,
                                ChunkReader.TYPE_WINDOW_ACK_SIZE,
                                0,
                                be32(WINDOW_ACK_SIZE),
                            )
                            writer.write(
                                2,
                                ChunkReader.TYPE_SET_PEER_BANDWIDTH,
                                0,
                                be32(WINDOW_ACK_SIZE) + byteArrayOf(2)
                            )
                            writer.write(2, ChunkReader.TYPE_USER_CONTROL, 0, be16(0) + be32(0))
                            writer.write(
                                3,
                                ChunkReader.TYPE_COMMAND_AMF0,
                                0,
                                Amf0.Writer()
                                    .string("_result")
                                    .number(transactionId)
                                    .obj("fmsVer" to "FMS/3,0,1,123", "capabilities" to 31.0)
                                    .obj(
                                        "level" to "status",
                                        "code" to "NetConnection.Connect.Success",
                                        "description" to "Connection succeeded.",
                                        "objectEncoding" to 0.0,
                                    )
                                    .build(),
                            )
                        }

                        "createStream" -> {
                            streamId = 1.0
                            writer.write(
                                3,
                                ChunkReader.TYPE_COMMAND_AMF0,
                                0,
                                Amf0.Writer().string("_result").number(transactionId).nullValue()
                                    .number(streamId).build(),
                            )
                        }

                        "publish" -> {
                            val streamName = args.getOrNull(3) as? String ?: ""
                            writer.write(
                                5,
                                ChunkReader.TYPE_COMMAND_AMF0,
                                streamId.toInt(),
                                Amf0.Writer().string("onStatus").number(0.0).nullValue()
                                    .obj(
                                        "level" to "status",
                                        "code" to "NetStream.Publish.Start",
                                        "description" to "Start publishing",
                                    )
                                    .build(),
                            )
                            onPublished()
                            onPublish(streamName)
                        }
                        // releaseStream, FCPublish and the like: no response
                        // needed for OBS to carry on
                    }
                }

                ChunkReader.TYPE_VIDEO -> {
                    when (val item = video.parse(message.payload)) {
                        is VideoTag.Item.Config -> {
                            sps = item.sps ?: sps
                            pps = item.pps ?: pps
                        }

                        is VideoTag.Item.Frame -> {
                            val isKeyframe = item.nals.any { kind(it) == 5 }
                            val nals = if (isKeyframe && sps != null && pps != null) {
                                listOf(sps, pps).filterNotNull() + item.nals
                            } else {
                                item.nals
                            }
                            onPicture(nals)
                        }

                        null -> {}
                    }
                }
                // Audio and AMF0 data messages (onMetaData): nothing this
                // app does anything with
            }
        }
    }

    companion object {
        private fun kind(nal: ByteArray): Int = if (nal.isEmpty()) 0 else nal[0].toInt() and 0x1F

        private fun be16(v: Int) =
            byteArrayOf(((v ushr 8) and 0xFF).toByte(), (v and 0xFF).toByte())

        private fun be32(v: Int) = byteArrayOf(
            ((v ushr 24) and 0xFF).toByte(),
            ((v ushr 16) and 0xFF).toByte(),
            ((v ushr 8) and 0xFF).toByte(),
            (v and 0xFF).toByte(),
        )
    }
}
