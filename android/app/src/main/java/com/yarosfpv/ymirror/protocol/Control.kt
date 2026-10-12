package com.yarosfpv.ymirror.protocol

/**
 * The commands of a session, as the phone app sends them — a port of the Pi's
 * `bridge/src/output/control.rs`. One counter numbers them all. Times are in
 * milliseconds since the session started.
 */
class Control {
    private var seq = 0x0200
    /** When the next ping is due, since the session started */
    private var nextPing = PING_EVERY_MS

    private fun request(dst: Int, cmdSet: Int, cmdId: Int, payload: ByteArray): ByteArray {
        val frame = Duml.build(dst, seq, Duml.FLAGS_REQUEST, cmdSet, cmdId, payload)
        seq = (seq + 1) and 0xFFFF
        return Duml.wrap(Duml.COMMAND_PORT, frame)
    }

    private fun ping(): ByteArray = request(GOGGLES, CMD_SET_GENERAL, CMD_PING, PING)

    /**
     * What goes out ahead of the first picture. Only the last one is needed for
     * a picture; the two before it the goggles answer with their firmware
     * version and details, worth having in the log.
     */
    fun start(): List<ByteArray> = listOf(
        ping(),
        request(0x3C, CMD_SET_GENERAL, CMD_VERSION, bytes(0x00)),
        request(0xBC, CMD_SET_GENERAL, CMD_INFO, INFO),
        show(),
    )

    /**
     * Asks for our video to be shown. Sent again for as long as it goes
     * unanswered, which is as long as the goggles are in their menu.
     */
    fun show(): ByteArray = request(GOGGLES, CMD_SET_VIDEO, CMD_START, START)

    fun nextPing(): Long = nextPing

    /**
     * The pings due by `elapsedMs`. They are how the goggles know we are still
     * here: a session that never pinged leaves them stuck in the simulator
     * until they are restarted.
     */
    fun due(elapsedMs: Long): List<ByteArray> {
        if (maxOf(0L, elapsedMs - nextPing) > MAX_LATE_MS) {
            nextPing = elapsedMs
        }
        val pings = ArrayList<ByteArray>()
        while (elapsedMs >= nextPing) {
            nextPing += PING_EVERY_MS
            pings.add(ping())
        }
        return pings
    }

    companion object {
        const val PING_EVERY_MS = 500L

        /** The goggles' side of the video link, where everything we send goes */
        private const val GOGGLES = 0x1C
        private const val CMD_SET_GENERAL = 0x00
        private const val CMD_PING = 0x00
        private const val CMD_VERSION = 0xFF
        private const val CMD_INFO = 0x4F
        private const val CMD_SET_VIDEO = 0x0B
        private const val CMD_START = 0x1A

        private val PING = bytes(0x00, 0x00, 0x20, 0x00, 0x00, 0x00)
        private val INFO = bytes(0x04, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF)
        private val START = bytes(0x01, 0x01, 0x00, 0x00)

        /** Further behind than this and the missed pings are skipped, not burst */
        private const val MAX_LATE_MS = 2000L
    }
}
