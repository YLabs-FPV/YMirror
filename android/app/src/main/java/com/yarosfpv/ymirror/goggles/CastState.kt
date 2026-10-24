package com.yarosfpv.ymirror.goggles

import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf

enum class Phase { Idle, NoDevice, NeedPermission, Connecting, Listening, Handshaking, InSimulator, Streaming, Error }

enum class BitrateMode { CBR, VBR }

enum class Mode {
    /** This phone's own screen */
    CAST_SCREEN,

    /** A desktop sender over the network */
    RECEIVE,
}

data class UiState(
    val phase: Phase = Phase.Idle,
    val attached: Boolean = false,
    val device: String = "",
    val firmware: String = "",
    val inSimulator: Boolean = false,
    val pingAcks: Int = 0,
    val bitrateMbps: Int = 25,
    val bitrateMode: BitrateMode = BitrateMode.VBR,
    val mode: Mode = Mode.CAST_SCREEN,
    val listenAddress: String = "",
    val senderName: String = "",
    val log: List<String> = emptyList(),
    val error: String? = null,
)

object CastState {
    val ui: MutableState<UiState> = mutableStateOf(UiState())

    private val main = Handler(Looper.getMainLooper())

    fun set(change: (UiState) -> UiState) {
        main.post { ui.value = change(ui.value) }
    }

    fun log(line: String) {
        Log.i("ymirror", line)
        set { it.copy(log = (it.log + line).takeLast(60)) }
    }
}
