package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.Through
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull

/** How long the way that is asked first has before the next one is asked too, in milliseconds. */
internal const val HEAD_START = 1_500L

/** What the first of these ways brings that comes through. Each begins once those before it have failed, or the last of them has had its [headStart]. What another one
 * still brings is closed: nothing was sent over it. Where none comes through, that is told which may pass by itself, and else what became of the first, or of the one
 * whose place is [telling]. A failure that [ends] it is told at once. */
internal suspend fun <T : Closeable> soonest(ways: List<suspend () -> T>, headStart: Long = HEAD_START, telling: Int? = null, ends: (Failure) -> Boolean = { false }): T {
    if (ways.isEmpty()) throw LinkException(Failure.Offline)
    if (ways.size == 1) return ways.first()()
    var winner: T? = null
    val failures = arrayOfNulls<Exception>(ways.size)
    try {
        coroutineScope {
            var over = 0
            val news = Channel<Unit>(Channel.CONFLATED)
            val jobs = ways.mapIndexed { at, way ->
                launch(start = CoroutineStart.LAZY) {
                    try {
                        val value = way()
                        if (winner == null) winner = value else value.close()
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        failures[at] = error
                        if (ends(error.failure())) throw error
                    }
                    over++
                    news.trySend(Unit)
                }
            }
            var begun = 0
            while (winner == null && over < ways.size) {
                if (begun < ways.size) jobs[begun++].start()
                if (begun < ways.size) withTimeoutOrNull(headStart) { while (winner == null && over < begun) news.receive() }
                else while (winner == null && over < begun) news.receive()
            }
            jobs.forEach { it.cancel() }
        }
        return winner ?: throw telling?.let { failures[it] } ?: failures.firstOrNull { it?.failure()?.retryable == true } ?: failures.firstNotNullOfOrNull { it }
            ?: LinkException(Failure.Offline)
    } catch (error: Throwable) {
        winner?.close()
        throw error
    }
}

/** Whether something goes on to reach a computer in this [phase]. Once the one in between said that it does not reach that computer either, after so many [misses], nothing
 * does: it is asked again only now and then, and says by itself when it reaches it. While that computer [waits] for the one in between it goes as with that. */
internal fun reachedFor(phase: Phase, misses: Int, failure: Failure?, waits: Boolean): Boolean = when (phase) {
    Phase.Connecting, Phase.Recovering -> waits || misses == 0 || failure != Failure.Refused
    Phase.Verifying, Phase.Waiting -> true
    Phase.Idle, Phase.Online, Phase.Stopped -> false
}

/** A way to a computer over another one that is connected by itself now. */
internal class WayOver(
    val via: Via,
    /** The connection to the one in between: what that let this phone in with, or the sign-in there with a way to sign in once more. */
    private val direct: Direct?,
    private val login: SSH?,
    private val signIn: suspend () -> Login,
    /** This phone's own id. */
    private val phone: suspend () -> String,
) {
    suspend fun open(): Through {
        if (direct != null) return Through.direct(direct, via.name)
        val account = (login ?: throw LinkException(Failure.Offline)).endpoint.account
        val logins = SignIns(signIn(), signIn)
        return try { Through.ssh(via.name, phone(), account, logins::next, { logins.active }, logins::close) }
        catch (error: Throwable) { logins.close(); throw error }
    }
}

/** The sign-ins to a computer that carry what goes through it to one other. Its SSH takes ten commands at a time on one connection, where nobody changed that, and
 * every page of a browser opens several: where one connection is full another one is made. The first carries the Terminals and ends all with it. */
internal class SignIns(private val first: Login, private val dial: suspend () -> Login) : Closeable {
    private val lock = Mutex()
    private val more = mutableListOf<Login>()
    @Volatile private var closed = false
    val active get() = !closed && first.ssh.active

    suspend fun next(): SSH = lock.withLock {
        if (!active) throw LinkException(Failure.Offline)
        more.removeAll { !it.ssh.active }
        (listOf(first) + more).firstOrNull { it.ssh.carries < FULL }?.let { return@withLock it.ssh }
        if (more.size >= MOST) throw LinkException(Failure.Overflow)
        val next = dial()
        if (closed) { next.close(); throw LinkException(Failure.Offline) }
        more += next
        next.ssh
    }

    override fun close() {
        closed = true
        first.close()
        more.toList().forEach(Login::close)
    }

    private companion object {
        const val FULL = 7
        const val MOST = 5
    }
}
