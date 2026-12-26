package com.bgnresearch.moonship

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Tailnet
import java.io.File
import java.lang.ref.WeakReference
import java.security.SecureRandom
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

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
    /** It could not begin at all: this phone keeps no secret, or has no browser. */
    var broken by mutableStateOf(false)
        private set
    /** It is, or will be in a moment, the way to computers of that network. */
    val used get() = Tailnet.state.value.signedIn && !paused

    private val beginning = Mutex()
    private var begun = false
    private var page: Job? = null
    private var resting: Job? = null
    private val inFront = mutableSetOf<Any>()
    private var way = ""

    /** As the app starts, before it connects to a computer. */
    suspend fun begin() = beginning.withLock {
        if (begun) return@withLock
        begun = true
        val key = key() ?: return@withLock
        try {
            Tailnet.known(setup(key))
            if (used) Tailnet.start(setup(key))
        } catch (_: LinkException) { broken = true }
    }

    /** Opens Tailscale's own page over [activity], and closes it as soon as a person has signed in there. */
    fun signIn(activity: Activity) {
        if (signingIn) return
        signingIn = true
        broken = false
        val under = WeakReference(activity)
        // Android takes the network from an app that a browser stands over.
        app.signIns.joining = true
        page = scope.launch {
            try {
                begin()
                pause(false)
                Tailnet.start(setup(key() ?: made()))
                val asks = Tailnet.state.first { it.url.isNotEmpty() || it.settled }
                if (!asks.settled) {
                    under.get()?.open(asks.url) ?: return@launch
                    Tailnet.state.first { it.settled }
                    under.get()?.run { startActivity(Intent(this, javaClass).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)) }
                }
            } catch (_: LinkException) { broken = true
            } catch (_: ActivityNotFoundException) { broken = true
            } finally {
                signingIn = false
                app.signIns.joining = false
                if (!Tailnet.state.value.signedIn) scope.launch { rest() }
            }
        }
    }

    /** The page was left before anybody had signed in. */
    fun giveUp() { page?.cancel() }

    fun use(on: Boolean) {
        if (on != paused || !Tailnet.state.value.signedIn) return
        pause(!on)
        scope.launch { if (on) wake() else rest() }
    }

    /** False where the network could not be told: it goes on listing this phone. */
    suspend fun signOut(): Boolean {
        page?.cancel()
        val told = try { Tailnet.signOut() } catch (_: LinkException) { false }
        pause(false)
        app.vault.write(NAME, null)
        return told
    }

    /** Whether [window] is in front. Out of sight it goes on for as long as a computer is connected, by what [busy] says, and not longer. */
    fun front(window: Any, visible: Boolean, busy: () -> Boolean) {
        if (visible) inFront += window else inFront -= window
        resting?.cancel()
        if (inFront.isNotEmpty()) scope.launch {
            if (begun && used) wake()
            // A person who comes back from the page without having signed in has closed it.
            delay(LATE)
            if (signingIn && inFront.isNotEmpty() && Tailnet.state.value.run { url.isNotEmpty() && !settled }) giveUp()
        } else resting = scope.launch {
            do delay(REST) while (signingIn || busy())
            rest()
        }
    }

    /** The phone goes to the internet by the interface [way] now. */
    fun network(way: String) {
        if (way == this.way) return
        this.way = way
        if (begun) scope.launch { wokenUp() }
    }

    private suspend fun wake() {
        val key = key() ?: return
        try { Tailnet.start(setup(key)) } catch (_: LinkException) { broken = true }
        wokenUp()
    }

    private suspend fun wokenUp() = try { Tailnet.woken(way) } catch (_: LinkException) { }

    private suspend fun rest() = try { Tailnet.stop() } catch (_: LinkException) { }

    private fun pause(value: Boolean) {
        paused = value
        kept.edit().putBoolean(PAUSED, value).apply()
    }

    private suspend fun key(): ByteArray? = app.vault.read(NAME)?.let { Base64.decode(it, Base64.NO_WRAP) }

    private suspend fun made() = ByteArray(32).also(SecureRandom()::nextBytes).also { app.vault.write(NAME, Base64.encodeToString(it, Base64.NO_WRAP)) }

    private fun setup(key: ByteArray) = Tailnet.Setup(File(app.noBackupFilesDir, NAME), key, "moonship-" + app.phone.name, control)

    /** In the browser's own page over the app where it has such, which Android then keeps in one task with it. */
    private fun Activity.open(url: String) = startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))
        .putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) }))

    companion object {
        /** Another server than Tailscale's own, for tests. */
        internal var control = ""
        private const val NAME = "tailnet"
        private const val PAUSED = "paused"
        private const val REST = 60_000L
        private const val LATE = 3_000L
    }
}

/** The sign-in has come to an end, whatever the network says of the phone then. */
private val Tailnet.State.settled get() = stands == Tailnet.Stands.On || stands == Tailnet.Stands.Approval || stands == Tailnet.Stands.Locked || stands == Tailnet.Stands.Failed
