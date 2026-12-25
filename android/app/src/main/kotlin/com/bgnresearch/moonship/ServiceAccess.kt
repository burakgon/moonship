package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.DevelopmentServer
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.ForwardRoute
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Through
import com.bgnresearch.moonship.bridge.developmentServers
import java.io.Closeable

/** Browsing independent Direct services never opens SSH or starts a shell. */
internal val Computer.pairedPaths: List<Direct>
    get() {
        val ticket = profile.access?.ticket ?: return emptyList()
        if (background || !ticket.valid) return emptyList()
        return profile.directAddresses.take(2).map { Direct(it, ticket) }
    }

internal val Computer.canReadServices get() = !background &&
    (interactive && (link?.login?.ssh?.active == true || link?.direct != null || link?.through != null) ||
        phase == Phase.Idle && pairedPaths.isNotEmpty())

internal val Computer.canReadVideo get() = canReadServices && pairedPaths.isNotEmpty()

internal fun Computer.allows(path: Direct) =
    pairedPaths.any { it.host == path.host && it.ticket === path.ticket }

internal class ServiceSnapshot<T>(val value: T, val path: Direct) : Closeable {
    override fun close() {}
}

/** Race only read-only queries to already paired routes. A service result
 * cannot authorize writes on another destination or account. */
internal suspend fun <T> Computer.readPaired(block: suspend (Direct) -> T): ServiceSnapshot<T> {
    if (!canReadServices) throw LinkException(Failure.Offline)
    val choices = link?.direct?.let(::listOf) ?: pairedPaths
    val stamp = connectionId
    val result = firstRoute(choices.map { it.host }) { address ->
        val route = choices.first { it.host == address }
        ServiceSnapshot(block(route), route)
    }
    if (!canReadServices || stamp != connectionId || !allows(result.path)) throw LinkException(Failure.Offline)
    return result
}

/** What was found on a computer: with its certificate for this phone on [path], [through] another computer, or where it is signed in. */
internal class ServerInventory(
    val host: Computer, val link: Long, val values: List<DevelopmentServer>, val path: Direct?, val through: Through? = null,
) {
    val valid get() = host.canReadServices && host.connectionId == link && when {
        path != null -> host.allows(path)
        through != null -> host.link?.through === through
        else -> host.link?.login?.ssh?.active == true
    }
}

internal suspend fun Computer.inventory(): ServerInventory {
    if (!canReadServices) throw LinkException(Failure.Offline)
    val token = connectionId
    val active = link?.login?.ssh?.takeIf { it.active }
    val over = link?.through
    val report = when {
        over != null -> ServerInventory(this, token, over.servers(), null, over)
        active != null -> ServerInventory(this, token, active.developmentServers(), null)
        else -> readPaired { it.developmentServers() }.let { ServerInventory(this, token, it.value, it.path) }
    }
    if (!report.valid) throw LinkException(Failure.Offline)
    return report
}

/** The way to a port of this computer as it is reached now, where that names no program: over another computer, or where it is signed in. */
internal suspend fun Computer.portRoute(port: Int, ipv6: Boolean): ForwardRoute =
    link?.through?.let { ForwardRoute.through(it, port, ipv6, profile.installation) } ?: ForwardRoute.ssh(service(), port, ipv6, profile.installation)

internal data class ServerChoice(val source: ServerInventory, val service: DevelopmentServer, val tls: Boolean) {
    val valid get() = source.valid && service in source.values
    val url get() = (if (tls) "https://" else "http://") + service.address
}
