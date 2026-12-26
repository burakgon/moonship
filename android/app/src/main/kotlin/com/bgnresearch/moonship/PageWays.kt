package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PageWay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** By what the pages of [host]'s browser, and the answers of its sign-ins, go out from it as it is reached now. It is used by the main thread. */
internal class PageWays(private val host: Computer) {
    /** The way over a connection stays the same one: it knows what the computer at its end can do. */
    private var last: Pair<Any, PageWay>? = null
    private var proven = 0L

    /** The way there is now. A computer that is being reached is waited for, for twenty seconds at most. [Failure.Offline] where it is not there then. */
    suspend fun now(): PageWay {
        withTimeoutOrNull(20_000) { snapshotFlow { host.online || !host.connecting }.first { it } }
        val link = host.link.takeIf { host.online } ?: return paired()
        val active = { host.link === link && host.online }
        val ssh = link.login?.ssh?.takeIf { it.active }
        val through = link.through
        val direct = link.direct
        return when {
            direct != null -> over(link) { PageWay.direct(direct, active) }
            through != null -> over(link) { PageWay.through(through, active) }
            ssh != null -> over(link) {
                // Of a computer without Moonship nothing else says that its connection broke: it would be taken for connected.
                PageWay.ssh(ssh, { if (link.bridge == null) host.scope.launch { host.ended(link) } }, active)
            }
            else -> throw LinkException(Failure.Offline)
        }
    }

    private fun over(by: Any, make: () -> PageWay): PageWay = last?.takeIf { it.first === by }?.second ?: make().also { last = by to it }

    /** A Mac that knows this phone shows its pages also where nobody connected it: by the address that answers. */
    private suspend fun paired(): PageWay {
        val before = last?.takeIf { (path, way) -> path is Direct && way.active() && SystemClock.elapsedRealtime() - proven < 10_000 }
        if (before != null) return before.second
        val path = host.readPaired { it.ping() }.path
        proven = SystemClock.elapsedRealtime()
        return PageWay.direct(path) { host.phase == Phase.Idle && host.allows(path) }.also { last = path to it }
    }
}
