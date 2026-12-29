package com.bgnresearch.moonship

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.core.net.toUri
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Tailnet
import java.io.File
import java.lang.ref.WeakReference
import java.security.SecureRandom
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull

/** This phone in the person's Tailscale network, by the app itself (ADR-0077): signing in with one press, and when it runs. How it stands is [Tailnet.state]. Who never signed
 * in has nothing of it: nothing runs, and nothing is kept. */
internal class PhoneTailnet(private val app: MoonshipApp, private val scope: CoroutineScope) {
    private val kept = app.getSharedPreferences("tailnet", Context.MODE_PRIVATE)
    /** Switched off by a person, who stays signed in. */
    var paused by mutableStateOf(kept.getBoolean(PAUSED, false))
        private set
    /** A sign-in was asked for and has not come to an end. */
    var signingIn by mutableStateOf(false)
        private set
    /** Why it could not begin at all, in the phone's words: it keeps no secret, or has no browser. */
    var broken by mutableStateOf<Int?>(null)
        private set
    /** The network is being told that this phone leaves it. */
    var leaving by mutableStateOf(false)
        private set
    /** Signed out, and the network could not be told: it goes on listing this phone. So until a person has read it. */
    var untold by mutableStateOf(false)
    /** It is, or will be in a moment, the way to computers of that network. */
    val used get() = Tailnet.state.value.signedIn && !paused

    /** The app's window as it was made last. A turn or a fold makes another, also while the address of the page is being fetched. */
    var over = WeakReference<Activity>(null)

    private val beginning = Mutex()
    private var begun = false
    private var page: Job? = null
    /** The page stands over the app, or did until a moment ago. */
    private var opened = false
    /** What is to be looked at in a while: whether the page was closed, or whether the app is still out of sight. */
    private var later: Job? = null
    /** Agents are heard while the app is closed, some of them maybe over that network. */
    var listening = false
    private val inFront = mutableSetOf<Any>()
    private val seen = MutableStateFlow(false)
    private var way = ""

    /** As the app starts, before it connects to a computer. */
    suspend fun begin() = beginning.withLock {
        if (begun) return@withLock
        begun = true
        val key = key() ?: return@withLock
        try {
            Tailnet.known(setup(key))
            if (used) Tailnet.start(setup(key))
        } catch (_: LinkException) { broken = R.string.tailscale_unreached }
    }

    /** Opens Tailscale's own page over the app, and closes it as soon as a person has signed in there. */
    fun signIn() {
        if (signingIn || leaving) return
        signingIn = true
        broken = null
        // Android takes the network from an app that a browser stands over.
        app.signIns.joining = true
        page = scope.launch {
            try {
                begin()
                pause(false)
                Tailnet.start(setup(key() ?: made() ?: return@launch))
                val asks = withTimeoutOrNull(ASKED) { Tailnet.state.first { it.url.isNotEmpty() || it.settled } }
                if (asks == null) broken = R.string.tailscale_unreached
                else if (!asks.settled) {
                    // Android opens nothing for an app that is out of sight.
                    seen.first { it }
                    opened = open(Tailnet.state.value.url.ifEmpty { asks.url })
                    if (!opened) return@launch
                    Tailnet.state.first { it.settled }
                    if (!seen.value) comeBack()
                }
            } catch (_: LinkException) { broken = R.string.tailscale_unreached
            } finally {
                opened = false
                signingIn = false
                app.signIns.joining = false
                // Why it failed is to be read still.
                if (Tailnet.state.value.run { !signedIn && stands != Tailnet.Stands.Failed }) scope.launch { rest() }
            }
        }
    }

    fun use(on: Boolean) {
        if (on != paused || leaving || !Tailnet.state.value.signedIn) return
        pause(!on)
        if (on) again() else scope.launch { rest() }
    }

    /** Once more, where it did not begin. */
    fun again() {
        broken = null
        Tailnet.comes()
        scope.launch { wake() }
    }

    /** It goes on where a person leaves the page meanwhile, and the page tells how it ended. */
    fun signOut() {
        if (leaving) return
        leaving = true
        page?.cancel()
        scope.launch {
            try {
                val told = try { Tailnet.signOut() } catch (_: LinkException) { false }
                pause(false)
                broken = null
                untold = !told
                app.vault.write(NAME, null)
            } finally { leaving = false }
        }
    }

    /** Whether [window] is in front. Out of sight it goes on for as long as a computer is connected, by what [busy] says, and not longer. */
    fun front(window: Any, visible: Boolean, busy: () -> Boolean) {
        if (visible) inFront += window else inFront -= window
        seen.value = inFront.isNotEmpty()
        later?.cancel()
        later = when {
            !seen.value -> scope.launch {
                do delay(REST) while (signingIn || listening || busy())
                if (Tailnet.state.value.stands != Tailnet.Stands.Off) rest()
            }
            // A person who comes back from the page without having signed in has closed it. Whoever has signed in is let in within moments.
            opened -> page.let { mine ->
                scope.launch {
                    delay(LATE)
                    if (Tailnet.state.value.url.isEmpty()) delay(LET_IN)
                    mine?.cancel()
                }
            }
            else -> null
        }
        if ((seen.value || listening) && begun && used) {
            Tailnet.comes()
            scope.launch { wake() }
        }
    }

    /** The phone goes to the internet by the interface [way] now. */
    fun network(way: String) {
        if (way == this.way) return
        this.way = way
        if (begun) scope.launch { wokenUp() }
    }

    /** Starts it where it is wanted still, and else leaves it as it is without. */
    private suspend fun wake() {
        val key = key()
        if (key == null && used) broken = R.string.storage_error
        if (key == null || !used) return rest()
        try { Tailnet.start(setup(key)) } catch (_: LinkException) {
            broken = R.string.tailscale_unreached
            return rest()
        }
        broken = null
        wokenUp()
    }

    private suspend fun wokenUp() = try { Tailnet.woken(way) } catch (_: LinkException) { }

    private suspend fun rest() = try { Tailnet.stop() } catch (_: LinkException) { }

    private fun pause(value: Boolean) {
        paused = value
        kept.edit { putBoolean(PAUSED, value) }
    }

    /** None where nobody signed in, or where this phone cannot read it any more: a person signs in anew then. */
    private suspend fun key(): ByteArray? = try { app.vault.read(NAME)?.let { Base64.decode(it, Base64.NO_WRAP) } } catch (cancelled: CancellationException) { throw cancelled
    } catch (_: Exception) { null }

    /** None where this phone cannot keep it. */
    private suspend fun made(): ByteArray? = try {
        ByteArray(32).also(SecureRandom()::nextBytes).also { app.vault.write(NAME, Base64.encodeToString(it, Base64.NO_WRAP)) }
    } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {
        broken = R.string.storage_error
        null
    }

    private suspend fun setup(key: ByteArray): Tailnet.Setup {
        // The name that a person gave it is read first: the network would show another one until then.
        try { app.phone.known() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { }
        return Tailnet.Setup(File(app.noBackupFilesDir, NAME), key, "moonship-" + app.phone.name, control)
    }

    /** In the browser's own page over the app where it has such, which Android then keeps in one task with it. False where this phone has no browser. */
    private fun open(url: String): Boolean = try {
        val page = Intent(Intent.ACTION_VIEW, url.toUri()).putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        checkNotNull(over.get()).startActivity(page)
        true
    } catch (_: RuntimeException) {
        // That there is none, or that it opens nothing for another app.
        broken = R.string.tailscale_no_page
        false
    }

    /** Brings the app to the front, which closes the page over it. */
    private fun comeBack() = app.startActivity(Intent(app, MainActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))

    companion object {
        /** Another server than Tailscale's own, for tests. */
        internal var control = ""
        private const val NAME = "tailnet"
        private const val PAUSED = "paused"
        private const val REST = 60_000L
        private const val LATE = 3_000L
        /** So long at most a sign-in takes to reach the app that is in front again. */
        private const val LET_IN = 15_000L
        /** So long the address of the page is waited for: without the internet it never comes. */
        private const val ASKED = 30_000L
    }
}

/** The sign-in has come to an end, whatever the network says of the phone then. */
private val Tailnet.State.settled get() = stands == Tailnet.Stands.On || stands == Tailnet.Stands.Approval || stands == Tailnet.Stands.Locked || stands == Tailnet.Stands.Failed
