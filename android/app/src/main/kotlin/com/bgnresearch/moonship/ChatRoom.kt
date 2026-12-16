package com.bgnresearch.moonship

import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.ChatChange
import com.bgnresearch.moonship.bridge.ChatHello
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** One chat of a computer, as the phone holds it: its [ChatLine] over the
 * computer's current Bridge, and what is drawn. It outlives a Bridge: on the
 * next one it says hello with what it holds and hears only what changed. */
internal class ChatRoom(val host: Computer, val terminal: Int, val chat: String) {
    /** How this phone signs its answers. */
    val by: String = deviceName(host.app)
    val line = ChatLine(terminal, "android ${BuildConfig.VERSION_NAME}", by)
    var items by mutableStateOf<List<ChatItem>>(emptyList())
        private set
    var state by mutableStateOf<ChatState?>(null)
        private set
    var hello by mutableStateOf<ChatHello?>(null)
        private set
    var ready by mutableStateOf(false)
        private set
    var connected by mutableStateOf(false)
        private set
    /** The chat said why it can't be opened, in its words. */
    var refused by mutableStateOf<String?>(null)
        private set
    /** Older items may be asked for. */
    var more by mutableStateOf(true)
        private set
    var loadingOlder by mutableStateOf(false)
        private set
    /** Bumps on every change, for whoever follows the end. */
    var revision by mutableIntStateOf(0)
        private set
    /** Turns, steps and runs opened by a press. */
    val opened = mutableStateMapOf<String, Boolean>()
    /** When each step was first seen doing something, for its running time. */
    private val seen = HashMap<String, Long>()
    private var bridge: Bridge? = null

    init {
        line.onChange = ::changed
        line.onEnd = { error ->
            connected = false
            ready = false
            refused = line.refused
            ended(error)
        }
    }

    private fun changed(change: ChatChange) {
        items = line.items.toList()
        state = line.state
        hello = line.hello
        ready = line.ready
        if (change.reset) {
            opened.clear()
            more = true
        }
        val now = android.os.SystemClock.elapsedRealtime()
        for (id in change.items) if (line.item(id)?.state == "doing") seen.putIfAbsent(id, now)
        revision++
    }

    /** Milliseconds a step has been running, as far as this phone saw it. */
    fun running(id: String): Long? = seen[id]?.let { android.os.SystemClock.elapsedRealtime() - it }

    /** On the computer's current Bridge, if it is not already. */
    fun attach() {
        val current = host.bridge
        if (current == null || !current.active || !host.interactive) {
            if (connected) line.close()
            connected = false
            bridge = null
            return
        }
        if (current === bridge && line.connected) return
        bridge = current
        refused = null
        try {
            line.connect { opening, receive, end -> current.chat(terminal, opening, receive, end) }
            connected = true
        } catch (_: LinkException) {
            connected = false
        }
    }

    /** A chat that ended while its Bridge lives tries again, once a second, while it is drawn. */
    private fun ended(error: LinkException) {
        if (refused != null) return
        host.scope.launch {
            delay(1_000)
            if (!connected && host.bridge === bridge && bridge?.active == true && drawn > 0) {
                bridge = null
                attach()
            }
        }
    }

    /** How many screens draw this chat now. */
    var drawn = 0

    fun close() {
        line.close()
        connected = false
        bridge = null
    }

    fun older() {
        if (!more || loadingOlder || !ready) return
        loadingOlder = true
        host.scope.launch {
            try {
                more = line.older(60)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            } finally {
                loadingOlder = false
            }
        }
    }

    /** A message that may have arrived goes again only when the person says so, as a new message. */
    fun sendAgain(item: ChatItem) {
        val files = item.json.optJSONArray("files")
        host.scope.launch {
            try { line.send(item.text, emptyList(), now = state?.working != true) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    /** The item whole: a long output or diff. */
    fun whole(id: String) {
        host.scope.launch {
            try { line.whole(id) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    companion object {
        fun deviceName(app: android.content.Context): String =
            Settings.Global.getString(app.contentResolver, "device_name")?.takeIf { it.isNotBlank() } ?: Build.MODEL
    }
}

/** What is drawn, row by row, from a chat's items (CONTRACT §5). */
internal sealed interface ChatRow {
    val key: String

    data class Said(val item: ChatItem) : ChatRow { override val key get() = "u" + item.id }
    data class Words(val item: ChatItem) : ChatRow { override val key get() = "t" + item.id }
    data class Thought(val item: ChatItem, val depth: Int) : ChatRow { override val key get() = "h" + item.id }
    data class Step(val item: ChatItem, val depth: Int) : ChatRow { override val key get() = "s" + item.id }
    /** Steps in a row beyond the last three of a running turn. */
    data class Run(val id: String, val items: List<ChatItem>) : ChatRow { override val key get() = "r" + id }
    /** A finished turn, folded or open. */
    data class Fold(val turn: ChatItem, val open: Boolean) : ChatRow { override val key get() = "f" + turn.id }
    data class Files(val turn: ChatItem) : ChatRow { override val key get() = "c" + turn.id }
    data class Answered(val item: ChatItem) : ChatRow { override val key get() = "a" + item.id }
    data class Note(val item: ChatItem) : ChatRow { override val key get() = "n" + item.id }
    /** A turn that ended with a failure of its own. */
    data class Lost(val turn: ChatItem) : ChatRow { override val key get() = "l" + turn.id }
    data class Other(val item: ChatItem) : ChatRow { override val key get() = "o" + item.id }
}

/** The rows of [items] in their order. A finished turn folds to its time and
 * its last words, unless [opened]; a running one folds the steps in a row
 * beyond the last three. Open cards, waiting messages and the plan are not
 * rows: they stand over the composer. */
internal fun chatRows(items: List<ChatItem>, opened: Map<String, Boolean>, working: Boolean): List<ChatRow> {
    val turns = items.filter { it.kind == "turn" }.associateBy { it.id }
    val members = items.filter { it.turn != null && it.kind != "user" }.groupBy { it.turn!! }
    val agents = items.filter { it.within != null }.groupBy { it.within!! }
    val rows = ArrayList<ChatRow>()
    val lastTurn = turns.values.lastOrNull()?.id
    for (item in items) {
        if (item.within != null) continue
        when (item.kind) {
            "user" -> if (item.state != "waiting") rows.add(ChatRow.Said(item))
            "turn" -> {
                val own = members[item.id].orEmpty().filter { it.within == null }
                val finished = item.json.has("end") || (item.json.has("ms") && !(working && item.id == lastTurn))
                if (finished) {
                    val open = opened[item.id] == true
                    rows.add(ChatRow.Fold(item, open))
                    if (open) addAll(rows, own, agents, opened, running = false)
                    else {
                        // Folded: its notes and its last words stay, and a failure of the turn itself.
                        own.lastOrNull { it.kind == "text" && it.text.isNotBlank() }?.let { rows.add(ChatRow.Words(it)) }
                        for (member in own) if (member.kind == "note") rows.add(ChatRow.Note(member))
                    }
                    if (item.json.optString("end") in setOf("failed", "unknown")) rows.add(ChatRow.Lost(item))
                    if (item.json.optInt("files") > 0) rows.add(ChatRow.Files(item))
                } else addAll(rows, own, agents, opened, running = true)
            }
            else -> if (item.turn == null || turns[item.turn] == null) row(item, 0, agents, opened)?.let(rows::add)
        }
    }
    return rows
}

private fun row(item: ChatItem, depth: Int, agents: Map<String, List<ChatItem>>, opened: Map<String, Boolean>): ChatRow? = when (item.kind) {
    "text" -> ChatRow.Words(item)
    "thought" -> ChatRow.Thought(item, depth)
    "step" -> ChatRow.Step(item, depth)
    "ask" -> if (item.state == "open") null else ChatRow.Answered(item)
    "note" -> ChatRow.Note(item)
    "plan", "turn", "user" -> null
    else -> if (item.title.isNotBlank()) ChatRow.Other(item) else null
}

private fun addAll(
    rows: ArrayList<ChatRow>,
    own: List<ChatItem>,
    agents: Map<String, List<ChatItem>>,
    opened: Map<String, Boolean>,
    running: Boolean,
) {
    var i = 0
    while (i < own.size) {
        val item = own[i]
        if (running && (item.kind == "step" || item.kind == "thought")) {
            // A run of steps: beyond the last three, one line.
            var j = i
            while (j < own.size && (own[j].kind == "step" || own[j].kind == "thought")) j++
            val run = own.subList(i, j)
            val shown = if (run.size > 3 && opened["run" + run.first().id] != true) {
                rows.add(ChatRow.Run(run.first().id, run.dropLast(3)))
                run.takeLast(3)
            } else run
            for (step in shown) add(rows, step, 0, agents, opened)
            i = j
            continue
        }
        add(rows, item, 0, agents, opened)
        i++
    }
}

private fun add(rows: ArrayList<ChatRow>, item: ChatItem, depth: Int, agents: Map<String, List<ChatItem>>, opened: Map<String, Boolean>) {
    row(item, depth, agents, opened)?.let(rows::add)
    // A sub-agent's own steps, under it while it is open.
    if (item.kind == "step" && opened[item.id] == true) for (inner in agents[item.id].orEmpty()) add(rows, inner, depth + 1, agents, opened)
}
