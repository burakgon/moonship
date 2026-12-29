package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** One light connection to one computer while the app is out of sight: it hears how the agents there go, and nothing of what they write. It draws nothing and knows no
 * window. That it is heard is said only for as long as it answers. */
internal class Lookout(private val outside: Lookouts, profile: Profile, private val scope: CoroutineScope) {
    var profile = profile
        private set
    val id = profile.id
    val hearing = AgentHearing(id)
    var link: Connected? = null
        private set
    val bridge: Bridge? get() = link?.bridge?.takeIf { it.active }
    /** It answered, and nothing says otherwise since. */
    var heard by mutableStateOf(false)
        private set
    /** When it answered last, in ms since 1970; 0 where it never did. */
    var last by mutableStateOf(0L)
        private set
    /** Why nobody but a person can go on: signing in, or another computer that answers there. */
    var stuck by mutableStateOf<Failure?>(null)
        private set
    private var run: Job? = null
    /** Ends the wait for the next try. */
    private var nudge = CompletableDeferred<Unit>()

    fun start() {
        if (run?.isActive == true) return
        run = scope.launch {
            var tries = 0
            while (isActive) {
                val began = SystemClock.elapsedRealtime()
                val ended = CompletableDeferred<LinkException>()
                try {
                    val value = outside.dialer(this@Lookout).connect()
                    if (!isActive) return@launch value.close()
                    listen(value, ended)
                    val why = ended.await()
                    if (SystemClock.elapsedRealtime() - began > 60_000) tries = 0
                    throw why
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    val why = error.failure()
                    lose()
                    if (!why.retryable && !why.passes) {
                        stuck = why
                        outside.changed()
                        // Another network, or what a person changed of the computer, may do it.
                        nudge.await()
                        stuck = null
                    }
                } finally { if (!isActive) lose() }
                nudge = CompletableDeferred()
                val wait = WAITS[tries.coerceAtMost(WAITS.lastIndex)]
                tries++
                withTimeoutOrNull(wait) { nudge.await() }
            }
        }
    }

    private suspend fun listen(value: Connected, ended: CompletableDeferred<LinkException>) {
        val client = value.bridge ?: run {
            value.close()
            throw LinkException(Failure.Incompatible)
        }
        link = value
        client.interactive = false
        client.conserving = true
        client.onClosed = { ended.complete(it) }
        outside.told(this, hearing.meets(client.greeting.keeper))
        client.watchSidebar(onRetry = {}) { result ->
            if (link !== value) return@watchSidebar
            answered()
            outside.awake()
            when (val reply = result.getOrNull()) {
                is Reply.Layout -> outside.told(this, hearing.list(reply.sidebar.byClock(seconds()), seconds()))
                is Reply.Info -> outside.told(this, hearing.status(reply.facts, SystemClock.elapsedRealtime(), seconds()))
                else -> client.stop(result.exceptionOrNull() as? LinkException ?: LinkException(Failure.Invalid))
            }
        }
        client.start()
        client.pause()
        scope.launch {
            delay(SETTLES)
            if (link === value) hearing.settled()
        }
    }

    fun settle(terminal: Int) = scope.launch {
        delay(StatusHold.WAIT)
        outside.told(this@Lookout, hearing.settle(terminal, SystemClock.elapsedRealtime(), seconds()))
    }

    private fun answered() {
        last = System.currentTimeMillis()
        if (heard) return
        heard = true
        stuck = null
        outside.changed()
    }

    private fun lose() {
        val was = link
        link = null
        was?.bridge?.onClosed = {}
        was?.close()
        if (!heard) return
        heard = false
        outside.changed()
    }

    /** Whether the computer still answers; one that does not is reached anew at once. */
    suspend fun check() {
        val client = bridge
        if (client == null) return nudge()
        val there = try { withTimeoutOrNull(PATIENCE) { client.ping(PATIENCE) } != null } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { false }
        if (client !== bridge) return
        if (there) answered() else client.stop(LinkException(Failure.Timeout))
    }

    /** Something changed that may lead there now. */
    fun nudge() { nudge.complete(Unit) }

    fun adopt(next: Profile) {
        val same = profile.copy(selected = null, receipts = emptyMap()) == next.copy(selected = null, receipts = emptyMap())
        profile = next
        if (!same && !heard) nudge()
    }

    fun stop() {
        run?.cancel()
        run = null
        lose()
    }

    /** Opens the conversation of [place] for one thing, and lets it go again. None where another one is in that Terminal by now. */
    suspend fun <T> within(place: AlertPlace, act: suspend (ChatLine) -> T): T {
        val client = bridge ?: throw LinkException(Failure.Offline)
        val list = hearing.sidebar
        val chat = list.chats[place.terminal] ?: list.talks[place.terminal]
        if (chat == null || chat != place.chat) throw LinkException(Failure.Conflict)
        val line = ChatLine(place.terminal, "android ${BuildConfig.VERSION_NAME}", ChatRoom.deviceName(outside.app), last = 8, meant = chat.takeIf { place.terminal in list.talks })
        val there = CompletableDeferred<Unit>()
        line.onChange = { if (line.ready) there.complete(Unit) }
        line.onEnd = { there.completeExceptionally(it) }
        try {
            line.connect { opening, receive, end -> client.chat(place.terminal, opening, receive, end) }
            withTimeoutOrNull(OPENS) { there.await() } ?: throw LinkException(Failure.Timeout)
            return act(line)
        } finally { line.close() }
    }

    companion object {
        /** Soon again at first, and seldom where a computer sleeps: a try costs more than the wait. */
        val WAITS = longArrayOf(2_000, 8_000, 30_000, 120_000, 480_000)
        /** All that stood as it was reached has been told by then. */
        private const val SETTLES = 4_000L
        private const val PATIENCE = 12_000L
        private const val OPENS = 8_000L
        fun seconds() = System.currentTimeMillis() / 1000
    }
}
