package com.yarosfpv.ymirror.ui

import android.content.Intent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import com.yarosfpv.ymirror.R
import com.yarosfpv.ymirror.goggles.BitrateMode
import com.yarosfpv.ymirror.goggles.Mode
import com.yarosfpv.ymirror.goggles.Phase
import com.yarosfpv.ymirror.goggles.UiState
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

private const val REPO_URL = "https://github.com/YLabs-FPV/YMirror"

val Phase.isCasting: Boolean
    get() = this == Phase.Connecting || this == Phase.Listening || this == Phase.Handshaking ||
            this == Phase.InSimulator || this == Phase.Streaming

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GogglesScreen(
    state: UiState,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onBackground: () -> Unit,
    onBitrateChange: (Int) -> Unit,
    onBitrateModeChange: (BitrateMode) -> Unit,
    onModeChange: (Mode) -> Unit,
) {
    val casting = state.phase.isCasting
    val showing = state.inSimulator
    val receiving = state.mode == Mode.RECEIVE

    var backgrounded by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(casting) { if (!casting) backgrounded = false }

    var needsSim by remember { mutableStateOf(false) }
    LaunchedEffect(casting, showing) {
        needsSim = false
        if (casting && !showing) {
            // Long enough that an already-in-simulator start comes up first
            delay(5000)
            needsSim = true
        }
    }

    // Detecting "showing" relies on the goggles acking a start/ping, which
    // isn't guaranteed to happen promptly (or at all, if it's actually
    // already showing and the user just missed the window above) — so this
    // must stay dismissible on its own, not just tied to onStop
    var simDialogDismissed by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(casting, showing) { simDialogDismissed = false }

    val context = LocalContext.current

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            painter = painterResource(R.drawable.ic_logo),
                            contentDescription = null,
                            modifier = Modifier.size(32.dp),
                            tint = Color.Unspecified,
                        )
                        Spacer(Modifier.width(12.dp))
                        Column {
                            Text(
                                stringResource(R.string.app_name),
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.Bold,
                            )
                            Text(
                                stringResource(R.string.tagline_by_yarosfpv),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                },
                actions = {
                    IconButton(onClick = {
                        context.startActivity(Intent(Intent.ACTION_VIEW, REPO_URL.toUri()))
                    }) {
                        Icon(
                            painter = painterResource(R.drawable.ic_github),
                            contentDescription = stringResource(R.string.cd_github_repo),
                        )
                    }
                },
            )
        },
        modifier = Modifier.fillMaxSize(),
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            StatusCard(state)

            ModeControl(mode = state.mode, enabled = !casting, onChange = onModeChange)

            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Button(onClick = onStart, enabled = !casting && state.attached) {
                    Text(
                        stringResource(
                            when {
                                casting && receiving -> R.string.label_receiving
                                casting -> R.string.label_casting
                                receiving -> R.string.action_start_receiving
                                else -> R.string.action_start_casting
                            },
                        ),
                    )
                }
                OutlinedButton(
                    onClick = onStop,
                    enabled = casting
                ) { Text(stringResource(R.string.action_stop)) }
            }

            if (!receiving) {
                BitrateControl(
                    mbps = state.bitrateMbps,
                    enabled = !casting,
                    onChange = onBitrateChange,
                )

                EncodingModeControl(
                    mode = state.bitrateMode,
                    enabled = !casting,
                    onChange = onBitrateModeChange,
                )
            }

            if (casting && showing && backgrounded) {
                Text(
                    stringResource(R.string.hint_backgrounded),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            LogSection(state.log)
        }
    }

    if (casting && !showing && needsSim && !simDialogDismissed) {
        AlertDialog(
            onDismissRequest = { simDialogDismissed = true },
            title = { Text(stringResource(R.string.dialog_start_sim_title)) },
            text = {
                Text(
                    stringResource(
                        if (receiving) R.string.dialog_start_sim_body_receive
                        else R.string.dialog_start_sim_body,
                    ),
                )
            },
            confirmButton = {
                TextButton(onClick = { simDialogDismissed = true }) {
                    Text(stringResource(R.string.action_dismiss))
                }
            },
            dismissButton = { TextButton(onClick = onStop) { Text(stringResource(R.string.action_cancel)) } },
        )
    }

    // Only casting the phone's own screen needs the app out of the way —
    // receiving a desktop sender's video doesn't touch this phone's screen
    // at all, so there's no reason to background it
    if (casting && showing && !backgrounded && !receiving) {
        AlertDialog(
            onDismissRequest = {},
            title = { Text(stringResource(R.string.dialog_casting_started_title)) },
            text = { Text(stringResource(R.string.dialog_casting_started_body)) },
            confirmButton = {},
        )
        LaunchedEffect(Unit) {
            delay(2500)
            backgrounded = true
            onBackground()
        }
    }
}

@Composable
private fun StatusCard(state: UiState) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(10.dp)
                        .clip(CircleShape)
                        .background(statusColor(state.phase)),
                )
                Spacer(Modifier.width(10.dp))
                Text(
                    phaseText(state.phase, state.mode),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
            }

            state.error?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error
                )
            }

            if (state.device.isNotEmpty() || state.phase.isCasting) {
                HorizontalDivider()
                if (state.device.isNotEmpty()) Field(
                    stringResource(R.string.field_goggles),
                    state.device
                )
                if (state.firmware.isNotEmpty()) Field(
                    stringResource(R.string.field_firmware),
                    state.firmware
                )
                if (state.mode == Mode.RECEIVE && state.listenAddress.isNotEmpty()) Field(
                    stringResource(R.string.field_listen_address),
                    state.listenAddress,
                )
                if (state.mode == Mode.RECEIVE && state.senderName.isNotEmpty()) Field(
                    stringResource(R.string.field_sender),
                    state.senderName,
                )
                Field(
                    stringResource(R.string.field_showing_video),
                    stringResource(if (state.inSimulator) R.string.value_yes else R.string.value_not_yet),
                )
            }
        }
    }
}

@Composable
private fun LogSection(log: List<String>) {
    var expanded by remember { mutableStateOf(false) }
    Column(modifier = Modifier.fillMaxWidth()) {
        TextButton(onClick = { expanded = !expanded }) {
            Text(stringResource(if (expanded) R.string.action_hide_log else R.string.action_show_log))
        }
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 320.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                for (line in log.asReversed()) {
                    Text(
                        line,
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

@Composable
private fun BitrateControl(mbps: Int, enabled: Boolean, onChange: (Int) -> Unit) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            "${stringResource(R.string.field_bitrate)}: ${
                stringResource(
                    R.string.format_bitrate_mbps,
                    mbps
                )
            }",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Slider(
            value = mbps.toFloat(),
            onValueChange = { onChange(it.roundToInt()) },
            valueRange = MIN_BITRATE_MBPS.toFloat()..MAX_BITRATE_MBPS.toFloat(),
            steps = MAX_BITRATE_MBPS - MIN_BITRATE_MBPS - 1,
            enabled = enabled,
        )
    }
}

private const val MIN_BITRATE_MBPS = 4
private const val MAX_BITRATE_MBPS = 50

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ModeControl(mode: Mode, enabled: Boolean, onChange: (Mode) -> Unit) {
    val options = listOf(
        Mode.CAST_SCREEN to R.string.mode_cast_screen,
        Mode.RECEIVE to R.string.mode_receive,
    )
    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
        options.forEachIndexed { index, (value, label) ->
            SegmentedButton(
                selected = mode == value,
                onClick = { onChange(value) },
                enabled = enabled,
                shape = SegmentedButtonDefaults.itemShape(index = index, count = options.size),
            ) { Text(stringResource(label)) }
        }
    }
}

@Composable
private fun EncodingModeControl(
    mode: BitrateMode,
    enabled: Boolean,
    onChange: (BitrateMode) -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            stringResource(R.string.field_encoding_mode),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.label_bitrate_mode_cbr),
                style = MaterialTheme.typography.bodySmall
            )
            Spacer(Modifier.width(8.dp))
            Switch(
                checked = mode == BitrateMode.VBR,
                onCheckedChange = { onChange(if (it) BitrateMode.VBR else BitrateMode.CBR) },
                enabled = enabled,
            )
            Spacer(Modifier.width(8.dp))
            Text(
                stringResource(R.string.label_bitrate_mode_vbr),
                style = MaterialTheme.typography.bodySmall
            )
        }
    }
}

@Composable
private fun Field(label: String, value: String) {
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            label,
            modifier = Modifier.width(120.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(value, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
    }
}

private fun statusColor(phase: Phase): Color = when (phase) {
    Phase.Streaming, Phase.InSimulator -> Color(0xFF2E7D32)
    Phase.Connecting, Phase.Listening, Phase.Handshaking, Phase.NeedPermission -> Color(0xFFF9A825)
    Phase.Error -> Color(0xFFC62828)
    Phase.Idle, Phase.NoDevice -> Color(0xFF9E9E9E)
}

@Composable
private fun phaseText(phase: Phase, mode: Mode): String = stringResource(
    when (phase) {
        Phase.Idle -> R.string.phase_idle
        Phase.NoDevice -> R.string.phase_no_device
        Phase.NeedPermission -> R.string.phase_need_permission
        Phase.Connecting -> R.string.phase_connecting
        Phase.Listening -> R.string.phase_listening
        Phase.Handshaking -> R.string.phase_handshaking
        Phase.InSimulator -> R.string.phase_in_simulator
        Phase.Streaming -> if (mode == Mode.RECEIVE) R.string.label_receiving else R.string.label_casting
        Phase.Error -> R.string.phase_error
    }
)
