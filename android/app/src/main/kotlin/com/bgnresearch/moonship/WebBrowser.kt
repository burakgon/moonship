package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.*
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONArray

internal class WebPort(val link: PortForward, private val host: Computer, val preview: Boolean) : Closeable {
    private val account = host.accountKey
    private val keeper = host.profile.keeper
    var usable by mutableStateOf(true)
        private set
    val active get() = usable && link.active
    val direct get() = link.server != null
    val local get() = link.localPort
    val remote get() = link.remotePort
    val label get() = "${if (link.ipv6) "[::1]" else "localhost"}:$remote"

    fun pause() {
        link.pause()
        usable = false
    }

    suspend fun resume() {
        if (active || link.closed || !host.interactive) return
        val stamp = host.connectionId
        if (host.accountKey != account || host.profile.keeper != keeper) throw LinkException(Failure.Identity)
        val app = link.server
        val path = if (app != null) {
            val snapshot = host.readPaired { it.developmentServers() }
            if (app !in snapshot.value) throw LinkException(Failure.Conflict)
            ForwardRoute.direct(snapshot.path, app)
        } else ForwardRoute.ssh(host.service(), remote, link.ipv6)
        if (stamp != host.connectionId || !host.interactive) return
        link.resume(path)
        usable = true
    }

    override fun close() {
        usable = false
        link.close()
    }
}

/** A request holds the original destination and options. Browser history
 * and device-only listener URLs never become part of saved tab groups. */
internal class WebVisit(
    val host: Computer, val pages: List<SavedPage>, val selected: Int = 0,
    val replace: WebTab? = null, val choice: ServerChoice? = null,
) {
    val sites = pages.map { it.checked() }
    val origin = host.connectionId
    private val account = host.accountKey
    private val keeper = host.profile.keeper
    val valid get() = origin == host.connectionId && !host.background && host.accountKey == account &&
        host.profile.keeper == keeper && (choice == null || choice.valid && choice.source.host === host) &&
        (sites.none { it.local } || host.interactive || choice?.source?.path != null && host.phase == Phase.Idle)

    init {
        require(sites.size in 1..24 && selected in sites.indices)
        require(choice == null || sites.single().url == choice.url)
        require(replace == null || sites.size == 1)
    }
}

internal class WebBrowser(val host: Computer, val privateSession: Boolean = false) : Closeable {
    val tabs = mutableStateListOf<WebTab>()
    // Keep at most one full-resolution local capture per computer.
    var markup by mutableStateOf<Pair<String, MarkupDraft>?>(null)
    var movie by mutableStateOf<Pair<String, PageClip>?>(null)
        private set

    fun recording(id: String, clip: PageClip?) {
        movie?.second?.close()
        movie = clip?.let { id to it }
    }
    val ports = mutableStateListOf<WebPort>()
    val closed = mutableStateListOf<SavedPage>()
    val recent = mutableStateListOf<WebAddress>()
    val saved get() = host.profile.web.filter { it.owner == host.accountKey }
    var selected by mutableStateOf<WebTab?>(null)
        private set
    var newLink by mutableStateOf<WebAddress?>(null)
    private var restoring: Job? = null
    var activation by mutableIntStateOf(0)
        private set

    fun remember(address: WebAddress) {
        if (privateSession) return
        recent.removeAll { it.url == address.url }
        recent.add(0, address)
        if (recent.size > 24) recent.removeAt(recent.lastIndex)
    }

    fun choose(tab: WebTab) {
        if (tab !in tabs || selected === tab) return
        selected?.pause()
        selected = tab
    }

    fun move(tab: WebTab, offset: Int) {
        val i = tabs.indexOf(tab)
        if (i >= 0 && i + offset in tabs.indices) tabs.add(i + offset, tabs.removeAt(i))
    }

    private fun retire(tab: WebTab) {
        if (markup?.first == tab.id) markup = null
        if (movie?.first == tab.id) recording(tab.id, null)
        if (!privateSession) {
            closed.add(0, tab.saved(true))
            if (closed.size > 24) closed.removeAt(closed.lastIndex)
        }
        tab.port?.let { ports.remove(it) }
        tab.close()
    }

    fun remove(tab: WebTab) {
        val i = tabs.indexOf(tab)
        if (i !in tabs.indices) return
        tabs.removeAt(i)
        if (selected === tab) selected = tabs.getOrNull(minOf(i, tabs.lastIndex))
        retire(tab)
    }

    fun closePort(port: WebPort) {
        if (port !in ports) return
        val tab = tabs.firstOrNull { it.port === port }
        if (tab != null) remove(tab)
        else {
            ports.remove(port)
            port.close()
        }
    }

    fun save(name: String, onlyTab: Boolean, parameters: Boolean): Boolean {
        val tab = selected ?: return false
        if (privateSession || tab !in tabs) return false
        val entries = if (onlyTab) listOf(tab) else tabs.toList()
        val title = name.trim()
        if (title.isBlank() || title.length > 64 || title.any(Char::isISOControl)) return false
        val group = SavedTabs(host.accountKey, title, entries.map { it.saved(parameters) }, entries.indexOf(tab), onlyTab)
        group.checked()
        val old = saved.filterNot { onlyTab && it.bookmark && it.pages.single().url == group.pages.single().url }
        if (old.count { it.bookmark == onlyTab } >= if (onlyTab) 100 else 24) return false
        val next = listOf(group) + old
        if (JSONArray(next.map { it.storage() }).toString().toByteArray().size > 512 * 1024) return false
        host.change(host.profile.copy(web = next))
        return true
    }

    fun forget(group: SavedTabs) {
        if (group in saved) host.change(host.profile.copy(web = saved - group))
    }

    private fun track(port: WebPort) {
        ports.add(port)
        host.scope.launch {
            port.link.awaitClosed()
            if (port in ports) {
                port.close()
                ports.remove(port)
                tabs.firstOrNull { it.port === port }?.expire()
            }
        }
    }

    suspend fun forward(remote: Int, local: Int, ipv6: Boolean, keep: Boolean) {
        if (privateSession || !host.interactive || host.profile.route == Route.Direct) throw LinkException(Failure.Offline)
        val stamp = host.connectionId
        val route = ForwardRoute.ssh(host.service(), remote, ipv6)
        val link = PortForward.start(route, local, recoverable = keep)
        if (!host.interactive || stamp != host.connectionId || host.profile.route == Route.Direct) {
            link.close()
            throw LinkException(Failure.Offline)
        }
        track(WebPort(link, host, preview = false))
    }

    suspend fun open(visit: WebVisit) {
        val replacing = visit.replace
        fun checkRequest() {
            if (visit.host !== host || !visit.valid || replacing != null && replacing !in tabs) {
                throw LinkException(Failure.Conflict)
            }
            if (tabs.size + visit.sites.size > if (replacing == null) 24 else 25) throw LinkException(Failure.Overflow)
        }
        checkRequest()
        val prepared = mutableListOf<WebTab>()
        var inventory = visit.choice?.source
        try {
            for ((index, site) in visit.sites.withIndex()) {
                checkRequest()
                val port = if (site.local) {
                    val source = if (inventory != null || host.link?.login?.ssh?.active == true) inventory
                    else host.inventory().also { inventory = it }
                    val direct = source?.path
                    val route = if (direct != null) {
                        val app = source.values.firstOrNull { it.port == site.port && it.ipv6 == site.ipv6 }
                            ?: throw LinkException(Failure.NotFound)
                        if (!source.valid || visit.choice?.service?.let { it != app } == true) throw LinkException(Failure.Conflict)
                        ForwardRoute.direct(direct, app)
                    } else ForwardRoute.ssh(host.service(), site.port, site.ipv6)
                    WebPort(PortForward.start(route, recoverable = !privateSession, privateHttp = !site.tls), host, preview = true)
                } else {
                    if (!site.tls) throw LinkException(Failure.Denied)
                    null
                }
                try {
                    prepared += WebTab(this, site, port, visit.pages[index])
                } catch (error: Throwable) {
                    port?.close()
                    throw error
                }
            }
            checkRequest()
            if (prepared.any { it.port?.active == false }) throw LinkException(Failure.Offline)
            val insert = if (replacing == null) tabs.size else tabs.indexOf(replacing)
            if (replacing != null) remove(replacing)
            tabs.addAll(insert, prepared)
            prepared.forEach { tab -> tab.port?.let(::track) }
            choose(prepared[visit.selected])
            prepared.forEach { remember(it.address) }
            prepared.clear()
        } finally {
            prepared.forEach(WebTab::close)
        }
    }

    fun pause() {
        restoring?.cancel()
        tabs.toList().forEach(WebTab::pause)
        ports.toList().forEach(WebPort::pause)
    }

    fun resume() {
        activation++
        restoring?.cancel()
        if (!host.interactive || ports.none { !it.active && !it.link.closed }) return
        restoring = host.scope.launch {
            for (port in ports.toList()) {
                try {
                    port.resume()
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    port.close()
                }
            }
        }
    }

    fun clearDirect() {
        ports.filter { it.direct }.forEach(::closePort)
    }

    override fun close() {
        restoring?.cancel()
        val pages = tabs.toList()
        val active = ports.toList()
        markup = null
        movie?.second?.close()
        movie = null
        tabs.clear()
        ports.clear()
        closed.clear()
        recent.clear()
        selected = null
        newLink = null
        pages.forEach(WebTab::close)
        active.forEach(WebPort::close)
    }
}
