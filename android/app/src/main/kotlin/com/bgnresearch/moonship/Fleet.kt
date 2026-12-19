package com.bgnresearch.moonship

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.PowerManager
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/** A tool may retain its live session while its own local preview is
 * open. Leaving that preview for an unrelated page closes the owner too. */
internal interface PrivatePanel {
    fun hide()
    fun keeps(overlay: Panel?) = false
}

internal sealed interface Panel {
    data object Computers : Panel
    data object Add : Panel
    data object Settings : Panel
    data object KeyBar : Panel
    data object Terms : Panel
    class Manage(val host: Computer) : Panel
    class Diagnostics(val host: Computer) : Panel

}

internal sealed class TaskPanel : Panel, Closeable {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    var busy by mutableStateOf(false)
        private set
    var problem by mutableStateOf<Int?>(null)
    private var operation: kotlinx.coroutines.Job? = null

    fun cancelTask() { operation?.cancel() }

    fun run(onError: (Exception) -> Unit = { problem = it.failure().message() }, block: suspend () -> Unit) {
        if (busy) return
        busy = true
        problem = null
        operation = scope.launch {
            try {
                block()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                onError(error)
            } finally {
                busy = false
            }
        }
    }

    override fun close() { scope.cancel() }
}

/** The host and terminal are pinned when the user opens an action. An ID
 * alone cannot distinguish a replaced computer or a restarted Keeper. */
internal data class Target(val session: Session, val link: Long = session.host.connectionId) {
    val id get() = session.id
    val host get() = session.host
    val valid get() = host.connectionId == link && host.interactive && host.sessions[id] === session && !session.closing
    val selected get() = valid && session.active
    fun check() { if (!valid) throw LinkException(Failure.Conflict) }
}

internal class Fleet(application: Application) : AndroidViewModel(application) {
    val app = application as MoonshipApp
    val settings get() = app.settings
    val saved = mutableStateListOf<Computer>()
    private val pages = mutableStateListOf<Panel>()
    val panel get() = pages.lastOrNull()
    var search by mutableStateOf("")
    /** What was typed for a new workspace and not started yet. */
    val startWords = androidx.compose.foundation.text.input.TextFieldState()
    /** A new scheduled task left with words in it, by its computer's id: New Task brings it back (0.30). */
    var taskDraft: Pair<String, TaskFields>? = null
    /** The tab under the list (0.31), and the page of Tasks or Issues it shows. */
    var tab by mutableStateOf(HomeTab.Agents)
    var tabPage by mutableStateOf<Panel?>(null)
    /** The computer the list shows alone, by its id; all of them where none. */
    var listOnly by mutableStateOf<String?>(null)
    /** Workspaces on their way, shown in the list from the first moment. */
    val starts = mutableStateListOf<Starting>()
    /** Counts what the user did, so a start only takes them along if nothing else happened. */
    var moves = 0L
        private set
    /** A wide screen's panel: open or put away, and which of Changes | Files it shows. */
    var panelOpen by mutableStateOf(true)
    var panelFiles by mutableStateOf(false)
    /** What a wide screen's third column shows (0.31): changes, pull, about or files. */
    var panelOf by mutableStateOf("changes")
    /** A wide screen has room for a form beside the work (0.31): New Workspace and a task's form stand there, not in a sheet. */
    var besideRoom by mutableStateOf(false)
    /** The page under a sheet. */
    val below get() = pages.lastOrNull { it !is Overlay }
    var searchFocus by mutableStateOf(false)
    var selected by mutableStateOf<Computer?>(null)
        private set
    var loaded by mutableStateOf(false)
        private set
    var notice by mutableStateOf<Int?>(null)
    /** A tab its row in the list was asked to close: its Terminal, now in front, asks whether to as it does for its tab. */
    var closeAsked by mutableStateOf<Target?>(null)
    var locked by mutableStateOf(settings.locked)
        private set
    private var visible = false
    private var allowAutomatic = true
    private var lastNetwork: Network? = null
    private val connectivity = application.getSystemService(ConnectivityManager::class.java)
    private val power = application.getSystemService(PowerManager::class.java)
    private val listener = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = changed()
        override fun onLost(network: Network) = changed()
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = changed()
        private fun changed() {
            viewModelScope.launch { refreshNetwork() }
        }
    }
    private val battery = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == PowerManager.ACTION_POWER_SAVE_MODE_CHANGED) refreshNetwork()
        }
    }
    private val conserving get() = connectivity?.isActiveNetworkMetered == true || power?.isPowerSaveMode == true

    private fun refreshNetwork() {
        val next = connectivity?.activeNetwork
        val changed = next != lastNetwork
        lastNetwork = next
        val limited = conserving
        saved.forEach { it.network(next != null, limited, changed) }
    }

    init {
        viewModelScope.launch {
            app.profiles.collect { values ->
                if (values == null) return@collect
                val old = saved.toList()
                for (host in old) if (values.none { it.id == host.id }) {
                    if (selected === host) home()
                    host.close()
                    saved.remove(host)
                }
                for (item in values) {
                    val host = lookup(item.id)
                    if (host != null) host.adopt(item) else add(item)
                }
                loaded = true
                automatic()
            }
        }
        connectivity?.registerDefaultNetworkCallback(listener)
        ContextCompat.registerReceiver(application, battery, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    private var lastAlert = 0L

    /** A short sound, never speech, when an agent waits or is done while the app is in front. */
    private fun alert() {
        val now = android.os.SystemClock.elapsedRealtime()
        if (!settings.alerts || !visible || locked || now - lastAlert < 2_000) return
        lastAlert = now
        try {
            android.media.ToneGenerator(android.media.AudioManager.STREAM_NOTIFICATION, 60)
                .apply { startTone(android.media.ToneGenerator.TONE_PROP_ACK, 160) }
                .also { tone -> viewModelScope.launch { kotlinx.coroutines.delay(400); tone.release() } }
        } catch (_: RuntimeException) {
            // No audio on this device right now.
        }
    }

    private fun add(item: Profile): Computer {
        val value = Computer(app, item, ::lookup)
        value.onAttention = { alert() }
        saved.add(value)
        value.network(connectivity?.activeNetwork != null, conserving, false)
        value.foreground(visible && !locked)
        return value
    }

    fun lookup(id: String) = saved.firstOrNull { it.id == id }

    private fun automatic() {
        if (!loaded || !visible || locked || !allowAutomatic) return
        allowAutomatic = false
        saved.filter { it.profile.automatic && !it.needsLogin }.forEach { it.start() }
    }

    fun foreground(value: Boolean) {
        visible = value
        if (!value) {
            pages.filterIsInstance<PrivatePanel>().forEach { it.hide() }
            app.drafts.flush()
        }
        if (!value && settings.locked) locked = true
        if (value) refreshNetwork()
        saved.forEach { it.foreground(value && !locked) }
        automatic()
    }

    fun unlock() {
        locked = false
        saved.forEach { it.foreground(visible) }
        automatic()
    }

    fun cancelPendingClose() = saved.forEach(Computer::cancelClose)

    fun open(value: Panel) {
        if (panel == value) return
        if (value !is Overlay) moves++
        selected?.leaveOpening()
        cancelPendingClose()
        val previous = panel
        for (page in pages) if (page is PrivatePanel && (page === previous || page.keeps(previous)) && !page.keeps(value)) {
            page.hide()
        }
        selected?.selectedSession?.cancelInput()
        pages.add(value)
    }

    fun back() {
        if (panel !is Overlay) moves++
        selected?.leaveOpening()
        cancelPendingClose()
        if (pages.isNotEmpty()) {
            (pages.removeAt(pages.lastIndex) as? Closeable)?.close()
            return
        }
        val host = selected ?: return
        when {
            host.fullScreen -> host.full()
            host.zoomed -> host.zoom()
            else -> home()
        }
    }

    fun reset() {
        selected?.leaveOpening()
        cancelPendingClose()
        // A close the list asked for is asked where it was sent at once, or not at all.
        closeAsked = null
        pages.asReversed().forEach { (it as? Closeable)?.close() }
        pages.clear()
    }

    fun home() {
        moves++
        reset()
        selected?.showWorkspace(false)
        selected = null
    }

    fun show(host: Computer, terminal: Int? = null) {
        if (host !in saved) return
        moves++
        reset()
        if (selected !== host) {
            selected?.showWorkspace(false)
            selected = host
            host.showWorkspace(true)
            settings.file.edit { putString("last", host.id) }
        }
        if (terminal != null) host.select(terminal)
    }

    fun connect(host: Computer) {
        if (host !in saved) return
        if (host.needsLogin && !host.online) {
            signIn(host)
            return
        }
        when {
            // The computer on screen stays there: its workspace is what the person was looking at.
            selected === host -> { moves++; reset() }
            host.profile.isBridge -> home()
            else -> show(host)
        }
        if (!host.online && !host.connecting) host.start()
    }

    fun signIn(host: Computer) {
        if (host.profile.endpoint.fingerprints.isEmpty()) open(Address(host))
        else open(SignIn(host.profile, host, hop = host.profile.jump?.let(::lookup)?.let(::AddressReview)))
    }

    fun forget(host: Computer) {
        home()
        app.forget(host.id)
    }

    fun dialer(profile: Profile, key: Credential? = null): Dialer {
        val jump = profile.jump?.let(::lookup)
        return Dialer(profile, key, jump?.profile, jump?.profile?.login)
    }

    /** New profiles are persisted only once the chosen transport proves
     * the target. Back or cancellation before then discards the form. */
    fun accept(value: Profile, credential: Credential?, prepared: Connected) {
        if (locked || !visible || !loaded || !value.valid) {
            prepared.close()
            throw LinkException(Failure.Offline)
        }
        val known = lookup(value.id)
        val greeting = prepared.bridge?.greeting
        val profile = if (greeting != null) value.copy(installation = greeting.installation, keeper = greeting.keeper)
            else value
        val host = known ?: add(profile)
        if (known != null) {
            known.disconnect()
            known.adopt(profile)
        }
        app.update(profile, adding = true)
        when {
            // Signing in again to the computer on screen keeps its workspace there.
            known != null && selected === known -> { moves++; reset() }
            profile.isBridge -> home()
            else -> show(host)
        }
        host.start(credential, prepared)
    }

    override fun onCleared() {
        connectivity?.unregisterNetworkCallback(listener)
        app.unregisterReceiver(battery)
        reset()
        saved.forEach { it.close() }
    }
}
