package com.yarosfpv.ymirror

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import com.yarosfpv.ymirror.goggles.BitrateMode
import com.yarosfpv.ymirror.goggles.BridgeService
import com.yarosfpv.ymirror.goggles.CastState
import com.yarosfpv.ymirror.goggles.Mode
import com.yarosfpv.ymirror.goggles.Phase
import com.yarosfpv.ymirror.goggles.ScreenCastService
import com.yarosfpv.ymirror.ui.GogglesScreen
import com.yarosfpv.ymirror.ui.isCasting
import com.yarosfpv.ymirror.ui.theme.YMirrorTheme

class MainActivity : ComponentActivity() {
    private val usbManager by lazy { getSystemService(USB_SERVICE) as UsbManager }
    private var accessory: UsbAccessory? = null

    private val permissionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION_USB_PERMISSION) return
            val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
            val permitted = accessoryOf(intent)
            if (granted && permitted != null) {
                accessory = permitted
                when (CastState.ui.value.mode) {
                    Mode.CAST_SCREEN -> requestCapture()
                    Mode.RECEIVE -> BridgeService.start(this@MainActivity, permitted)
                }
            } else {
                val message = getString(R.string.error_usb_permission_denied)
                CastState.set { it.copy(phase = Phase.Error, error = message) }
            }
        }
    }

    private val accessoryStateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = refreshAttached()
    }

    private val captureLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val data = result.data
            val target = accessory
            if (result.resultCode == RESULT_OK && data != null && target != null) {
                val uiState = CastState.ui.value
                val bitRateBps = uiState.bitrateMbps * 1_000_000
                ScreenCastService.start(
                    this,
                    target,
                    result.resultCode,
                    data,
                    bitRateBps,
                    uiState.bitrateMode
                )
            } else {
                val message = getString(R.string.error_capture_not_granted)
                CastState.set { it.copy(phase = Phase.Idle, error = message) }
            }
        }

    private val notificationsLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { /* best effort */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ContextCompat.registerReceiver(
            this,
            permissionReceiver,
            IntentFilter(ACTION_USB_PERMISSION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        ContextCompat.registerReceiver(
            this,
            accessoryStateReceiver,
            IntentFilter(UsbManager.ACTION_USB_ACCESSORY_ATTACHED).apply {
                addAction(UsbManager.ACTION_USB_ACCESSORY_DETACHED)
            },
            ContextCompat.RECEIVER_EXPORTED,
        )
        enableEdgeToEdge()
        setContent {
            YMirrorTheme {
                GogglesScreen(
                    state = CastState.ui.value,
                    onStart = { startSelected() },
                    onStop = { stopSelected() },
                    onBackground = { moveTaskToBack(true) },
                    onBitrateChange = { mbps -> CastState.set { it.copy(bitrateMbps = mbps) } },
                    onBitrateModeChange = { mode: BitrateMode -> CastState.set { it.copy(bitrateMode = mode) } },
                    onModeChange = { mode: Mode -> CastState.set { it.copy(mode = mode) } },
                )
            }
        }
        refreshAttached()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        refreshAttached()
    }

    override fun onResume() {
        super.onResume()
        refreshAttached()
    }

    override fun onDestroy() {
        super.onDestroy()
        runCatching { unregisterReceiver(permissionReceiver) }
        runCatching { unregisterReceiver(accessoryStateReceiver) }
    }

    private fun refreshAttached() {
        val present = usbManager.accessoryList?.firstOrNull()
        accessory = present
        CastState.set { state ->
            if (state.phase.isCasting) {
                state.copy(attached = present != null)
            } else {
                state.copy(
                    attached = present != null,
                    phase = if (present != null) Phase.Idle else Phase.NoDevice,
                    device = present?.let { "${it.manufacturer} ${it.model}".trim() }
                        ?: "",
                    error = null,
                )
            }
        }
    }

    private fun startSelected() {
        val target = accessory ?: usbManager.accessoryList?.firstOrNull()
        if (target == null) {
            val message = getString(R.string.error_no_device)
            CastState.set { it.copy(phase = Phase.NoDevice, error = message) }
            return
        }
        accessory = target
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            notificationsLauncher.launch(android.Manifest.permission.POST_NOTIFICATIONS)
        }
        if (usbManager.hasPermission(target)) {
            when (CastState.ui.value.mode) {
                Mode.CAST_SCREEN -> requestCapture()
                Mode.RECEIVE -> BridgeService.start(this, target)
            }
        } else {
            CastState.set { it.copy(phase = Phase.NeedPermission) }
            val flags = PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            val intent = Intent(ACTION_USB_PERMISSION).setPackage(packageName)
            usbManager.requestPermission(target, PendingIntent.getBroadcast(this, 0, intent, flags))
        }
    }

    private fun stopSelected() {
        when (CastState.ui.value.mode) {
            Mode.CAST_SCREEN -> ScreenCastService.stop(this)
            Mode.RECEIVE -> BridgeService.stop(this)
        }
    }

    private fun requestCapture() {
        val manager = getSystemService(MediaProjectionManager::class.java)
        captureLauncher.launch(manager.createScreenCaptureIntent())
    }

    private fun accessoryOf(intent: Intent?): UsbAccessory? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(UsbManager.EXTRA_ACCESSORY, UsbAccessory::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(UsbManager.EXTRA_ACCESSORY)
        }

    companion object {
        private const val ACTION_USB_PERMISSION = "com.yarosfpv.ymirror.USB_PERMISSION"
    }
}
