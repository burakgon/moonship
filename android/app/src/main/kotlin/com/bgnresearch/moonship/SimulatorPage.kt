package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.PowerManager
import android.os.SystemClock
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.*
import java.lang.ref.WeakReference
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.drop

internal class SimulatorShot(
    val surface: SimulationFrame,
    val image: Bitmap,
    private val started: Long,
) {
    val time = System.currentTimeMillis()
    val fresh get() = SystemClock.elapsedRealtime() - started in 0L until 12_000L
    fun matches(other: SimulatorShot) = surface.sameDisplay(other.surface) &&
        image.width == other.image.width && image.height == other.image.height
}

/** One capture at a time. Input takes precedence over waiting for a new
 * frame. A stale picture, display change or disconnect revokes control.
 * No queued input can survive a lost reply or a change of destination. */
internal class SimulatorPage(val host: Computer) : TaskPanel(), PrivatePanel {
    private val account = host.accountKey
    private val profile = host.profile
    private val power = host.app.getSystemService(PowerManager::class.java)
    private var link = host.connectionId
    private var connection: SSH? = null
    private var preview = WeakReference<Panel>(null)
    private var scanToken = 0L
    private var task: Job? = null
    private var generation = 0L
    var displayToken by mutableLongStateOf(0L)
        private set
    var scanned by mutableStateOf(false)
        private set
    var apple by mutableStateOf<List<AppleSimulator>>(emptyList())
        private set
    var android by mutableStateOf<List<AndroidEmulator>>(emptyList())
        private set
    var androidRequested by mutableStateOf(false)
        private set
    var appleFailed by mutableStateOf(false)
        private set
    var androidFailed by mutableStateOf(false)
        private set
    var device by mutableStateOf<Simulation?>(null)
        private set
    var display by mutableStateOf<Int?>(null)
        private set
    var shot by mutableStateOf<SimulatorShot?>(null)
        private set
    var refreshing by mutableStateOf(false)
        private set
    var sending by mutableStateOf(false)
        private set
    var live by mutableStateOf(false)
        private set
    var control by mutableStateOf(false)
        private set
    var hasTouch by mutableStateOf(false)
        private set
    var immersive by mutableStateOf(false)
    var menu by mutableStateOf(false)
    var confirm by mutableStateOf<Long?>(null)
    val available get() = host.interactive && host.canUseSSH && host.accountKey == account && profile.sameTarget(host.profile)
    val current get() = available && link == host.connectionId && connection?.active == true
    val active get() = current && shot?.surface?.active == true && !sending

    init {
        scope.launch {
            snapshotFlow { available to host.connectionId }.drop(1).collect { hide() }
        }
    }

    /** Entering the tool searches Xcode. ADB is a separate explicit request. */
    fun scan(findAndroid: Boolean = androidRequested) {
        if (!available || busy || device != null) return
        val token = ++scanToken
        link = host.connectionId
        androidRequested = findAndroid
        scanned = true
        connection = null
        apple = emptyList()
        android = emptyList()
        appleFailed = false
        androidFailed = false
        run {
            val ssh = host.service()
            if (scanToken != token || !available || host.connectionId != link) return@run
            connection = ssh
            val results = supervisorScope {
                val phones = async { listOrNull { AppleSimulator.running(ssh) } }
                val emulators = if (findAndroid) async { listOrNull { AndroidEmulator.running(ssh) } } else null
                phones.await() to emulators?.await()
            }
            if (scanToken != token || !current) return@run
            apple = results.first.orEmpty()
            android = results.second.orEmpty()
            appleFailed = results.first == null
            androidFailed = findAndroid && results.second == null
        }
    }

    private suspend fun <T> listOrNull(read: suspend () -> T): T? = try {
        read()
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        null
    }

    fun choose(next: Simulation) {
        if (busy || sending || !current || next !in apple && next !in android) return
        reset()
        device = next
        hasTouch = next is AndroidEmulator
        capture()
    }

    fun panel(next: Int?) {
        if (sending || next != null && shot?.surface?.displays?.none { it.id == next } != false) return
        stop()
        display = next
        menu = false
        shot = null
        capture()
    }

    fun refresh() {
        if (!sending && !refreshing) capture()
    }

    fun toggleLive() {
        if (sending || !current) return
        if (live) stop() else {
            live = true
            capture()
        }
    }

    fun toggleControl() {
        if (!active) return
        when {
            control -> {
                control = false
                displayToken++
            }
            !hasTouch -> problem = R.string.sim_install_tool
            else -> confirm = displayToken
        }
    }

    fun grant(token: Long) {
        if (confirm != token) return
        confirm = null
        if (token != displayToken || !active || !hasTouch) return
        if (shot?.fresh != true) {
            stale()
            return
        }
        live = true
        control = true
        problem = null
        capture()
    }

    fun send(action: SimulatorAction, token: Long) {
        if (displayToken != token || !active || confirm != null) return
        when (action) {
            is SimulatorAction.Touch, is SimulatorAction.Pinch -> if (!control || !hasTouch || menu) return
            is SimulatorAction.Posture -> if (!hasTouch || (device as? AppleSimulator)?.hasHinge != true) return
            SimulatorAction.Back, SimulatorAction.Home -> if (device !is AndroidEmulator) return
            SimulatorAction.Rotate -> if (device?.canRotate != true) return
        }
        menu = false
        if (shot?.fresh != true) {
            stale()
            return
        }
        capture(action)
    }

    private fun stale() {
        stop()
        problem = R.string.sim_stale
        capture(keepProblem = true)
    }

    private fun capture(action: SimulatorAction? = null, keepProblem: Boolean = false) {
        val source = device ?: return
        val ssh = connection ?: return
        val origin = shot
        if (!current || sending || action != null && origin == null) return
        val prior = task
        val token = ++generation
        prior?.cancel()
        if (!keepProblem) problem = null
        sending = action != null
        refreshing = true
        task = scope.launch {
            try {
                prior?.join()
                ensureActive()
                if (!current || token != generation) return@launch
                if (action != null && origin != null) {
                    if (!origin.fresh) {
                        control = false
                        live = false
                        problem = R.string.sim_stale
                    } else {
                        source.send(ssh, origin.surface, action)
                        ensureActive()
                        if (!current || token != generation) return@launch
                        if (action is SimulatorAction.Posture || action == SimulatorAction.Rotate) {
                            revoke()
                            live = false
                            display = null
                            shot = null
                            delay(140)
                        } else if (source is AndroidEmulator) delay(34)
                    }
                }
                if (source is AppleSimulator && !hasTouch) {
                    val supported = listOrNull { source.supportsTouch(ssh) } ?: false
                    if (!current || token != generation) return@launch
                    hasTouch = supported
                }
                do {
                    ensureActive()
                    if (!current || token != generation) return@launch
                    refreshing = true
                    val start = SystemClock.elapsedRealtime()
                    val frame = source.frame(ssh, display)
                    val next = SimulatorShot(frame, RemotePicture.decode(frame.bytes), start)
                    ensureActive()
                    if (!current || token != generation) return@launch
                    val previous = shot
                    if (previous != null && !previous.matches(next)) {
                        if (control) live = false
                        revoke()
                    }
                    shot = next
                    refreshing = false
                    sending = false
                    if (live) {
                        val interval = when {
                            host.constrained || power?.isPowerSaveMode == true -> 1000L
                            control -> 250L
                            else -> 750L
                        }
                        delay(maxOf(50L, start + interval - SystemClock.elapsedRealtime()))
                    }
                } while (live)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (token == generation) {
                    problem = if (sending) R.string.sim_control_failure else R.string.sim_capture_failure
                    live = false
                    immersive = false
                    revoke()
                    shot = null
                }
            } finally {
                if (token == generation) {
                    refreshing = false
                    sending = false
                }
            }
        }
    }

    private fun revoke() {
        menu = false
        displayToken++
        confirm = null
        control = false
    }

    private fun stop() {
        generation++
        task?.cancel()
        task = null
        revoke()
        live = false
        sending = false
        refreshing = false
    }

    private fun reset() {
        stop()
        problem = null
        shot = null
        menu = false
        immersive = false
        device = null
        display = null
        hasTouch = false
    }

    fun mark(fleet: Fleet) {
        val image = shot?.image ?: return
        if (sending || !current || fleet.panel !== this || fleet.locked) return
        stop()
        menu = false
        immersive = false
        val child = MarkupPage(MarkupDraft(image, host))
        preview = WeakReference(child)
        fleet.open(child)
    }

    fun back(fleet: Fleet) {
        when {
            immersive -> immersive = false
            device != null -> reset()
            else -> fleet.back()
        }
    }

    override fun keeps(overlay: Panel?) = overlay != null && preview.get() === overlay

    override fun hide() {
        preview.clear()
        scanToken++
        cancelTask()
        reset()
        connection = null
        scanned = false
        apple = emptyList()
        android = emptyList()
        appleFailed = false
        androidFailed = false
        androidRequested = false
    }

    override fun close() { hide(); super.close() }
}
