package com.bgnresearch.moonship

import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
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
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import org.json.JSONObject
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** One chat of a computer, as the phone holds it: its [ChatLine] over the
 * computer's current Bridge, and what is drawn. It outlives a Bridge: on the
 * next one it says hello with what it holds and hears only what changed. */
internal class ChatRoom(val host: Computer, val terminal: Int, val chat: String,
    /** The conversation goes on in its Terminal's own program: this shows it, and what is written is typed there. */
    val follows: Boolean = false) {
    /** How this phone signs its answers. */
    val by: String = deviceName(host.app)
    /** The computer as it was started then: after another start the number of this Terminal is another's. */
    val keeper = host.profile.greeting
    val line = ChatLine(terminal, "android ${BuildConfig.VERSION_NAME}", by, meant = chat.takeIf { follows })
    var items by mutableStateOf<List<ChatItem>>(emptyList())
        private set

    /** Turn [turn] as Changes opens on it (0.29): its checkpoints' trees as it began (its base where one is told) and as it
     * ended, and which turn of the chat it is, from one; none where its checkpoints did not keep both ends. */
    fun turnOf(turn: ChatItem, files: String): ChatTurn? {
        val checkpoint = turn.json.optJSONObject("checkpoint") ?: return null
        val began = (checkpoint.opt("base") as? String) ?: (checkpoint.opt("before") as? String) ?: return null
        val ended = checkpoint.opt("after") as? String ?: return null
        val number = items.count { it.kind == "turn" && it.at <= turn.at }
        return ChatTurn(began, ended, number.coerceAtLeast(1), files)
    }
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
    /** It ended, or its Terminal goes on with another one. */
    val ended get() = over || follows && host.sidebar.talks[terminal] != chat
    /** It waits for its plan, and the person has not said that it stays so. */
    val stopsAtPlan get() = !follows && state?.let { !it.working && it.planStop != null && it.planStop != setAside } == true
    /** Whether something can be written to the agent here: to one in its Terminal only where its computer types it there. */
    val writes get() = !follows || state?.can?.contains("queue") == true

    // Writing (CONTRACT §5, the composer).
    /** What is written here until the chat has it: it outlives the screen, the connection and the app. */
    val writing = ChatWriting(line, ChatKeep.of(host.app, host.id, chat, keeper?.keeper), by, follows, host.scope, { asked }, { it in answering }, { ours(it) != null || agents(it) }, ::answered,
        { host.app.getString(R.string.chat_not_sent) }, { android.os.SystemClock.elapsedRealtime() })
    val draft: String get() = writing.draft
    val files get() = writing.files
    val outbox get() = writing.outbox
    /** The waiting message that is being changed in the field. */
    val editing get() = writing.editing
    /** The field's words where they are the no to the card that stands. */
    val instead get() = writing.instead

    /** Puts words into the field that were not typed there: a message of their own, whatever card stands over it. */
    fun write(text: String) = writing.write(text)
    /** What a person types in the field: begun under an approval, it is written for that card. */
    fun type(text: String) = writing.type(text)

    // 0.31, as the window's 0.30.2: what is chosen and written for a question is kept here, with the conversation, by what the
    // question asks and not its id; it outlives the screen, a turn of the phone, the app away and a reconnect.
    val answers = QuestionKeeper { android.os.SystemClock.elapsedRealtime() }
    /** Something of [answers] changed that a card shows. */
    var answersRevision by mutableStateOf(0)
        private set
    private var lingerCheck: Job? = null
    private val answerField = object : AnswerField {
        override var text by writing::sharedText
        override var note by writing::note
    }

    /** The card at the chat's foot: what the agent asks now, else the question that stays in sight a moment longer. */
    var asked by mutableStateOf<ChatAsk?>(null)
        private set

    fun questionDraft(id: String): QuestionDraft {
        answersRevision
        return answers.draft(id)
    }

    fun questionChanged(id: String, draft: QuestionDraft) {
        answers.update(id, draft)
        answersRevision = answers.revision
    }

    /** Follows what the chat asks now: the card in sight, and for the keeper the question among all that wait, also behind an
     * approval; again when a question that is no longer told has lingered. */
    private fun followAsks() {
        val open = openAsks(state?.asks.orEmpty(), items)
        val card = open.firstOrNull { it.json.optString("of") == "choose" }
        val wait = answers.told(card?.id, card?.let { questionPrint(it.json) }, { id -> items.firstOrNull { it.id == id }?.state == "answered" }, answerField)
        answersRevision = answers.revision
        val was = asked?.item?.id
        asked = askedCard(open, asked, answers.lingeringId())
        if (asked?.item?.id != was) {
            cameAt = android.os.SystemClock.elapsedRealtime()
            cameAfter = answeredAt?.let { cameAt - it }
        }
        lingerCheck?.cancel()
        lingerCheck = if (wait == null) null else host.scope.launch {
            kotlinx.coroutines.delay(wait + 50)
            followAsks()
        }
    }

    /** All that was chosen and written for questions, from the chat of the same Terminal before this one; and from a conversation that
     * went on in its Terminal and is [over], as "/clear" begins it anew there, what is being written too: nobody but this phone has that. */
    fun takeOver(from: ChatRoom, over: Boolean) {
        answers.takeFrom(from.answers)
        answersRevision = answers.revision
        if (from.follows && over) writing.takeFrom(from.writing)
    }

    /** Says the draft and the chosen files: now (read at the agent's next step) or after, in the queue. Said now, words begun under an
     * approval are its "don't, do this instead"; put in the queue, they wait like any other. */
    fun send(now: Boolean) {
        val words = writing.instead
        val card = asked
        val no = card.noFor(writing.card)
        if (now && words != null && card != null && no != null) answer(card.item, no.optString("id"), words) else writing.send(now)
    }

    /** Why an answer did not go, in the chat's words, by the card that still waits for one. */
    val notTaken = mutableStateMapOf<String, String>()
    /** Who was first, by a card that was answered meanwhile. */
    val answeredFirst = mutableStateMapOf<String, String>()

    /** The cards whose answer is on its way: a second press on one is not told that the first was quicker. */
    val answering = mutableStateSetOf<String>()
    /** When an answer was last given here; when the card in sight came, and how long after that answer. */
    private var answeredAt: Long? = null
    private var cameAt = 0L
    private var cameAfter: Long? = null
    /** Whether a press now is for the card in sight, and not the second tap of one on the card before it. */
    val takesPress: Boolean get() = !forTheLast(cameAfter, android.os.SystemClock.elapsedRealtime() - cameAt)

    private fun refuse(card: ChatItem, words: String) = refuse(card.id, words)
    private fun refuse(card: String, words: String) {
        (if (line.item(card)?.state == "open") notTaken else answeredFirst)[card] = words
    }

    /** The card's answer; [words] are the field's, begun under it, and go with its no. */
    fun answer(card: ChatItem, choice: String, words: String?) {
        if (!answering.add(card.id)) return
        answeredAt = android.os.SystemClock.elapsedRealtime()
        notTaken.remove(card.id)
        if (words != null) {
            writing.give(JSONObject().put("do", "answer").put("ask", card.id).put("choice", choice).put("words", words), card.id)
            return
        }
        host.scope.launch {
            try { line.answer(card.id, choice) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { refuse(card, refusal.words) }
            catch (_: Exception) {}
            finally { answering.remove(card.id) }
        }
    }

    /** What the chat said to words that went with a card's no, or with a request of their own: refused, they are in the field again. */
    private fun answered(away: ChatAway, why: String?) {
        val card = away.card
        if (card == null) { problem = why; return }
        if (why != null) refuse(card, why)
        answering.remove(card)
    }

    fun answer(card: ChatItem, answers: Map<String, List<String>>) {
        notTaken.remove(card.id)
        // While it only stays in sight, the agent does not ask it: it takes no answer, and keeps all.
        if (this.answers.lingers(card.id) || card.id !in state?.asks.orEmpty()) {
            notTaken[card.id] = QuestionKeeper.LINGERS
            return
        }
        if (!answering.add(card.id)) return
        answeredAt = android.os.SystemClock.elapsedRealtime()
        val given = this.answers.draft(card.id)
        this.answers.sent(card.id)
        host.scope.launch {
            try { line.answer(card.id, answers) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { notGiven(card.id, given); refuse(card, refusal.words) }
            catch (_: Exception) { notGiven(card.id, given) }
            finally { answering.remove(card.id) }
        }
    }

    private fun notGiven(card: String, given: QuestionDraft) {
        answers.unsent(card, given, answerField)
        answersRevision = answers.revision
    }

    /** What the agent said to an action of one of its notes, by the note's id. */
    val actProblem = mutableStateMapOf<String, String>()

    fun act(item: ChatItem, action: String) {
        // Signing in is done in the agent's own program, in the Terminal.
        if (action == "signin" || action == TERMINAL) return showTerminal()
        actProblem.remove(item.id)
        host.scope.launch {
            // The Undo of a going back is the chat's own request (0.29), as the window asks it.
            try { if (action == "undo") { line.undo(); writing.unwound() } else line.act(item.id, action) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { actProblem[item.id] = refused.words }
            catch (_: Exception) {}
        }
    }

    /** The agent's own program, in the Terminal: one that goes on there only comes into view. */
    fun showTerminal() {
        if (follows) host.sessions[terminal]?.let { host.showTalk(it, asChat = false) } else changeForm("terminal")
    }

    /** A change of form that waits for the person's word: it would stop what runs, or it was refused. */
    var formQuestion by mutableStateOf<String?>(null)
    /** Why the program would not change its form, in its words. */
    var formProblem by mutableStateOf<String?>(null)
    /** On the way to the other form, from stopping what runs until the program has changed. */
    var formChanging by mutableStateOf(false)
        private set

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
        if (formChanging) return
        formChanging = true
        formProblem = null
        host.scope.launch {
            try {
                if (state?.working == true && !keepsItsTurn) {
                    line.stop(state?.can?.contains("hard") == true)
                    withTimeoutOrNull(20_000) { snapshotFlow { state?.working == true }.first { !it } }
                }
                line.control("form", form)
                formQuestion = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ChatRefusal) {
                formProblem = refused.words
                formQuestion = form
            } catch (_: Exception) {
                formQuestion = null
            } finally {
                formChanging = false
            }
        }
    }

    /** Lines of an asked command out of sight, and how to bring its end into view (the approval card sets both). */
    var hiddenLines by mutableIntStateOf(0)
    var codeBoxCut by mutableStateOf(false)
    var showAskEnd: (() -> Unit)? = null

    /** The oldest card that waits for an answer. */
    val asking: ChatItem? get() = openAsks(state?.asks.orEmpty(), items).firstOrNull()

    private val stops = ChatStop(line, host.scope)
    fun stop() = stops.stop()

    fun drop(id: String) {
        host.scope.launch { try { line.drop(id) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun go() {
        host.scope.launch { try { line.go() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun option(id: String, value: String) {
        host.scope.launch { try { line.option(id, value) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    private val offered = ReadOnce<List<JSONObject>>(host.scope)
    /** The agent's commands for "/". */
    val commands get() = offered.value
    /** The command of Moonship's that [words] are, with what follows it: it runs at once, whatever the agent does. */
    fun ours(words: String) = Slash.typed(words, hello?.agent.orEmpty(), state)
    /** Whether [words] are one of the agent's own commands: that is a turn of its own, and waits for it. */
    fun agents(words: String) = Slash.agents(words, commands.orEmpty())

    fun readCommands() {
        if (ready) offered.read { line.commands() }
    }

    private val named = ReadOnce<NamedFiles>(host.scope)
    /** The files of the workspace for "@". */
    val paths get() = named.value
    val readsPaths get() = named.reads
    val pathsFailed get() = named.failed

    /** They are read anew for each "@": the agent makes files meanwhile. */
    fun readPaths(session: Session) {
        val greeting = host.profile.greeting
        // The chat's own folder, once its hello says which; the Terminal's where it names none.
        val folder = (hello ?: return).folder.ifEmpty { null } ?: session.facts.folder.ifEmpty { null }
            ?: host.projects.listing.workspace(session.id)?.folder.orEmpty()
        if (folder.isEmpty() || greeting == null) return
        named.read(anew = true) {
            val paths = com.bgnresearch.moonship.bridge.Project(session.id, folder) { host.request(it) }.documents(greeting).catalog().paths
            withContext(Dispatchers.Default) { NamedFiles.of(paths) }
        }
    }

    init {
        answering.addAll(writing.cardsAway)
        writing.resume()
        line.onChange = ::changed
        line.onEnd = { error ->
            parted()
            ready = false
            refused = line.refused
            ended(error)
        }
    }

    private fun changed(change: ChatChange) {
        items = line.items.toList()
        state = line.state
        followAsks()
        // The ids of another conversation may be those of this one, and its agent and its folder others.
        if (hello != null && line.hello?.chat != hello?.chat) {
            shelf.clear()
            writing.anew()
            offered.forget()
            named.forget()
        }
        hello = line.hello
        ready = line.ready
        if (change.reset) {
            opened.clear()
            more = true
        }
        val now = android.os.SystemClock.elapsedRealtime()
        for (id in change.items) if (line.item(id)?.state == "doing") seen.putIfAbsent(id, now)
        if (change.draft) line.draft?.let(writing::heard)
        if (change.ready) {
            writing.ready()
            stops.ready()
        }
        writing.follow()
        if (state?.planStop == null) writing.over(GO_ON)
        revision++
    }

    /** Milliseconds a step has been running, as far as this phone saw it. */
    fun running(id: String): Long? = seen[id]?.let { android.os.SystemClock.elapsedRealtime() - it }

    /** On the computer's current Bridge, if it is not already. */
    fun attach() {
        val current = host.bridge
        if (current == null || !current.active || !host.interactive) {
            close()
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

    /** A chat that ended while its Bridge lives tries again, once a second, while it is drawn or something said in it has not gone. */
    private fun ended(error: LinkException) {
        if (refused != null) return
        host.scope.launch {
            delay(1_000)
            if (!connected && host.bridge === bridge && bridge?.active == true && (drawn > 0 || writing.goes)) {
                bridge = null
                attach()
            }
        }
    }

    /** How many screens draw this chat now. */
    var drawn = 0

    fun close() {
        line.close()
        parted()
        bridge = null
    }

    /** The connection is no more. What was asked of the conversation as it stood is not asked of what goes on in it by the next. */
    private fun parted() {
        connected = false
        stops.lost()
        if (rewinding == null) goingBack?.cancel()
    }

    /** Its Terminal is gone: one's own words for what it asked are where this phone keeps what is written. */
    fun left() = answers.end(answerField)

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

    /** A message that may have arrived goes again only when the person says so: once, as a new message with the same files. */
    fun sendAgain(item: ChatItem) = writing.say(item.text, now = state?.working != true, kept = item.onComputer(), once = item.id)
    fun saidAgain(item: ChatItem) = writing.said(item.id)

    /** Goes on now after a stop of its plan: once for each. */
    fun goOnNow() = writing.say("continue", now = true, once = GO_ON)

    /** Items asked for whole and given: what is still `cut` then was cut at 4 MB. */
    val fetched = mutableStateMapOf<String, Boolean>()

    /** The item whole: a long output or diff, or an approval past 64 KB. */
    fun whole(id: String) {
        host.scope.launch {
            try { line.whole(id); fetched[id] = true } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    // The queue as cards (0.29): each waiting message changed, sent now, taken out or moved; the queue paused and resumed.
    /** Why a request of the queue, a takeback or a panel was refused, in the chat's words. */
    var problem by writing::problem

    private fun request(work: suspend () -> Unit): Job {
        problem = null
        return host.scope.launch {
            try { work() }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { problem = refused.words }
            catch (_: Exception) {}
        }
    }

    /** The messages that wait, in their order. */
    val waiting: List<ChatItem> get() = state?.queue.orEmpty().mapNotNull { id -> items.firstOrNull { it.id == id && it.kind == "user" } }

    fun now(id: String) = request { line.now(id) }
    fun move(id: String, place: Int) = request { line.move(id, place) }

    // Taking a turn back (0.29): Edit from Here, Undo; Fork and Continue start a chat of their own.
    /** A row the list scrolls to once: a step opened from the strip. */
    var goTo by mutableStateOf<String?>(null)

    /** The message asked about for Edit from Here, while the question is open. */
    var rewinding by mutableStateOf<ChatItem?>(null)

    private var goingBack: Job? = null

    /** Back to before [item]: what came since goes, its words come into the field; the files too where [files]. */
    fun rewind(item: ChatItem, files: Boolean) {
        if (connected && goingBack?.isActive == true) return
        goingBack?.cancel()
        goingBack = request {
            val back = line.rewind(item.id, files)
            rewinding = null
            writing.rewound(back.optString("text"), back.optJSONArray("files")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty())
        }
    }

    /** The question of going back is left. What the chat was not there to hear it does not hear later: all that came since would go too. */
    fun stay() {
        rewinding = null
        if (!connected) goingBack?.cancel()
    }

    // The agent's panels (0.29): asked where `can` has the word; an answer may take its time.
    val panels = mutableStateMapOf<String, JSONObject>()
    var reading by mutableStateOf<String?>(null)
        private set

    fun look(at: String) {
        reading = at
        request {
            try { panels[at] = line.look(at) } finally { if (reading == at) reading = null }
        }
    }

    fun mcp(server: String, act: String) = request {
        line.mcp(server, act)
        panels["mcp"] = line.look("mcp")
    }

    /** The plan's stop the person said not to go on from (0.31): its card stands aside until another stop comes. */
    var setAside by mutableStateOf<com.bgnresearch.moonship.bridge.PlanStop?>(null)

    /** "Go On at …": the turn goes on by itself once the plan's window starts anew; "off" takes it back. */
    fun goOn(at: String) = request { line.goOn(at) }

    fun compact(words: String = "") = request { line.compact(words) }

    fun clear() = request { line.control("clear") }

    /** The picker of Continue with Another Agent is open, from the tab's menu. */
    var continuing by mutableStateOf(false)

    /** The agent's panel open over the chat: status, context, mcp or todos. */
    var panel by mutableStateOf<String?>(null)

    companion object {
        /** What a plan's stop is gone on from once for. */
        private const val GO_ON = "continue"
        /** The action of a card or a note that leads to the agent's own program. */
        const val TERMINAL = "terminal"

        fun deviceName(app: android.content.Context): String =
            Settings.Global.getString(app.contentResolver, "device_name")?.takeIf { it.isNotBlank() } ?: Build.MODEL
    }
}

/** Stops the turn that runs, and no other: said into a connection that was lost it is said again once the chat is there, if that turn still
 * runs then. */
internal class ChatStop(private val line: ChatLine, private val scope: CoroutineScope) {
    /** When the turn that is to end began, until the chat has heard so. */
    private var turn: Long? = null
    private var asked: Job? = null

    fun stop() {
        val chat = line.state ?: return
        turn = chat.began
        if (!line.ready) return
        asked?.cancel()
        asked = scope.launch {
            try { line.stop("hard" in chat.can) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
            turn = null
        }
    }

    fun lost() { asked?.cancel() }

    fun ready() {
        val began = turn ?: return
        if (line.state?.working == true && line.state?.began == began) stop() else turn = null
    }
}

/** What is drawn, row by row, from a chat's items (CONTRACT §5). */
internal sealed interface ChatRow {
    val key: String

    data class Said(val item: ChatItem) : ChatRow { override val key get() = "u" + item.id }
    /** [apart]: between it and the words over it work was done that is out of sight. */
    data class Words(val item: ChatItem, val apart: Boolean = false) : ChatRow { override val key get() = "t" + item.id }
    data class Thought(val item: ChatItem, val depth: Int) : ChatRow { override val key get() = "h" + item.id }
    data class Step(val item: ChatItem, val depth: Int) : ChatRow { override val key get() = "s" + item.id }
    /** Steps in a row beyond the last three of a running turn; or, where what worked is hidden, a run of it, [open] by a press. */
    data class Run(val id: String, val items: List<ChatItem>, val open: Boolean = false) : ChatRow { override val key get() = "r" + id }
    /** A finished turn, folded with the pictures of its work or open, and how many steps it holds. */
    data class Fold(val turn: ChatItem, val open: Boolean, val pictures: List<ChatPicture>, val steps: Int = 0) : ChatRow { override val key get() = "f" + turn.id }
    /** Under a finished turn: the files it changed, and the button that copies its last words. */
    data class Foot(val turn: ChatItem, val words: ChatItem?) : ChatRow { override val key get() = "c" + turn.id }
    data class Answered(val item: ChatItem) : ChatRow { override val key get() = "a" + item.id }
    data class Note(val item: ChatItem) : ChatRow { override val key get() = "n" + item.id }
    /** A turn that ended with a failure of its own. */
    data class Lost(val turn: ChatItem) : ChatRow { override val key get() = "l" + turn.id }
    data class Other(val item: ChatItem) : ChatRow { override val key get() = "o" + item.id }
}

/** How much of the work a chat shows (0.29, as the window's "Chats show"). */
internal object Shows {
    const val EVERYTHING = "everything"
    /** A run of steps that went well folds into one line; what failed, still runs or asks stays. */
    const val HIDE = "hide"
    /** What the person and the agent said; a step opened from the strip still shows. */
    const val MESSAGES = "messages"
}

/** A step opened from the strip of what goes on by itself: it shows also where only messages do. */
internal fun stripKey(id: String) = "strip:$id"

/** What went well: a finished thought, or a step done with no exit or exit 0 (feed.rs `worked`). */
private fun worked(item: ChatItem) = when (item.kind) {
    "thought" -> !item.open
    "step" -> item.state == "done" && (item.json.opt("exit") as? Number)?.toDouble().let { it == null || it == 0.0 }
    else -> false
}

/** Who sent a message the person did not write, as the computer names it (`chat::sender`): a scheduled task by its name,
 * else its `by`; none for the person's own, nor for words typed into the agent's own Terminal (`by` "Terminal"). */
internal fun sender(item: ChatItem): String? {
    if (item.kind != "user") return null
    item.json.optJSONObject("task")?.let { task -> (task.opt("name") as? String)?.let { return "Scheduled task “$it”" } }
    return (item.json.opt("by") as? String)?.trim()?.takeIf { it.isNotEmpty() && it != "Terminal" }
}

/** Whether the computer put its note of who sent [item] over it (0.29, `<id>-task`): then the bubble says it no more. */
internal fun noted(items: List<ChatItem>, item: ChatItem) = items.any { it.kind == "note" && it.id == item.id + "-task" }

/** Why a message was not sent, as the window and `moonship chat read` say it (`chat::refusal`): its `why` without a leading
 * "It was not sent:" or "It was not sent.", its first letter made capital; none where it says no more than that. */
internal fun refusal(why: String): String? {
    val told = why.trim()
    val rest = if (told.startsWith("It was not sent")) told.removePrefix("It was not sent").trimStart(':', '.').trim() else told
    return rest.takeIf { it.isNotEmpty() }?.replaceFirstChar { it.uppercase() }
}

/** A turn that ended `failed` because its agent's plan stopped it (0.29, `"by":"plan"`): it waits for its plan. */
internal fun byPlan(turn: ChatItem) = turn.json.optString("end") == "failed" && turn.json.optString("by") == "plan"

/** A note of taking back about its turn (takeback's FOR-NEIGHBOURS): that it could not be recorded, or its new files were
 * not kept. It stands in its turn, folded or not, and never for the turn's failure. */
internal fun takebackNote(item: ChatItem) = item.kind == "note" && (item.id.startsWith("unrecorded-") || item.id.startsWith("unkept-"))

/** A step that failed, was stopped or refused, or whose command ended with another code than 0 (feed.rs `went_wrong`). */
internal fun wentWrong(item: ChatItem) = item.kind == "step" && (item.state in setOf("failed", "stopped", "refused") ||
    (item.json.opt("exit") as? Number)?.toDouble()?.let { it != 0.0 } == true)

/** The rows of [items] in their order. A finished turn folds to its time and
 * its last words, unless [opened], and keeps what was said into it with its
 * answer; a running one folds the steps in a row beyond the last three. Open
 * cards, waiting messages and the plan are not rows: they stand over the
 * composer. [shows] is how much of the work shows. */
internal fun chatRows(all: List<ChatItem>, opened: Map<String, Boolean>, working: Boolean, shows: String = Shows.EVERYTHING): List<ChatRow> {
    val messages = shows == Shows.MESSAGES
    val wrong = shows == Shows.HIDE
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
                    // One that did nothing but answer has no line of its own; where only messages show, neither has one that went well.
                    val plain = item.json.optString("end") == "done" &&
                        (messages || own.all { it.kind == "text" || it.kind == "user" || quick(it) || decided(it) })
                    if (!plain || open) rows.add(ChatRow.Fold(item, open,
                        if (open || messages) emptyList() else members[item.id].orEmpty().filter { it.kind == "step" }.flatMap(ChatPicture::of),
                        own.count { it.kind == "step" }))
                    val last = own.lastOrNull { it.kind == "text" && it.text.isNotBlank() }
                    val lastAt = own.indexOf(last)
                    if (open) addAll(rows, own, agents, opened, running = false, shows)
                    else {
                        // Folded: what the person said and decided, what it was answered, its notes and its last words stay, and a
                        // failure of the turn itself; where what worked is hidden, what went wrong before its last words too.
                        val answers = answers(own)
                        var leftOut = false
                        for ((at, member) in own.withIndex()) {
                            val stays = member === last || member.kind == "user" || member in answers || decided(member) || (wrong && wentWrong(member) && at < lastAt)
                            val row = if (stays) row(member, 0, agents, opened) else null
                            // What it said before the work left out here and what it said after are not one text.
                            if (row is ChatRow.Words && leftOut && rows.lastOrNull() is ChatRow.Words) rows.add(row.copy(apart = true)) else row?.let(rows::add)
                            // A note is not left out: it stands under the words.
                            if (member.kind != "note") leftOut = row == null
                        }
                        for (member in own) if (member.kind == "note") rows.add(ChatRow.Note(member))
                        // What the turn left running in the background is in sight until it ends (where only messages show, once
                        // opened from the strip), and what went wrong after its last words.
                        for ((at, member) in own.withIndex()) if (member.kind == "step" && (member.state == "doing" &&
                            (!messages || opened[stripKey(member.id)] == true) || wrong && wentWrong(member) && at > lastAt))
                            add(rows, member, 0, agents, opened)
                    }
                    // One its plan stopped waits for its plan: its fold says so, and nothing failed.
                    if (item.json.optString("end") in setOf("failed", "unknown") && !byPlan(item)) rows.add(ChatRow.Lost(item))
                    // Alone, the button stands right under the words it copies, or nowhere.
                    val under = last != null && (rows.lastOrNull() as? ChatRow.Words)?.item === last
                    if (item.json.optInt("files") > 0 || under) rows.add(ChatRow.Foot(item, last))
                } else addAll(rows, own, agents, opened, running = true, shows)
            }
            else -> if (item.turn == null || turns[item.turn] == null) row(item, 0, agents, opened)?.let(rows::add)
        }
    }
    return rows
}

/** What the agent answered to what was said into its turn: the first words after it, once for several messages in a row. A message that
 * still waits over the composer has not been said, and the words after it are no answer to it. */
private fun answers(own: List<ChatItem>): Set<ChatItem> {
    var said = false
    return own.filterTo(HashSet()) { item ->
        val answer = said && item.kind == "text" && item.text.isNotBlank()
        if (answer) said = false else if (item.kind == "user" && item.state != "waiting") said = true
        answer
    }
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
    shows: String = Shows.EVERYTHING,
) {
    when (shows) {
        // Only what was said, and a step opened from the strip.
        Shows.MESSAGES -> {
            for (item in own) if (item.kind !in setOf("step", "thought", "plan") || item.kind == "step" && opened[stripKey(item.id)] == true)
                add(rows, item, 0, agents, opened)
            return
        }
        // What went well folds into one line for each run of it, which says what it did and opens with a press.
        Shows.HIDE -> {
            var k = 0
            while (k < own.size) {
                val item = own[k]
                if (item.kind == "plan" && running || !worked(item)) {
                    if (!(item.kind == "plan" && running)) add(rows, item, 0, agents, opened)
                    k++
                    continue
                }
                var end = k
                while (end < own.size && worked(own[end])) end++
                // Thoughts that ended are of what went well: they go.
                val run = own.subList(k, end).filter { it.kind != "thought" }
                k = end
                val first = run.firstOrNull() ?: continue
                val open = opened["run" + first.id] == true
                if (run.size > 1) rows.add(ChatRow.Run(first.id, run, open))
                if (open || run.size == 1) for (step in run) add(rows, step, 0, agents, opened)
            }
            return
        }
    }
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
