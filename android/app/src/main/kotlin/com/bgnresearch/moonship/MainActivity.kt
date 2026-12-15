package com.bgnresearch.moonship

import android.Manifest
import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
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
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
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
        setContent {
            val fold by posture.collectAsStateWithLifecycle(null)
            MoonTheme(fleet.settings, cinema = (fleet.panel as? LivePage)?.playback != null) {
                val dark = ink.dark
                val secret = fleet.panel is SignIn || fleet.panel is Pairing || fleet.panel is Address ||
                    fleet.panel is AlternateAddress || fleet.panel is DiscoveryPage || fleet.panel is DirectPreferences ||
                    fleet.panel is OpenProgram
                val secure = fleet.settings.locked || secret || fleet.panel is LivePage || Build.VERSION.SDK_INT < 33
                DisposableEffect(dark, secure) {
                    val style = if (dark) SystemBarStyle.dark(0) else SystemBarStyle.light(0, 0)
                    enableEdgeToEdge(style, style)
                    if (secure) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    onDispose { }
                }
                CompositionLocalProvider(LocalFold provides fold, LocalFleet provides fleet) {
                    ClientWindow(fleet, ::authenticate)
                }
            }
        }
    }

    override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean {
        if (fleet.touches?.intercept(event) { super.dispatchTouchEvent(it) } == true) return true
        return super.dispatchTouchEvent(event)
    }

    override fun onStart() {
        super.onStart()
        fleet.foreground(true)
    }

    override fun onPause() {
        (fleet.panel as? LivePage)?.playback?.stopControl(interrupted = true)
        BrowserDebugging.owner?.takeIf { it.browser.host in fleet.saved }?.let(BrowserDebugging::disable)
        super.onPause()
    }

    override fun onStop() {
        if (!isChangingConfigurations) fleet.foreground(false)
        auth?.cancel()
        auth = null
        super.onStop()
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

@Composable
internal fun ClientWindow(fleet: Fleet, unlock: () -> Unit) {
    val host = fleet.selected
    val page = fleet.panel
    if (host != null && host.profile.isBridge && host.interactive && !fleet.locked) {
        val sidebar = host.sidebar
        LaunchedEffect(host, host.bridge, sidebar.projectsRevision, sidebar.ordered) { host.projects.refresh() }
    }
    val messages = remember(page, host, fleet.locked) { SnackbarHostState() }
    var showing by remember(messages) { mutableStateOf<String?>(null) }
    val notice = fleet.notice ?: host?.notice
    val undoVisible = fleet.saved.any { it.pendingClose != null }
    val error by fleet.app.storageError.collectAsStateWithLifecycle()
    val message = notice?.let { t(it) }
    LaunchedEffect(notice, message, messages) {
        if (notice != null && message != null) {
            fleet.cancelPendingClose()
            showing = message
            if (fleet.notice == notice) fleet.notice = null
            if (host?.notice == notice) host.notice = null
        }
    }
    // A previous warning can outlive a fresh confirmation. It must never
    // sit over Undo or Close now on a compact display.
    LaunchedEffect(undoVisible, notice) {
        if (undoVisible && notice == null) showing = null
    }
    LaunchedEffect(showing, messages) {
        showing?.let {
            messages.showSnackbar(it)
            showing = null
        }
    }
    BackHandler(!fleet.locked && (page != null || host != null)) { fleet.back() }
    Box(Modifier.fillMaxSize().background(ink.base).windowInsetsPadding(WindowInsets.safeDrawing)) {
        when {
            fleet.locked -> Locked(unlock)
            !fleet.loaded && !error -> CircularProgressIndicator(Modifier.align(Alignment.Center))
            else -> Column(Modifier.fillMaxSize()) {
                ErrorNote(if (error) t(R.string.storage_error) else null) { fleet.app.readProfiles() }
                if (fleet.loaded) Box(Modifier.weight(1f)) {
                    key(page, host) {
                        when (page) {
                            null -> if (host == null) Welcome(fleet) else Workspace(fleet, host)
                            Panel.Computers -> Computers(fleet)
                            Panel.Add -> Add(fleet)
                            Panel.Settings -> SettingsScreen(fleet)
                            Panel.KeyBar -> KeyBarSettings(fleet)
                            Panel.Terms -> Terms(fleet)
                            Panel.Tools -> Tools(fleet)
                            Panel.Activity -> ActivityScreen(fleet)
                            is Panel.Manage -> Manage(fleet, page.host)
                            is Panel.Diagnostics -> Diagnostics(fleet, page.host)
                            is Panel.Terminals -> Terminals(fleet, page)
                            is Panel.Projects -> ProjectPicker(fleet, page)
                            is GitHubPage -> GitHubScreen(fleet, page)
                            is BotsPage -> BotsScreen(fleet, page)
                            is BotEditor -> BotEditorScreen(fleet, page)
                            is BotConversation -> BotConversationScreen(fleet, page)
                            is AddProject -> AddProjectScreen(fleet, page)
                            is MovePanel -> MovePanelScreen(fleet, page)
                            is OpenProgram -> ProgramScreen(fleet, page)
                            is Address -> AddressForm(fleet, page)
                            is AlternateAddress -> AlternateAddressScreen(fleet, page)
                            is DiscoveryPage -> DiscoveryScreen(page)
                            is DirectPreferences -> DirectSettings(fleet, page)
                            is SignIn -> LoginForm(fleet, page)
                            is Pairing -> PairForm(fleet, page)
                            is FileBrowser -> FilesScreen(fleet, page)
                            is WorkspacePage -> WorkspacesScreen(fleet, page)
                            is ProjectFilesPage -> ProjectFilesScreen(fleet, page)
                            is ReviewPage -> ReviewScreen(fleet, page)
                            is CommitPage -> CommitScreen(fleet, page)
                            is AgentCenter -> AgentCenterScreen(fleet, page)
                            is AgentPage -> AgentScreen(fleet, page)
                            is AgentTabPage -> AgentTabScreen(fleet, page)
                            is Mailbox -> MailboxScreen(page)
                            is BrowserPage -> BrowserScreen(fleet, page)
                            is DesktopPage -> DesktopScreen(fleet, page)
                            is SimulatorPage -> SimulatorScreen(fleet, page)
                            is LivePage -> LiveScreens(fleet, page)
                            is MarkupPage -> MarkupScreen(fleet, page)
                            is MoviePage -> MovieScreen(fleet, page)
                            is ServicesPage -> ServicesScreen(fleet, page)
                            is PortsPage -> PortsScreen(fleet, page)
                            is AgentLibrary -> AgentLibraryScreen(fleet, page)
                        }
                    }
                }
            }
        }
        if (!fleet.locked && !undoVisible) {
            val aboveTools = page is FileBrowser || page is ProjectFilesPage || page is ReviewPage ||
                page is CommitPage || page is WorkspacePage || (page == null && host != null)
            SnackbarHost(messages, Modifier.align(Alignment.BottomCenter).padding(bottom = if (aboveTools) 68.dp else 8.dp))
        }
    }
}

@Composable
private fun Locked(unlock: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Glyph(G.LockKeyhole, size = 44.dp)
        Spacer(Modifier.height(18.dp))
        Text(t(R.string.locked_title), fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        Text(t(R.string.unlock_hint), color = ink.muted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(26.dp))
        Action(t(R.string.unlock), icon = G.FingerprintPattern, modifier = Modifier.widthIn(max = 320.dp), onClick = unlock)
    }
}

internal fun Context.permissionsPage() {
    val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
    try { startActivity(intent) } catch (_: ActivityNotFoundException) { /* no settings activity on this device */ }
}

/** Request LAN access on a user gesture. Android 17 still allows public
 * destinations if a user chooses to keep local access off. */
@Composable
internal fun localNetwork(): ((() -> Unit) -> Unit) {
    val context = LocalContext.current
    var pending by remember { mutableStateOf<(() -> Unit)?>(null) }
    var denied by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        val action = pending
        pending = null
        if (allowed) action?.invoke() else denied = true
    }
    if (denied) Confirm(
        t(R.string.local_permission_title), t(R.string.local_permission_text) + " " + t(R.string.use_settings),
        t(R.string.open_settings), { denied = false },
    ) { denied = false; context.permissionsPage() }
    return { action ->
        if (Build.VERSION.SDK_INT < 37 ||
            context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED
        ) action()
        else if (pending == null) {
            pending = action
            launcher.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
        }
    }
}
