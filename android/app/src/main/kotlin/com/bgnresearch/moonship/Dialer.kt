package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.Capability
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Desktop
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.Through
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel as Queue
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** At most two addresses belonging to one identity. Dispose of every late
 * success. Only the winner may request a capture, send a key or start work. */
internal suspend fun <T : Closeable> firstRoute(
    hosts: List<String>,
    delayMillis: Long = 65,
    stopOnRejection: Boolean = false,
    connect: suspend (String) -> T,
): T = firstOf(hosts.take(2), { it * delayMillis }, { stopOnRejection && !it.retryable }, connect)

/** How long after the first of these ways in the others are asked, in milliseconds: Moonship Direct is for a computer whose Moonship is older than the road, which has
 * a head start before it. */
internal fun List<Direct>.pace(): (Int) -> Long {
    val road = firstOrNull()?.road != null
    return { at -> if (at == 0) 0L else if (road) AHEAD + (at - 1) * 65 else at * 65L }
}
private const val AHEAD = 700L

/** The first of these [hosts] that answers, each asked [after] a while. A failure that [ends] it is told at once, else the last that will not pass by itself, or the
 * first. */
internal suspend fun <H, T : Closeable> firstOf(
    hosts: List<H>,
    after: (Int) -> Long,
    ends: (Failure) -> Boolean = { false },
    connect: suspend (H) -> T,
): T {
    if (hosts.isEmpty()) throw LinkException(Failure.Offline)
    if (hosts.size == 1) return connect(hosts.first())
    var winner: T? = null
    try {
        coroutineScope {
            val replies = Queue<Result<T>>(capacity = hosts.size, onUndeliveredElement = { it.getOrNull()?.close() })
            val jobs = hosts.mapIndexed { index, host ->
                launch {
                    if (index != 0) delay(after(index))
                    try {
                        val value = connect(host)
                        if (!replies.trySend(Result.success(value)).isSuccess) value.close()
                    } catch (error: CancellationException) {
                        throw error
                    } catch (error: Exception) {
                        replies.trySend(Result.failure(error))
                    }
                }
            }
            try {
                var failure: Throwable? = null
                for (i in jobs.indices) {
                    val result = replies.receive()
                    if (result.isSuccess) {
                        winner = result.getOrThrow()
                        break
                    }
                    val issue = result.exceptionOrNull()!!
                    if (ends(issue.failure())) throw issue
                    if (failure == null || !issue.failure().retryable) failure = issue
                }
                if (winner == null) throw failure ?: LinkException(Failure.Offline)
            } finally {
                jobs.forEach { it.cancel() }
                replies.cancel()
            }
        }
        return winner ?: throw LinkException(Failure.Offline)
    } catch (error: Throwable) {
        winner?.close()
        throw error
    }
}

/** It may pass by itself. So may what a computer in between says of the one behind it: that one is away, or was a moment ago. */
internal val Failure.retryable get() = this == Failure.Offline || this == Failure.Timeout || this == Failure.Ended || this == Failure.Refused

/** What a computer may answer for a moment while another Moonship takes the place of its own. */
internal val Failure.passes get() = this == Failure.Invalid || this == Failure.Incompatible || this == Failure.Remote || this == Failure.Channel || this == Failure.Unsupported

internal class Login(val ssh: SSH, private val jump: SSH?) : Closeable {
    override fun close() {
        ssh.close()
        jump?.close()
    }
}

/** What [reach] connected, for a form that takes a computer in. None where Moonship was started anew there since the phone saved it: the way in is right, and
 * who connects by it is asked about the new Terminals. To end with that here would leave a phone that has lost its way in none to get another. */
internal suspend fun reached(reach: suspend () -> Connected): Connected? = try { reach() } catch (error: Exception) {
    if (error.failure() == Failure.Keeper) null else throw error
}

internal class Connected(
    val host: String,
    val login: Login? = null,
    val direct: Direct? = null,
    val bridge: Bridge? = null,
    val resumed: Int? = null,
    val fileAccess: Boolean = false,
    /** It is reached over another computer: how, and over which one. */
    val through: Through? = null,
    val via: Via? = null,
) : Closeable {
    override fun close() {
        bridge?.close()
        login?.close()
        through?.close()
    }
}

/** Whether the computer lets this phone in no more. A Mac ends whatever a phone that was removed there asks for without a word, and it does the same with something
 * that it cannot do just now: only where nothing comes to what every phone may ask, twice, is this phone not known there. */
private suspend fun Direct.forgets(): Boolean {
    repeat(2) { again ->
        if (again > 0) delay(400)
        try {
            ping()
            return false
        } catch (error: LinkException) {
            if (error.failure != Failure.Ended) return false
        }
    }
    return true
}

/** What was seen of the road to a computer on the network that the phone is on. */
internal class RoadSense {
    /** It found the computer nowhere the last time: a sign-in does not wait for it as long. */
    @Volatile var silent = false
}

/** Dial from immutable snapshots. A network change is never authority to
 * accept a new host key, account, installation or Keeper. */
internal class Dialer(
    val profile: Profile,
    private val credentials: Credential?,
    private val jumpHost: Profile?,
    private val jumpCredential: Credential?,
    /** The ways over other computers that are here now. */
    private val ways: List<WayOver> = emptyList(),
    private val sense: RoadSense = RoadSense(),
    /** The app is out of sight, and hears how the agents go while the phone sleeps. */
    private val listens: Boolean = false,
) {
    val hasSSH get() = credentials != null && profile.endpoint.fingerprints.isNotEmpty()

    private suspend fun jump(): SSH? {
        if (profile.jump == null) return null
        val known = jumpHost?.takeIf { it.id == profile.jump && it.simpleRoute && it.id != profile.id }
            ?: throw LinkException(Failure.Proxy)
        val key = jumpCredential ?: throw LinkException(Failure.Authentication)
        return SSH.connect(known.endpoint, key)
    }

    suspend fun fingerprint(): String {
        val jump = jump()
        return try { SSH.fingerprint(profile.endpoint, profile.proxy, jump) } finally { jump?.close() }
    }

    suspend fun ssh(preferred: String? = null, exactPin: String? = null): Login {
        val key = credentials ?: throw LinkException(Failure.Authentication)
        val loginJump = jump()
        try {
            val pinned = if (exactPin != null) profile.endpoint.copy(fingerprints = listOf(exactPin)) else profile.endpoint
            val hosts = profile.addresses.sortedBy { it != preferred }
            // For two routes, race read-only host key probes. Do not issue
            // two authentication attempts for the same password.
            val host = if (hosts.size > 1 && profile.simpleRoute) {
                firstRoute(hosts, 150, stopOnRejection = exactPin != null) { address ->
                    val pin = SSH.fingerprint(pinned.copy(host = address))
                    if (pin !in pinned.fingerprints) throw LinkException(Failure.Identity, fingerprint = pin)
                    VerifiedHost(address)
                }.host
            } else hosts.firstOrNull() ?: throw LinkException(Failure.Invalid)
            val ssh = SSH.connect(pinned.copy(host = host), key, profile.proxy, loginJump)
            return Login(ssh, loginJump)
        } catch (error: Throwable) {
            loginJump?.close()
            throw error
        }
    }

    private class VerifiedHost(val host: String) : Closeable {
        override fun close() = Unit
    }

    private suspend fun prepare(pipe: BytePipe, resumed: Int? = null, timeoutMillis: Long = 12_000) =
        Bridge.prepare(pipe, profile.installation, profile.keeper, resumed, timeoutMillis)

    suspend fun overSSH(preferred: String? = null, exactPin: String? = null): Connected {
        val login = ssh(preferred, exactPin)
        return try {
            val bridge = if (profile.isBridge) prepare(login.ssh.exec(Desktop.BRIDGE)) else null
            Connected(login.ssh.endpoint.networkHost, login = login, bridge = bridge, fileAccess = true)
        } catch (error: Throwable) {
            login.close()
            throw error
        }
    }

    suspend fun verifyServiceLogin(): Login {
        val login = ssh()
        try {
            if (profile.isBridge) {
                if (profile.greeting == null) throw LinkException(Failure.Identity)
                prepare(login.ssh.exec(Desktop.BRIDGE)).close()
            }
            return login
        } catch (error: Throwable) {
            login.close()
            throw error
        }
    }

    suspend fun direct(
        timeoutMillis: Long = 2_000,
        preferred: String? = null,
        replacingSilentPath: Boolean = false,
        upgrade: Boolean = false,
        routes: List<Direct> = profile.entries,
    ): Connected {
        if (routes.isEmpty()) throw LinkException(Failure.Expired)
        if (routes.any { route -> profile.entries.none(route::same) }) throw LinkException(Failure.Identity)
        val greeting = profile.greeting
        val selected = profile.selected?.takeIf { greeting != null }
        if (upgrade && selected == null) throw LinkException(Failure.Invalid)
        val proof = if (selected != null && greeting != null) Bridge.resumeProof(greeting, selected) else byteArrayOf()
        val started = System.nanoTime()
        fun remaining() = if (!replacingSilentPath && !upgrade) timeoutMillis else
            (timeoutMillis - (System.nanoTime() - started) / 1_000_000L).coerceAtLeast(1L)
        // The road first, then the address that answered last.
        val sorted = routes.sortedBy { if (it.road != null) 0 else if (it.host == preferred) 1 else 2 }
        // One that does not know the phone's key by the road may know its certificate.
        return firstOf(sorted, if (replacingSilentPath) { _ -> 0L } else sorted.pace(), { !it.retryable && it != Failure.Forgotten }) { service ->
            val channel = if (selected != null) Capability.Resume else Capability.Terminal
            val stream = try { service.open(channel, proof, remaining()) } catch (error: LinkException) {
                if (error.failure == Failure.Ended && service.road == null && service.forgets()) throw LinkException(Failure.Forgotten)
                throw error
            }
            val bridge = Bridge.prepare(stream, profile.installation, profile.keeper, selected,
                timeoutMillis = if (replacingSilentPath || upgrade) remaining() else 12_000)
            if (upgrade) bridge.proveUpgrade(remaining())
            else if (replacingSilentPath) bridge.proveRoute(remaining())
            Connected(service.host, direct = service, bridge = bridge, resumed = selected, fileAccess = stream.offersFiles)
        }
    }

    /** By itself where this phone can, or over another computer that is here. Its own address has a head start; the way that comes through first is taken. Whichever
     * that is, the greeting on it says which computer answers. */
    suspend fun connect(preferred: String? = null): Connected {
        val all = mutableListOf<suspend () -> Connected>()
        if (profile.own && (ways.isEmpty() || hasSSH || profile.access != null || profile.road != null)) all += { itself(preferred) }
        for (way in ways) all += { over(way) }
        return soonest(all)
    }

    private suspend fun over(way: WayOver): Connected {
        // Nothing but its installation tells that it is the right one that answers there.
        if (profile.installation == null) throw LinkException(Failure.Identity)
        val through = way.open()
        return try {
            Connected("", bridge = prepare(through.terminal(), timeoutMillis = Through.LONGEST), fileAccess = true, through = through, via = way.via)
        } catch (error: Throwable) {
            through.close()
            throw error
        }
    }

    private suspend fun itself(preferred: String?): Connected {
        val (road, others) = profile.entries.partition { it.road != null }
        if (road.isEmpty()) return without(preferred, others)
        if (!listens) return byRoad(preferred)
        // Both sides of the road speak more often than those of the ways before it, and each word wakes the phone: it is for where nothing else leads there.
        if (hasSSH || others.isNotEmpty()) try {
            return without(preferred, others)
        } catch (error: LinkException) {
            if (error.failure == Failure.Keeper || error.failure == Failure.Installation) throw error
        }
        return direct(3_000, preferred, routes = road.map(Direct::quietly))
    }

    /** By the ways that there were before the road: the addresses of Moonship Direct, or a sign-in. */
    private suspend fun without(preferred: String?, addresses: List<Direct>): Connected {
        if (profile.route != Route.SSH && profile.access != null) {
            try {
                val fastFallback = hasSSH && !profile.directOnly
                return direct(if (fastFallback) 800 else 3_000, preferred, routes = addresses)
            } catch (error: LinkException) {
                // One that no longer knows this phone says so to whoever is signed in.
                if (profile.directOnly || !hasSSH || !error.failure.retryable && error.failure != Failure.Expired && error.failure != Failure.Forgotten) throw error
            }
        }
        if (profile.route == Route.Direct) throw LinkException(Failure.Expired)
        return overSSH(preferred)
    }

    /** The road finds it wherever it is (ADR-0087). Where that takes longer than it does as a rule a sign-in begins beside it: its Moonship may be an older one again, or
     * nothing but SSH gets through. Which of the two is there first is taken, and the work goes over to the road later. */
    private suspend fun byRoad(preferred: String?): Connected {
        val signs = hasSSH && !profile.directOnly
        val road: suspend () -> Connected = { found(preferred, signs) }
        if (!signs) return road()
        // That another Moonship answers there is for a person to decide, and nothing that a sign-in would mend.
        return soonest(listOf(road, { overSSH(preferred) }), if (sense.silent) 300 else 1_200, telling = 1) { it == Failure.Keeper || it == Failure.Installation }
    }

    /** A computer that stops at this very moment closes the way as one does that turns the phone away: where nothing else leads there it is asked twice. */
    private suspend fun found(preferred: String?, signs: Boolean): Connected {
        var again = false
        while (true) try {
            return direct(3_000, preferred).also { sense.silent = false }
        } catch (error: LinkException) {
            sense.silent = error.failure.retryable || error.failure == Failure.Forgotten
            if (signs || again || error.failure != Failure.Forgotten) throw error
            again = true
            delay(600)
        }
    }
}
