package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.McpAlong
import com.bgnresearch.moonship.bridge.McpBook
import com.bgnresearch.moonship.bridge.McpList
import com.bgnresearch.moonship.bridge.McpPlace
import com.bgnresearch.moonship.bridge.McpTaker
import com.bgnresearch.moonship.bridge.serverNames
import com.bgnresearch.moonship.bridge.sourcesOf
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** What goes on with a server on a computer. */
internal enum class McpDoes { Puts, Removes, Tries }

/** Why something was not done on a computer, and the one whose Moonship is to be updated for it, where that is why. */
internal data class McpRefusal(val words: Say, val update: String? = null)

/** What the person is asked before it is done. */
internal sealed interface McpAsk {
    /** [along] goes from [source] to the computers of [to]. */
    class Put(val source: Computer, val along: McpAlong, val to: List<Computer>) : McpAsk

    /** [last]: no other computer has it. */
    class Remove(val host: Computer, val name: String, val last: Boolean) : McpAsk
}

/** The MCP servers of every computer, and how one goes from a computer to others or is taken away. It is kept beside the page, so that what was begun goes on, and is told,
 * while that is closed. Nothing begins by itself, and what may be a key is never here: it passes inside [McpBook.put]. */
internal class FleetMcp(private val fleet: Fleet) {
    private val lists = mutableStateMapOf<String, McpList>()
    /** Why a computer did not tell its list when it was asked last. */
    private val failures = mutableStateMapOf<String, String>()
    /** The computers that give none of their servers to others, and on which connection they said so. */
    private val older = mutableStateMapOf<String, Long>()
    /** By computer and server, whose name is in small letters. */
    private val doing = mutableStateMapOf<Pair<String, String>, McpDoes>()
    private val refusals = mutableStateMapOf<Pair<String, String>, McpRefusal>()
    private val reads = HashMap<String, Job>()
    /** How often a change was answered: a list that was asked for before that is an old one. */
    private val changes = HashMap<String, Int>()

    /** What is asked now. */
    var asks by mutableStateOf<McpAsk?>(null)
        private set
    /** How often the page was left: who is no longer there is asked nothing. */
    private var left = 0

    // How things stand.

    private val hosts get() = fleet.saved.filter { it.profile.isBridge }

    /** What is known of [host]. [here] is whether it is there for the person, to whom a short break of the link is none. */
    fun place(host: Computer, here: Boolean = host.interactive) = McpPlace(host.id, host.projects.run { if (known) hasServers else if (legacy) false else null }, here, lists[host.id],
        host.id in failures, older[host.id] == host.connectionId)

    private val places get() = hosts.map { place(it) }

    fun failure(id: String) = failures[id]
    fun doing(id: String, name: String) = doing[id to name.lowercase()]
    fun refusal(id: String, name: String) = refusals[id to name.lowercase()]

    /** A computer that is connected has a list of them. */
    val offered: Boolean get() = places.any { it.here && it.able == true }

    /** So many servers there are on the computers that are connected; none before one of them told. */
    val count: Int? get() = places.let { all -> if (all.none { it.reads }) null else all.serverNames().size }

    // What is read.

    /** Reads the list of [host] anew. Two that ask side by side ask once. */
    suspend fun read(host: Computer) {
        if (!host.interactive || place(host).able != true) return
        reads[host.id]?.takeIf { it.isActive }?.let { return it.join() }
        val job = host.scope.launch {
            val change = changes[host.id]
            try {
                val list = book(host).list()
                failures -= host.id
                if (changes[host.id] == change) lists[host.id] = list
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // One that went meanwhile is away, and says so.
                if (host.interactive) failures[host.id] = host.wordsOf(error)
            }
        }
        reads[host.id] = job
        job.join()
    }

    /** It is read where nothing was yet: for what tells only how many there are. */
    suspend fun readOnce(host: Computer) { if (host.id !in lists) read(host) }

    private fun book(host: Computer) = McpBook { host.request(it) }

    private fun take(host: Computer, list: McpList) {
        changes[host.id] = (changes[host.id] ?: 0) + 1
        failures -= host.id
        lists[host.id] = list
    }

    // What a person does.

    /** The server called [name] is to be on these computers, too. What goes along with it is told first, and where there is anything to tell the person is asked. */
    fun put(name: String, to: List<Computer>) {
        val all = to.filter { doing(it.id, name) == null }
        val sources = places.sourcesOf(name).mapNotNull { fleet.lookup(it.id) }
        val first = sources.firstOrNull()
        if (first == null || all.isEmpty()) return
        val visit = left
        errand(first, name, all) {
            val found = McpBook.first(name, sources, ::book) { older[it.id] = it.connectionId }
            if (found == null) for (host in all) refuse(host, name, McpRefusal(Say.of(R.string.mcp_source_older, visibleText(first.profile.name)), first.id))
            else if (!found.second.asks) give(found.first, found.second, keys = false, all)
            else if (visit == left) asks = McpAsk.Put(found.first, found.second, all)
        }
    }

    /** The person said yes to it, with its [keys] or without them. */
    fun put(ask: McpAsk.Put, keys: Boolean) = errand(ask.source, ask.along.name, ask.to) { give(ask.source, ask.along, keys, ask.to) }

    private suspend fun give(source: Computer, along: McpAlong, keys: Boolean, to: List<Computer>) = try {
        book(source).put(along, keys, to.map { host ->
            object : McpTaker {
                override val book = book(host)
                override fun has(list: McpList) {
                    take(host, list)
                    if (doing(host.id, along.name) == McpDoes.Tries) doing -= host.id to along.name.lowercase()
                }
                override fun tries() { doing[host.id to along.name.lowercase()] = McpDoes.Tries }
                override fun fails(error: Exception) {
                    doing -= host.id to along.name.lowercase()
                    refuse(host, along.name, McpRefusal(Say.theirs(host.wordsOf(error))))
                }
            }
        })
    } catch (error: Exception) {
        // Its own list may be another by now.
        if (error !is CancellationException) source.scope.launch { read(source) }
        throw error
    }

    /** One that is asked about [to] leave [host]. */
    fun remove(host: Computer, name: String) {
        val others = places.filter { it.id != host.id }
        val there = lists[host.id]?.server(name)?.name ?: return
        // Of one that has told nothing yet it is not known.
        asks = McpAsk.Remove(host, there, last = others.all { it.able == false || it.list != null && it.list?.server(name) == null })
    }

    fun remove(ask: McpAsk.Remove) = errand(ask.host, ask.name, listOf(ask.host), McpDoes.Removes) {
        val list = book(ask.host).remove(ask.name)
        take(ask.host, list)
        // An agent keeps it in a list of its own, which could not be changed.
        if (ask.name in list.note) {
            if (places.sourcesOf(ask.name).isNotEmpty()) refuse(ask.host, ask.name, McpRefusal(Say.theirs(list.note)))
            else ListFoot.say(list.note, null, failed = true, ofList = false)
        }
    }

    /** Nothing is done about what was asked. */
    fun dismiss() { asks = null }

    /** The person leaves the page: what was refused was seen. */
    fun leave() {
        left++
        asks = null
        refusals.clear()
    }

    private fun refuse(host: Computer, name: String, why: McpRefusal) { refusals[host.id to name.lowercase()] = why }

    /** Does [what] about the server called [name] on the computers of [on], whose rows say so meanwhile. [asked] is the computer that is asked first: where it does not do it, each of them
     * says why. */
    private fun errand(asked: Computer, name: String, on: List<Computer>, does: McpDoes = McpDoes.Puts, what: suspend () -> Unit) {
        val keys = on.map { it.id to name.lowercase() }
        for (key in keys) {
            doing[key] = does
            refusals -= key
        }
        asked.scope.launch {
            try {
                what()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                for (host in on) refuse(host, name, McpRefusal(Say.theirs(asked.wordsOf(error))))
            } finally {
                for (key in keys) doing -= key
            }
        }
    }
}
