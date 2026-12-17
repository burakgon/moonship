package com.bgnresearch.moonship

import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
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
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.UUID
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** One chat of a computer, as the phone holds it: its [ChatLine] over the
 * computer's current Bridge, and what is drawn. It outlives a Bridge: on the
 * next one it says hello with what it holds and hears only what changed. */
internal class ChatRoom(val host: Computer, val terminal: Int, val chat: String,
    /** The conversation goes on in its Terminal's own program: this shows it, and what is written is typed there. */
    val follows: Boolean = false) {
    /** How this phone signs its answers. */
    val by: String = deviceName(host.app)
    val line = ChatLine(terminal, "android ${BuildConfig.VERSION_NAME}", by, meant = chat.takeIf { follows })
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
    /** The pictures of the conversation, as far as they are on this phone. */
    val shelf = ChatShelf(host.scope, ChatShelf.root(host.app),
        { file, picture -> Darkroom.tile(file, picture, host.app.resources.displayMetrics.density) }) { picture, from ->
        val part = line.ask(JSONObject().put("do", "picture").put("id", picture.item).put("n", picture.n).put("from", from))
        ChatShelf.Part(android.util.Base64.decode(part.getString("data"), android.util.Base64.DEFAULT), part.optInt("bytes"), part.optString("type"))
    }
    /** The one that was pressed, while it is looked at. */
    var looking by mutableStateOf<ChatPicture?>(null)
    /** When each step was first seen doing something, for its running time. */
    private val seen = HashMap<String, Long>()
    private var bridge: Bridge? = null
    /** The conversation that went on in the Terminal ended. */
    val over get() = follows && (refused != null || state?.phase == "ended")
    /** Whether something can be written to the agent here: to one in its Terminal only where its computer types it there. */
    val writes get() = !follows || state?.can?.contains("queue") == true

    // Writing (CONTRACT §5, the composer).
    private val keep = ChatKeep(host.app, host.id, chat)
    /** What is being written, kept with the tab also when the app ends. */
    var draft by mutableStateOf(keep.draft)
        private set
    /** Files chosen for the next message. */
    val files = mutableStateListOf<ChatFile>()
    /** Messages said and not yet taken by the chat. */
    val outbox = mutableStateListOf<Outgoing>().apply { addAll(keep.outbox) }
    /** Why an outgoing message was refused, in the chat's words. */
    val refusals = mutableStateMapOf<String, String>()
    /** A waiting message being edited, by its item id. */
    var editing by mutableStateOf<String?>(null)
    private val delivering = HashMap<String, Job>()

    fun write(text: String) {
        draft = text
        keep.draft = text
    }

    /** Says the draft and the chosen files: now (read at the agent's next step) or after, in the queue. */
    fun send(now: Boolean) {
        val text = draft.trim()
        if (text.isEmpty() && files.isEmpty()) return
        val editingId = editing
        if (editingId != null) {
            editing = null
            write("")
            host.scope.launch { try { line.edit(editingId, text) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
            return
        }
        // Said now over an approval, it is "don't, do this instead"; put in the queue, it waits like any other.
        val card = asking
        // The trust question (its own `"trust":true`) takes no words: they wait for their turn.
        if (now && card != null && !card.json.optBoolean("trust") && card.json.optString("of") == "allow" && files.isEmpty()) {
            val no = card.json.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }
                ?.firstOrNull { it.optBoolean("no") }
            if (no != null) {
                answer(card, no.optString("id"), text)
                return
            }
        }
        val outgoing = Outgoing(UUID.randomUUID().toString(), text, files.toList(), now)
        files.clear()
        write("")
        outbox.add(outgoing)
        keep.outbox = outbox.toList()
        deliver(outgoing)
    }

    /** Goes once: its files first, each part with a key of its own, then the message with its key. */
    private fun deliver(outgoing: Outgoing) {
        if (delivering[outgoing.key]?.isActive == true) return
        refusals.remove(outgoing.key)
        delivering[outgoing.key] = host.scope.launch {
            try {
                val ids = outgoing.files.mapIndexed { index, file -> upload(outgoing.key + "-f" + index, file) }
                line.send(outgoing.text, ids, outgoing.now, key = outgoing.key)
                done(outgoing)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refusal: ChatRefusal) {
                refusals[outgoing.key] = refusal.words
            } catch (_: Exception) {
                refusals[outgoing.key] = host.app.getString(R.string.chat_not_sent)
            } finally {
                delivering.remove(outgoing.key)
            }
        }
    }

    private suspend fun upload(key: String, file: ChatFile): String {
        val id = line.ask(JSONObject().put("key", key).put("do", "file").put("name", file.name).put("type", file.type)
            .put("bytes", file.size)).getString("file")
        val buffer = ByteArray(1 shl 20)
        var part = 0
        withContext(Dispatchers.IO) { file.file.inputStream() }.use { input ->
            while (true) {
                val n = withContext(Dispatchers.IO) {
                    var got = 0
                    while (got < buffer.size) {
                        val r = input.read(buffer, got, buffer.size - got)
                        if (r < 0) break
                        got += r
                    }
                    got
                }
                if (n <= 0) break
                val data = android.util.Base64.encodeToString(buffer, 0, n, android.util.Base64.NO_WRAP)
                line.ask(JSONObject().put("key", "$key-p$part").put("do", "part").put("file", id).put("data", data))
                part++
            }
        }
        return id
    }

    private fun done(outgoing: Outgoing) {
        outbox.removeAll { it.key == outgoing.key }
        keep.outbox = outbox.toList()
        for (file in outgoing.files) file.file.delete()
    }

    /** A refused message is said again by the person, or let go. */
    fun retry(outgoing: Outgoing) = deliver(outgoing)

    fun forget(outgoing: Outgoing) {
        delivering.remove(outgoing.key)?.cancel()
        refusals.remove(outgoing.key)
        done(outgoing)
    }

    /** Why an answer did not go, in the chat's words, by the card that still waits for one. */
    val notTaken = mutableStateMapOf<String, String>()
    /** Who was first, by a card that was answered meanwhile. */
    val answeredFirst = mutableStateMapOf<String, String>()

    private fun refuse(card: ChatItem, words: String) {
        val open = line.items.firstOrNull { it.id == card.id }?.state == "open"
        (if (open) notTaken else answeredFirst)[card.id] = words
    }

    fun answer(card: ChatItem, choice: String, words: String?) {
        notTaken.remove(card.id)
        if (words != null) write("")
        // Words that did not go are where they were written.
        fun back() { if (words != null && draft.isBlank()) write(words) }
        host.scope.launch {
            try { line.answer(card.id, choice, words) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { refuse(card, refusal.words); back() }
            catch (_: Exception) { back() }
        }
    }

    fun answer(card: ChatItem, answers: Map<String, List<String>>) {
        notTaken.remove(card.id)
        host.scope.launch {
            try { line.answer(card.id, answers) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { refuse(card, refusal.words) }
            catch (_: Exception) {}
        }
    }

    /** What the agent said to an action of one of its notes, by the note's id. */
    val actProblem = mutableStateMapOf<String, String>()

    fun act(item: ChatItem, action: String) {
        // Signing in is done in the agent's own program, in the Terminal.
        if (action == "signin" || action == TERMINAL) return showTerminal()
        actProblem.remove(item.id)
        host.scope.launch {
            try { line.act(item.id, action) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { actProblem[item.id] = refused.words }
            catch (_: Exception) {}
        }
    }

    /** The agent's own program, in the Terminal: one that goes on there only comes into view. */
    fun showTerminal() {
        if (follows) host.sessions[terminal]?.let { host.showTalk(it, asChat = false) } else changeForm("terminal")
    }

    /** A form change that would stop what runs, waiting for the person's word. */
    var formQuestion by mutableStateOf<String?>(null)
    /** Stopping what runs on the way to the other form. */
    var formStopping by mutableStateOf(false)
    /** Why the program would not change its form, in its words. */
    var formProblem by mutableStateOf<String?>(null)

    /** Whether its turn goes on through a change of form: its agent's own program joins the conversation where it
     * is, as Codex's does. */
    val keepsItsTurn: Boolean get() = state?.can?.contains("terminal") == true

    /** Only while nothing runs, unless it goes on through it; otherwise what would be stopped is said first. */
    fun changeForm(form: String) {
        formProblem = null
        if (state?.working == true && !keepsItsTurn) formQuestion = form else form(form)
    }

    /** Chat or terminal: the same conversation, the other way. The program changes it only while nothing runs,
     * so what runs is stopped first, once the person said so; one whose turn goes on through it changes at once. */
    fun form(form: String) {
        host.scope.launch {
            try {
                if (state?.working == true && !keepsItsTurn) {
                    formStopping = true
                    line.stop(state?.can?.contains("hard") == true)
                    withTimeoutOrNull(20_000) { snapshotFlow { state?.working == true }.first { !it } }
                }
                line.control("form", form)
                formQuestion = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ChatRefusal) {
                formProblem = refused.words
            } catch (_: Exception) {
                formQuestion = null
            } finally {
                formStopping = false
            }
        }
    }

    /** Lines of an asked command out of sight, and how to bring its end into view (the approval card sets both). */
    var hiddenLines by mutableIntStateOf(0)
    var codeBoxCut by mutableStateOf(false)
    var showAskEnd: (() -> Unit)? = null

    /** The oldest card that waits for an answer. */
    val asking: ChatItem? get() = state?.asks?.firstNotNullOfOrNull { id -> items.firstOrNull { it.id == id && it.state == "open" } }

    fun stop() {
        val hard = state?.can?.contains("hard") == true
        host.scope.launch { try { line.stop(hard) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun drop(id: String) {
        host.scope.launch { try { line.drop(id) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun go() {
        host.scope.launch { try { line.go() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun option(id: String, value: String) {
        host.scope.launch { try { line.option(id, value) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    /** The agent's commands for "/", asked once a connection. */
    var commands by mutableStateOf<List<JSONObject>?>(null)
        private set

    fun readCommands() {
        if (commands != null || !ready) return
        host.scope.launch {
            commands = try { line.commands() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { emptyList() }
        }
    }

    /** The files of the workspace for "@", read once. */
    var paths by mutableStateOf<List<String>?>(null)
        private set

    fun readPaths(session: Session) {
        if (paths != null) return
        val greeting = host.profile.greeting
        // The chat's own folder, as its hello says; the Terminal's otherwise.
        val folder = hello?.folder?.ifEmpty { null } ?: session.facts.folder.ifEmpty { null }
            ?: host.projects.listing.workspace(session.id)?.folder.orEmpty()
        if (folder.isEmpty() || greeting == null) return
        paths = emptyList()
        host.scope.launch {
            paths = try {
                com.bgnresearch.moonship.bridge.Project(session.id, folder) { host.request(it) }.documents(greeting).catalog().paths
            } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { null }
        }
    }

    init {
        for (outgoing in outbox) deliver(outgoing)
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
        // The ids of another conversation may be those of this one.
        if (hello != null && line.hello?.chat != hello?.chat) shelf.clear()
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

    /** Items asked for whole and given: what is still `cut` then was cut at 4 MB. */
    val fetched = mutableStateMapOf<String, Boolean>()

    /** The item whole: a long output or diff, or an approval past 64 KB. */
    fun whole(id: String) {
        host.scope.launch {
            try { line.whole(id); fetched[id] = true } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    companion object {
        /** The action of a card or a note that leads to the agent's own program. */
        const val TERMINAL = "terminal"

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
    /** A finished turn, folded with the pictures of its work or open. */
    data class Fold(val turn: ChatItem, val open: Boolean, val pictures: List<ChatPicture>) : ChatRow { override val key get() = "f" + turn.id }
    /** Under a finished turn: the files it changed, and the button that copies its last words. */
    data class Foot(val turn: ChatItem, val words: ChatItem?) : ChatRow { override val key get() = "c" + turn.id }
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
internal fun chatRows(all: List<ChatItem>, opened: Map<String, Boolean>, working: Boolean): List<ChatRow> {
    // The step an open approval is for stays out of the feed until it is answered.
    val asked = all.mapNotNullTo(HashSet()) { item ->
        item.json.optString("step").takeIf { item.kind == "ask" && item.state == "open" && it.isNotEmpty() }
    }
    val items = if (asked.isEmpty()) all else all.filterNot { it.kind == "step" && it.id in asked }
    val turns = items.filter { it.kind == "turn" }.associateBy { it.id }
    val inside = inside(items)
    val members = items.filter { it.id in inside || (it.turn != null && it.kind != "user") }.groupBy { inside[it.id] ?: it.turn!! }
    val agents = items.filter { it.within != null }.groupBy { it.within!! }
    val rows = ArrayList<ChatRow>()
    val lastTurn = turns.values.lastOrNull()?.id
    for (item in items) {
        if (item.within != null) continue
        when (item.kind) {
            "user" -> if (item.id !in inside) row(item, 0, agents, opened)?.let(rows::add)
            "turn" -> {
                val own = members[item.id].orEmpty().filter { it.within == null }
                val finished = item.json.has("end") || (item.json.has("ms") && !(working && item.id == lastTurn))
                if (finished) {
                    val open = opened[item.id] == true
                    // One that did nothing but answer has no line of its own.
                    val plain = item.json.optString("end") == "done" && own.all { it.kind == "text" || it.kind == "user" || quick(it) || decided(it) }
                    if (!plain || open) rows.add(ChatRow.Fold(item, open,
                        if (open) emptyList() else members[item.id].orEmpty().filter { it.kind == "step" }.flatMap(ChatPicture::of)))
                    val last = own.lastOrNull { it.kind == "text" && it.text.isNotBlank() }
                    if (open) addAll(rows, own, agents, opened, running = false)
                    else {
                        // Folded: what the person said and decided, its notes and its last words stay, and a failure of the turn itself.
                        for (member in own) if (member === last || member.kind == "user" || decided(member)) row(member, 0, agents, opened)?.let(rows::add)
                        for (member in own) if (member.kind == "note") rows.add(ChatRow.Note(member))
                        // What the turn left running in the background is in sight until it ends.
                        for (member in own) if (member.kind == "step" && member.state == "doing") add(rows, member, 0, agents, opened)
                    }
                    if (item.json.optString("end") in setOf("failed", "unknown")) rows.add(ChatRow.Lost(item))
                    // Alone, the button stands right under the words it copies, or nowhere.
                    val under = last != null && (rows.lastOrNull() as? ChatRow.Words)?.item === last
                    if (item.json.optInt("files") > 0 || under) rows.add(ChatRow.Foot(item, last))
                } else addAll(rows, own, agents, opened, running = true)
            }
            else -> if (item.turn == null || turns[item.turn] == null) row(item, 0, agents, opened)?.let(rows::add)
        }
    }
    return rows
}

/** Questions the person answered: what they decided stays in sight, and is no work of the turn. */
internal fun decided(item: ChatItem) = item.kind == "ask" && item.state == "answered" && item.json.optString("of") == "choose" &&
    item.json.optJSONObject("answer")?.has("answers") == true

/** A question that was answered, and its answer: none where it was passed over, or while only its Terminal knows it. */
internal data class Decision(val question: String, val answer: String?)

internal fun decisions(item: ChatItem): List<Decision> {
    val given = item.json.optJSONObject("answer")?.optJSONObject("answers")
    return item.objects("questions").map { question ->
        val chosen = given?.optJSONArray(question.optString("id"))?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
        val choices = question.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
        val names = chosen.map { id -> choices.firstOrNull { it.optString("id") == id }?.optString("name") ?: id }
        Decision(visible(question.optString("title"), breaks = false), names.joinToString(", ").ifEmpty { null }?.let { visible(it, breaks = false) })
    }
}

/** Which of several questions a card shows: of its own, or of those asked one card at a time. */
internal fun place(item: ChatItem, at: Int): Pair<Int, Int>? {
    val own = item.objects("questions").size
    if (own != 1) return (at + 1 to own).takeIf { own > 1 }
    return (item.json.optInt("number") to item.json.optInt("count")).takeIf { it.first > 0 && it.second > 1 }
}

/** A finished thought of under five seconds: no work of its own. */
private fun quick(item: ChatItem) = item.kind == "thought" && !item.open && item.json.optLong("ms", 0) < 5_000

/** The messages said while a turn went on, by it: each lies where it was said, and what the agent did then comes after it. */
private fun inside(items: List<ChatItem>): Map<String, String> {
    val ends = HashMap<String, Int>()
    for ((at, item) in items.withIndex()) if (item.kind != "user" && item.within == null) item.turn?.let { ends[it] = at }
    val inside = HashMap<String, String>()
    var turn: String? = null
    for ((at, item) in items.withIndex()) {
        if (item.kind == "turn") turn = item.id
        else if (item.kind == "user") turn?.let { if ((ends[it] ?: -1) > at) inside[item.id] = it }
    }
    return inside
}

private fun row(item: ChatItem, depth: Int, agents: Map<String, List<ChatItem>>, opened: Map<String, Boolean>): ChatRow? = when (item.kind) {
    "user" -> if (item.state == "waiting") null else ChatRow.Said(item)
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
            // While a turn runs, a finished thought of under five seconds is no line of its own.
            val run = own.subList(i, j).filterNot(::quick)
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
    if (item.kind != "step") return
    val inside = agents[item.id].orEmpty()
    // A sub-agent's own steps, under it while it is open; the last of them while it works, so that one sees that it does.
    if (opened[item.id] == true) for (inner in inside) add(rows, inner, depth + 1, agents, opened)
    else if (item.state == "doing") inside.lastOrNull { it.kind == "step" }?.let { add(rows, it, depth + 1, agents, opened) }
}
