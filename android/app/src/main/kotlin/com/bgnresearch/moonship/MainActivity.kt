package com.bgnresearch.moonship

import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.*
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import java.lang.ref.WeakReference
import kotlinx.coroutines.flow.map

internal val LocalFold = compositionLocalOf<FoldingFeature?> { null }
internal val LocalFleet = staticCompositionLocalOf<Fleet> { error("Window not attached") }

class MainActivity : ComponentActivity() {
    private val fleet by viewModels<Fleet>()
    private var auth: CancellationSignal? = null
    private val unlock = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == RESULT_OK) fleet.unlock()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false)
        val posture = WindowInfoTracker.getOrCreate(this).windowLayoutInfo(this).map { info ->
            info.displayFeatures.filterIsInstance<FoldingFeature>().firstOrNull {
                it.isSeparating || it.occlusionType == FoldingFeature.OcclusionType.FULL
            }
        }
        enableEdgeToEdge()
        // One made anew by a turn of the device was led there already.
        if (savedInstanceState == null) intent?.iconLead()?.let { fleet.fromIcon = it }
        resources.configuration.let { fleet.window(it.screenWidthDp to it.screenHeightDp) }
        setContent {
            val fold by posture.collectAsStateWithLifecycle(null)
            MoonTheme(fleet.settings, cinema = (fleet.panel as? LivePage)?.playback != null) {
                val dark = ink.dark
                // Also the page under a sheet: it is still in sight.
                val secret = fleet.panel?.secret == true || fleet.below?.secret == true
                val secure = fleet.settings.locked || secret || Build.VERSION.SDK_INT < 33
                DisposableEffect(dark, secure) {
                    val style = if (dark) SystemBarStyle.dark(0) else SystemBarStyle.light(0, 0)
                    enableEdgeToEdge(style, style)
                    if (secure) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    onDispose { }
                }
                CompositionLocalProvider(LocalFold provides fold, LocalFleet provides fleet) {
                    ClientWindow(fleet, ::authenticate)
                    LeadsFromIcon(fleet)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.iconLead()?.let { fleet.fromIcon = it }
    }

    override fun onStart() {
        super.onStart()
        fleet.app.tailnet.over = WeakReference(this)
        fleet.foreground(true)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) fleet.attended()
    }

    override fun onPause() {
        (fleet.panel as? LivePage)?.playback?.stopControl(interrupted = true)
        super.onPause()
    }

    override fun onStop() {
        if (!isChangingConfigurations) {
            fleet.app.playing?.pause()
            fleet.tellsIcon(this)
            fleet.foreground(false)
        }
        auth?.cancel()
        auth = null
        super.onStop()
    }

    /** A finger came down, or a key: while the app is used the list keeps its order. */
    override fun onUserInteraction() {
        super.onUserInteraction()
        fleet.list.touch()
    }

    @Suppress("DEPRECATION")
    private fun authenticate() {
        if (auth != null || !fleet.locked) return
        val manager = getSystemService(KeyguardManager::class.java)
        if (manager?.isDeviceSecure != true) {
            fleet.notice = R.string.lock_setup
            return
        }
        if (Build.VERSION.SDK_INT >= 30) {
            val signal = CancellationSignal()
            auth = signal
            val permitted = BiometricManager.Authenticators.BIOMETRIC_STRONG or
                BiometricManager.Authenticators.DEVICE_CREDENTIAL
            val prompt = BiometricPrompt.Builder(this).setTitle(getString(R.string.app_name))
                .setSubtitle(getString(R.string.unlock_hint)).setAllowedAuthenticators(permitted).build()
            prompt.authenticate(signal, mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) {
                    if (auth !== signal || signal.isCanceled) return
                    auth = null
                    fleet.unlock()
                }
                override fun onAuthenticationError(code: Int, text: CharSequence?) {
                    if (auth === signal) auth = null
                }
            })
        } else {
            val intent = manager.createConfirmDeviceCredentialIntent(
                getString(R.string.app_name), getString(R.string.unlock_hint),
            )
            if (intent != null) unlock.launch(intent) else fleet.notice = R.string.lock_setup
        }
    }
}

internal fun Context.permissionsPage() {
    val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
    try { startActivity(intent) } catch (_: ActivityNotFoundException) { /* no settings activity on this device */ }
}
