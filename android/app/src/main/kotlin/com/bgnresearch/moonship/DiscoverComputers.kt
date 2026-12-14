package com.bgnresearch.moonship

import android.content.Context
import android.net.Uri
import android.net.nsd.NsdManager
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.ComputerDirectory
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.TailComputer
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal enum class DiscoveryMode { Local, Tailscale }

/** Bound both outstanding pings and allocated workers on large tailnets. */
internal suspend fun <T> checkDirectoryTargets(items: List<T>, check: suspend (T) -> Unit) = coroutineScope {
    val next = AtomicInteger()
    repeat(minOf(3, items.size)) {
        launch {
            while (true) {
                ensureActive()
                val index = next.getAndIncrement()
                if (index >= items.size) break
                check(items[index])
            }
        }
    }
}

internal class DirectoryOrigin(
    val host: Computer, private val token: Long, private val direct: Direct? = null, private val ssh: SSH? = null,
) {
    val valid get() = host.canReadServices && host.connectionId == token &&
        if (direct != null) host.allows(direct) else host.link?.login?.ssh === ssh && ssh?.active == true
    val transport get() = if (direct != null) "Direct" else "SSH"
}

private suspend fun Computer.directory(): Pair<DirectoryOrigin, List<TailComputer>> {
    if (!canReadServices) throw LinkException(Failure.Offline)
    val token = connectionId
    val ssh = link?.login?.ssh?.takeIf { it.active }
    if (ssh != null) return DirectoryOrigin(this, token, ssh = ssh) to ComputerDirectory.through(ssh)
    val result = readPaired { ComputerDirectory.through(it) }
    return DirectoryOrigin(this, token, direct = result.path) to result.value
}

internal class Confirmation(val host: Computer, val transport: String, val latency: Double? = null)

internal class DiscoveryPage(val fleet: Fleet) : TaskPanel(), PrivatePanel {
    var mode by mutableStateOf(DiscoveryMode.Local)
        private set
    var nearby by mutableStateOf<Nearby?>(null)
        private set
    var origin by mutableStateOf<DirectoryOrigin?>(null)
        private set
    var rows by mutableStateOf<List<TailComputer>?>(null)
        private set
    var query by mutableStateOf("")
    var onlyVerified by mutableStateOf(false)
    var choice by mutableStateOf<AddressHint?>(null)
    var computer by mutableStateOf<TailComputer?>(null)
    private var generation = 0L
    private val checks = mutableStateMapOf<Computer, Proof>()
    private class Proof(val path: Direct, val row: TailComputer, val latency: Double)

    val active get() = fleet.panel === this && !fleet.locked
    val authorized get() = active && origin?.valid != false
    val sources get() = fleet.saved.filter { it.canReadServices }

    fun selectMode(new: DiscoveryMode) {
        if (!active || new == mode) return
        hide()
        mode = new
    }

    fun startLocal() {
        if (!active || mode != DiscoveryMode.Local) return
        hide()
        val manager = fleet.app.getSystemService(NsdManager::class.java)
        if (manager == null) {
            problem = R.string.discover_local_failed
            return
        }
        val epoch = generation
        val monitor = Nearby(manager) { selected ->
            if (epoch == generation && active) choice = selected
        }
        nearby = monitor
        monitor.start()
    }

    fun load(source: Computer) {
        if (!active || busy || mode != DiscoveryMode.Tailscale) return
        if (source !in sources) { problem = R.string.discover_source_changed; return }
        hide()
        val epoch = generation
        run(onError = { if (epoch == generation) problem = R.string.discover_tail_failed }) {
            val (from, peers) = source.directory()
            if (epoch != generation || !active) return@run
            if (!from.valid || source !in sources) {
                problem = R.string.discover_source_changed
                return@run
            }
            origin = from
            rows = peers
            checkKnown(peers, from, epoch)
        }
    }

    fun readFile(context: Context, uri: Uri) {
        if (!active || busy || mode != DiscoveryMode.Tailscale) return
        hide()
        val epoch = generation
        run(onError = { if (epoch == generation) problem = R.string.discover_file_failed }) {
            val input = context.document(uri, ComputerDirectory.MAXIMUM)
            val peers = try {
                withContext(Dispatchers.Default) { ComputerDirectory.parse(input) }
            } finally { input.fill(0) }
            // The offline branch has no route, verification or network call.
            if (epoch == generation && active) rows = peers
        }
    }

    /** Only pre-existing mutual TLS destinations can be checked. A report
     * never supplies a network target or expands the set of trusted routes. */
    private suspend fun checkKnown(peers: List<TailComputer>, from: DirectoryOrigin, epoch: Long) {
        val work = mutableListOf<Triple<Computer, Direct, TailComputer>>()
        for (host in sources) {
            if (host === from.host) continue
            for (path in host.pairedPaths) {
                val row = peers.firstOrNull { !it.source && it.matches(path.host) } ?: continue
                if (confirm(row) == null) work.add(Triple(host, path, row))
                break
            }
        }
        checkDirectoryTargets(work) { (host, path, row) ->
            if (!authorized || epoch != generation || origin !== from ||
                host !in sources || !host.allows(path)
            ) return@checkDirectoryTargets
            try {
                val latency = path.ping()
                if (authorized && epoch == generation && host in sources && host.allows(path))
                    checks[host] = Proof(path, row, latency)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // No claim when the saved pairing cannot be verified.
            }
        }
    }

    fun confirm(row: TailComputer): Confirmation? {
        val from = origin ?: return null
        if (!from.valid) return null
        if (row.source) return Confirmation(from.host, from.transport)
        for (host in sources) {
            val live = host.link
            if (host.interactive && live != null && row.matches(live.host))
                return Confirmation(host, if (live.direct == null) "SSH" else "Direct")
            val proof = checks[host]
            if (proof != null && proof.row === row && host.allows(proof.path))
                return Confirmation(host, "Direct", proof.latency)
        }
        return null
    }

    fun choose(row: TailComputer) {
        if (!authorized || rows?.contains(row) != true) return
        computer = row
        choice = AddressHint(row.name, row.address, 22, null)
    }

    fun openKnown(reviewed: Computer) {
        val selected = computer ?: return
        if (!authorized || confirm(selected)?.host !== reviewed || reviewed !in sources) return
        fleet.connect(reviewed)
    }

    fun fill(hint: AddressHint) {
        if (!authorized || choice !== hint) return
        val panel = Address(initialHost = hint.address, initialPort = hint.port).apply {
            name = hint.name.takeIf { it.toByteArray().size <= 128 } ?: hint.address
            mode = if (hint.shell) Mode.Shell else Mode.Moonship
        }
        fleet.open(panel)
    }

    fun leaveChoice() {
        choice = null
        computer = null
    }

    override fun hide() {
        generation++
        cancelTask()
        nearby?.close()
        nearby = null
        rows = null
        origin = null
        onlyVerified = false
        checks.clear()
        problem = null
        query = ""
        leaveChoice()
    }

    override fun close() {
        hide()
        super.close()
    }
}
