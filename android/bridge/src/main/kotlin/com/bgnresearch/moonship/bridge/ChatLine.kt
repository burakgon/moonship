package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.UUID

/** One item of a chat as its program told it (CONTRACT §3). Members this
 * version doesn't know stay in [json]; [text] and [out] grow. */
class ChatItem internal constructor(val json: JSONObject, val text: String, val out: String) {
    val id: String = json.getString("id")
    val kind: String = json.optString("kind")
    /** A fraction: items are in this order. */
    val at: Double = json.optDouble("at", 0.0)
    /** The turn it belongs to; none where the item tells none, or `"turn":null` (0.29: a plain note after its turn, a line the
     * person ran with `!`), which Android's `optString` would read as the word "null". */
    val turn: String? = (json.opt("turn") as? String)?.ifEmpty { null }
    /** The step of a sub-agent this belongs to. */
    val within: String? = (json.opt("in") as? String)?.ifEmpty { null }
    // Asked for with every line that comes, of all that is held.
    val state: String = json.optString("state")
    val open: Boolean = json.optBoolean("open")
    val title: String get() = json.optString("title")
    /** Of a message that waits: who changes it now, on whatever device (0.50); nothing of the queue goes until they are done. */
    val changing: String? get() = json.optJSONObject("changing")?.let { it.written("by") }
    /** Of a message that waits: the folder it was written for, where the conversation works in another by now (0.50). It goes only when a person sends it. */
    val meant: String? get() = if (kind == "user") json.folder("for").ifEmpty { null } else null
    /** Of a message that waits: its files that are not there yet, each with whoever sends it (0.50). It goes with the last of them. */
    val awaits: List<BeginOrder.Awaited> get() = if (kind == "user") json.optJSONArray("awaits").objects().map { BeginOrder.Awaited(it.written("name"), it.written("from")) }.filter { it.name.isNotEmpty() } else emptyList()
    /** Of a turn that is over: a folder its agent made in it, in a conversation without a project, that could be one (0.50). */
    val made: ChatMade? get() = if (kind == "turn") json.optJSONObject("made")?.let(ChatMade::of) else null
    /** Of the note that says so: the repository that was brought for this conversation, and where it is (0.50). */
    val cloned: ChatClone? get() = if (kind == "note" && json.opt("of") == "clone") json.optJSONObject("clone")?.let(ChatClone::of)?.takeIf { it.folder.isNotEmpty() } else null
    /** Whether it only says what was made for the conversation, or where one without a project is: nothing was said in it by that (0.50). */
    val tellsPlace: Boolean get() = kind == "note" && json.opt("of") in PLACES
    /** Of a question whether an agent may work in a folder: which folder that is and what is told of it (0.50). */
    val trust: ChatTrust? get() = if (kind == "ask") ChatTrust.of(json) else null
    /** Of a message of the person's: the agent has it, and has not read it yet (0.48). */
    val unread: Boolean get() = kind == "user" && json.opt("unread") == true
    /** Whether it is not over: a question waits for its answer, a message for its turn, or a step goes on. What stands over the composer tells of these. */
    val unsettled: Boolean get() = kind == "ask" && state == "open" || kind == "user" && state == "waiting" || kind == "step" && state == "doing"
    /** Whether more of it may come: words that are written, a thought, or a step at work. */
    val grows: Boolean get() = open && (kind == "text" || kind == "thought") || kind == "step" && state == "doing"

    internal fun grown(text: String = this.text, out: String = this.out) = ChatItem(json, text, out)

    override fun toString() = "$kind $id"

    companion object {
        private val PLACES = setOf("made", "added", "place", "branch")
        internal fun of(json: JSONObject): ChatItem {
            verify(json.optString("id").isNotEmpty())
            return ChatItem(json, json.optString("text"), json.optString("out"))
        }
    }
}

/** An option of the agent: model, effort, mode, fast. */
class ChatOption internal constructor(val json: JSONObject) {
    val id: String = json.optString("id")
    val name: String = json.optString("name")
    val value: String = json.optString("value")
    val shown: String = json.optString("shown").ifEmpty { value }
    /** Why none of its choices can be chosen now, in words a person can read, where the chat says it. */
    val why: String? = (json.opt("why") as? String)?.ifEmpty { null }
    val locked: Boolean = json.optBoolean("locked") || why != null
    val choices: List<Choice> = json.optJSONArray("choices").objects().map {
        Choice(it.optString("id"), it.optString("name"), it.optString("about").ifEmpty { null },
            (it.opt("access") as? String)?.takeIf { word -> word in ACCESS }, it.opt("plan") == true, (it.opt("why") as? String)?.ifEmpty { null })
    }
    /** The level that holds while none was chosen, where the agent says it (0.54); and the choice that holds now. */
    val own: String? = (json.opt("own") as? String)?.ifEmpty { null }
    val holds: String = value.ifEmpty { own.orEmpty() }
    /** While the plan's choice holds: the access choice it goes back to (0.29). */
    val before: String? = (json.opt("before") as? String)?.ifEmpty { null }
    /** What the chats of its account begin with (0.54): the kind, empty where the agent decides, and how the account is called. */
    val begins: Begins? = json.optJSONObject("begins")?.let { told ->
        val (kind, of) = (told.opt("access") as? String) to (told.opt("of") as? String)
        if (kind == null || of.isNullOrEmpty()) null else Begins(kind, of)
    }

    data class Begins(val kind: String, val of: String)

    /** [access]: what it lets the agent do unasked, the same four words for every agent (0.29): ask, edits, auto, full.
     * [plan]: the choice that plans first and changes nothing. A choice with neither is the agent's own. [why] it cannot be chosen now. */
    data class Choice(val id: String, val name: String, val about: String?, val access: String? = null, val plan: Boolean = false, val why: String? = null)

    companion object {
        val ACCESS = listOf("ask", "edits", "auto", "full")
    }
}

/** What the whole conversation used (0.29): tokens read fresh, read from the cache, written; the cost only as the agent
 * counts it. Each is none where it is not told or is no count. */
class ChatUsage internal constructor(json: JSONObject) {
    val input: Long? = json.tally("input")
    val cached: Long? = json.tally("cached")
    val output: Long? = json.tally("output")
    val cost: Double? = (json.opt("cost") as? Number)?.toDouble()?.takeIf { it.isFinite() && it >= 0 }
    val any get() = input != null || cached != null || output != null || cost != null
}

/** What stands in a chat's field, as a client last wrote it (0.29). */
class ChatDraft internal constructor(json: JSONObject) {
    val text: String = json.opt("text") as? String ?: ""
    val at: Long = json.tally("at") ?: 0
    val by: String = json.opt("by") as? String ?: ""
    /** Its quotes and files, kept as they came, for a client that writes the draft again. */
    val quotes: List<JSONObject> = json.optJSONArray("quotes").objects()
    val files: List<JSONObject> = json.optJSONArray("files").objects()
    /** The keys that go with it, by their names with the last letters of each, and never one of them (0.53). */
    val keys: Map<String, String> = json.optJSONArray("secrets").objects().filter { it.optString("name").isNotEmpty() }.associate { it.optString("name") to it.optString("tail").take(4) }
    /** The message that is written is to begin a new conversation (0.52). */
    val anew: Boolean = json.optBoolean("anew")
    /** The field was emptied: words held for this chat are let go. */
    val empty get() = text.isEmpty() && quotes.isEmpty() && files.isEmpty() && !anew
}

/** A count that is a whole number of at least 0, or none. */
internal fun JSONObject.tally(key: String): Long? = (opt(key) as? Number)?.let { n ->
    val whole = n.toDouble()
    if (whole.isFinite() && whole >= 0 && whole <= 9.0e15) whole.toLong() else null
}

/** What the program says of the chat as a whole, each time it changes. */
class ChatState internal constructor(val json: JSONObject) {
    val phase: String = json.optString("phase", "quiet")
    val began: Long? = json.optJSONObject("turn")?.optLong("began")
    val doing: String? = json.optJSONObject("turn")?.optString("doing")?.ifEmpty { null }
    val options: List<ChatOption> = json.optJSONArray("options").objects().map(::ChatOption)
    val asks: List<String> = json.optJSONArray("asks").strings()
    val queue: List<String> = json.optJSONArray("queue").strings()
    /** Why the queue doesn't go by itself. */
    val held: String? = json.optString("held").ifEmpty { null }
    val can: Set<String> = json.optJSONArray("can").strings().toSet()
    val used: Long? = json.optJSONObject("context")?.optLong("used")
    val of: Long? = json.optJSONObject("context")?.optLong("of")
    val limitUntil: Long? = json.optJSONObject("limit")?.optLong("until")
    val limitName: String? = json.optJSONObject("limit")?.optString("name")?.ifEmpty { null }
    /** It goes on by itself at this time, unless someone writes first (0.29). */
    val goOn: Long? = json.optJSONObject("goOn")?.tally("at")?.takeIf { it > 0 }
    /** What the agent does now (0.48); none where nothing goes on, where a card says what is asked, or from an older program. */
    val now: ChatNow? = json.optJSONObject("now")?.let(::ChatNow)?.takeIf { it.text.isNotEmpty() }
    /** Since when the conversation is compacted, while it is (0.49). */
    val compacting: Long? = json.tally("compacting")?.takeIf { it > 0 }
    /** The list of what the agent does that stands over the field now, and until when, as the program decides (0.49); none where none stands. */
    val todos: ChatTodos? = json.optJSONObject("todos")?.let(::ChatTodos)?.takeIf { it.of > 0 && it.item.isNotEmpty() }
    /** What somebody typed into the agent's own prompt in the Terminal and did not send (0.49). */
    val unsent: ChatUnsent? = json.optJSONObject("unsent")?.let(::ChatUnsent)?.takeIf { it.text.isNotBlank() }
    /** What the agent proposes to say next, as its empty prompt in the Terminal does (0.49). */
    val proposes: String? = (json.opt("proposes") as? String)?.ifBlank { null }
    /** Its plan stopped its turn: which way it waits, and until when by its computer's clock (0.29). */
    val planStop: PlanStop? = PlanStop.ofState(json)
    /** Sub-agents and commands still at work in the background (0.29); none where none. */
    val background: Int = json.tally("background")?.toInt()?.coerceAtMost(9999) ?: 0
    /** What the whole conversation used (0.29), where the agent tells it. */
    val usage: ChatUsage? = json.optJSONObject("usage")?.let(::ChatUsage)?.takeIf { it.any }
    val signin: Boolean = json.optBoolean("signin")
    /** Its agent's own sign-in goes on in the chat (0.57); none where somebody is signed in, or that is done in its Terminal. */
    val signs: ChatSigns? = json.optJSONObject("signs")?.let(::ChatSigns)
    val form: String = json.optString("form", "chat")
    /** The conversation goes on in its Terminal's own program (0.19): this only shows it, and types there. */
    val follows: Boolean = json.optBoolean("follows")
    val working get() = phase in setOf("starting", "working", "asking", "compacting", "stopping")
    /** It starts, or asks what comes before its first turn, as whether it may work in the folder: what waits waits for that, and for no turn's end. */
    val asksFirst get() = began == null && phase in setOf("starting", "asking")
    /** The program in its Terminal cannot go back to before a message, and why; none where it can or where that is not known. */
    val back: Unable? = json.optJSONObject("back")?.let(::Unable)?.takeIf { it.why.isNotEmpty() }
    /** What a chat has the program in its Terminal show now: "back" to before a message, "undo" of that, a "new" conversation. */
    val going: String? = (json.opt("going") as? String)?.ifEmpty { null }
    /** The queue waits since a person stopped the agent (0.29), as against a turn that failed: [ChatLine.go] lets it go. */
    val paused get() = held?.startsWith("Paused") == true
    /** What the queue waits for that is no turn (0.50); [held] is that word then, and nothing to read. */
    val waitsFor: ChatHold? = ChatHold.entries.firstOrNull { it.word == held }
    /** Why the queue stands still, in a sentence: it goes on once somebody says so. None where it waits for something that comes by itself. */
    val stands: String? = held.takeIf { waitsFor == null }
    /** How many conversations began from this one, by how they did, and a number that is another once something of them changed (0.52): none where there are none. */
    val came: Long? = json.optJSONObject("came")?.tally("rev")
    /** Its repository is being brought to its computer; until it is there nothing written goes (0.50). */
    val clone: ChatClone? = json.optJSONObject("clone")?.let(ChatClone::of)
    /** Files that were not pushed and that whoever answered said to bring along: what the chat still waits for (0.50). */
    val wants: List<String> = json.optJSONArray("wants").objects().map { it.written("path", 4096) }.filter { it.isNotEmpty() }
    /** It only stands in for its agent's own program in the Terminal, which starts once what it waits for is over: until then a person changes what waits here, and says nothing new (0.50). */
    val standsIn: Boolean = json.opt("then") == "terminal"
    /** It came into another folder, and that can still be taken back (0.50). */
    val moved: ChatMoved? = json.optJSONObject("moved")?.let(ChatMoved::of)
    /** Where its agent works now, where that is told (0.50): it can change, as the conversation becomes a project. */
    val folder: String? = json.folder("folder").ifEmpty { null }

    /** What its agent waits for that a person does elsewhere, the oldest first (0.52). */
    val waits: List<ChatWait> = json.optJSONArray("waits").objects().mapNotNull(ChatWait::of)
    /** The agents its own agent began, as long as their Terminals are there, the first begun first (0.52). */
    val helpers: List<ChatHelper> = json.optJSONArray("helpers").objects().mapNotNull(ChatHelper::of)

    /** Its pull requests and how each stands, those that may still change first (0.51). */
    val pulls: List<ChatPull> = json.optJSONArray("pulls").objects().mapNotNull(ChatPull::of).take(20)

    /** All of it is on its way to another account or computer (0.52), or its agent asks for that. */
    val carry: ChatCarry? = json.optJSONObject("carry")?.let(ChatCarry::of)
    /** What extensions that work in the agent say of themselves for now, a line each, in the order they came (0.53). */
    val status: List<ChatSays> = json.optJSONArray("status").objects().mapNotNull(ChatSays::of).take(12)
    /** The agent weighs on its computer, which is short of memory (0.53): said once for each time that is. */
    val memory: ChatWeight? = json.optJSONObject("memory")?.let(ChatWeight::of)

    /** Where all of it went on, until a turn begins here after it (0.52). */
    val carried: ChatCarried? = json.optJSONObject("carried")?.let(ChatCarried::of)

    /** What Claude Code works on until it holds (0.53). */
    val goal: ChatGoal? = json.optJSONObject("goal")?.let(ChatGoal::of)
    /** The next message has a long conversation read again as a whole, or compacted first (0.53). */
    val cold: ChatCold? = json.optJSONObject("cold")?.let(ChatCold::of)
    /** The servers it started that listen now, the newest first (0.53). */
    val servers: List<ChatServer> = json.optJSONArray("servers").objects().mapNotNull(ChatServer::of).take(20)
    /** The limit of its plan still held as it went on by itself: which of how many further tries comes next (0.53). */
    val tries: Pair<Int, Int>? = json.optJSONObject("goOn")?.let { on ->
        val at = on.tally("try") ?: return@let null
        val of = on.tally("tries") ?: return@let null
        if (at in 1..of && of <= 99) at.toInt() to of.toInt() else null
    }

    fun option(id: String) = options.firstOrNull { it.id == id }
}

/** What a queue waits for besides a turn's end (0.50). */
enum class ChatHold(internal val word: String) {
    /** The repository is still being brought. */
    Clone("clone"),
    /** Whether its folder is trusted is asked. */
    Trust("trust"),
    /** One of it is being changed. */
    Edit("edit"),
    /** One of it was written for the folder the conversation worked in before. */
    Folder("folder")
}

/** What a question whether a folder is trusted tells of that (0.50). */
data class ChatTrust(
    /** The computer it is on, by the name that has for itself. */
    val computer: String,
    val folder: String,
    /** Where it was brought from, as "github.com/charmbracelet/gum"; "" where it was not. */
    val address: String,
    /** Its agent made it, in this conversation. */
    val made: Boolean,
    /** The computer it was chosen from, by its name, and the project's folder there: that one has [lacks], */
    val from: String,
    val root: String,
    /** the files that Git leaves out and a clone lacks. */
    val lacks: List<SecretFile>,
) {
    internal companion object {
        fun of(json: JSONObject) = json.folder("folder").ifEmpty { null }?.let { folder ->
            ChatTrust(json.written("computer"), folder, json.written("address"), json.opt("made") == true, json.written("from"), json.folder("root"), SecretFile.list(json.optJSONArray("private")))
        }
    }
}

/** A repository on its way to the computer of a chat, which waits for it (0.50). */
data class ChatClone(
    /** Where from, as "github.com/charmbracelet/gum". */
    val address: String,
    val folder: String,
    val percent: Int?,
    /** The server that is waited for, while nothing comes; else "". */
    val waits: String,
    val stopping: Boolean,
) {
    internal companion object {
        fun of(json: JSONObject) = ChatClone(json.written("address"), json.folder("folder"), (json.opt("percent") as? Number)?.toInt()?.takeIf { it in 0..100 },
            json.written("waits"), json.opt("stopping") == true)
    }
}

/** A conversation goes on in [folder] (0.50), which can be taken back as long as [undo] says. */
data class ChatMoved(val folder: String,
    /** What of it stayed where it was, in the computer's words, and the same files by their names. */
    val left: String, val undo: Boolean, val loose: List<String> = emptyList(),
    /** That folder; "" where it is not told. */
    val from: String = "") {
    internal companion object {
        fun of(json: JSONObject) = json.folder("folder").ifEmpty { null }?.let { ChatMoved(it, json.written("left"), json.opt("undo") == true, json.optJSONArray("loose").strings().take(64), json.folder("from")) }
    }
}

/** A folder that was made in a conversation without a project. */
data class ChatMade(val folder: String, val name: String) {
    internal companion object {
        fun of(json: JSONObject) = json.folder("folder").ifEmpty { null }?.let { ChatMade(it, json.written("name").ifEmpty { it.substringAfterLast('/') }) }
    }
}

/** What the agent does now, as one line says it (0.48). */
class ChatNow internal constructor(json: JSONObject) {
    /** The whole of what is shown. */
    val text: String = json.opt("text") as? String ?: ""
    /** Since when, by its computer's clock, where that is known. */
    val since: Long? = json.tally("since")?.takeIf { it > 0 }
    /** The step or the thought it speaks of. */
    val item: String? = (json.opt("item") as? String)?.ifEmpty { null }
    /** How many sub-agents it waits for; 0 where it speaks of something else. */
    val agents: Int = json.tally("agents")?.coerceAtMost(9999)?.toInt() ?: 0
    /** When something is tried again (0.49): until then the time counts down to it. */
    val until: Long? = json.tally("until")?.takeIf { it > 0 }
}

/** How far the agent is with the list of what it does (0.49). */
class ChatTodos internal constructor(json: JSONObject) {
    /** The `plan` item it is. */
    val item: String = json.opt("item") as? String ?: ""
    val of: Int = json.tally("of")?.coerceAtMost(9999)?.toInt() ?: 0
    val done: Int = (json.tally("done") ?: 0).coerceAtMost(of.toLong()).toInt()
    /** The one it is at, by its place from 0, with its words: the one under way, else the first that is not done; none where all are. */
    val at: Int? = json.tally("at")?.takeIf { it < of }?.toInt()
    val text: String = json.opt("text") as? String ?: ""
}

/** Where an agent's own sign-in is (0.57). */
class ChatSigns internal constructor(json: JSONObject) {
    /** The failure that has the button for it; none where no note says so. */
    val note: String? = (json.opt("id") as? String)?.ifEmpty { null }
    /** What its program says of it while it goes on, or where another account than before came out of it. */
    val says: String? = (json.opt("says") as? String)?.ifEmpty { null }
}

/** Words left in the agent's own prompt (0.49), and whether they can be taken out of it from here. */
class ChatUnsent internal constructor(json: JSONObject) {
    val text: String = json.opt("text") as? String ?: ""
    val takes: Boolean = json.optBoolean("take")
}

/** Why something cannot be done, in words a person can read, and what helps: "terminal", its Terminal shown; "set-up", that Moonship puts what
 * the agent needs into [file]. */
class Unable internal constructor(json: JSONObject) {
    val why: String = json.opt("why") as? String ?: ""
    val offer: String? = (json.opt("offer") as? String)?.ifEmpty { null }
    val file: String? = (json.opt("file") as? String)?.ifEmpty { null }
}

/** Who the chat is: the program's hello. */
class ChatHello internal constructor(internal val json: JSONObject) {
    val version: String = json.optString("version")
    val chat: String = json.optString("chat")
    val epoch: String = json.optString("epoch")
    val agent: String = json.optString("agent")
    val name: String = json.optString("name")
    val folder: String = json.optString("folder")
    /** Where a fork, a side question or a continuation comes from (0.29): `as` is fork, side or continue. */
    val from: JSONObject? = json.optJSONObject("from")
    val side get() = from?.optString("as") == "side"
    /** Whether its folder lies in a Git repository, where that is told: no checkpoint of the files is kept outside of one. */
    val git: Boolean? = json.opt("git") as? Boolean
    /** How many milliseconds the clock of the program's computer is ahead of this device's (0.48): what the chat tells as "since then" is counted by that
     * one. 0 where they differ by less than a second, which is the way here. */
    val ahead: Long? = json.tally("clock")?.takeIf { it > 0 }?.let { it - System.currentTimeMillis() }?.let { if (it in -999..999) 0 else it }
    /** Whether its program tells which files an answer names in plain words (0.48). */
    val paths: Boolean = json.optBoolean("paths")
    /** Whether it finds words in all of the conversation (0.49). */
    val find: Boolean = json.optBoolean("find")
    /** Whether it gives the pages that an agent drew into its answers (0.52). */
    val visuals: Boolean = json.optBoolean("visuals")
    /** Whether something can be done with its pull requests from here (0.51). */
    val pulls: Boolean = json.optBoolean("pulls")
    /** Whether it tells what its agent does now ([ChatState.now]), and which list of that stands ([ChatState.todos]). */
    val tellsNow: Boolean = from(48)
    val tellsTodos: Boolean = from(49)

    /** Whether its program is of 0.[minor] or later. */
    private fun from(minor: Int): Boolean {
        val parts = version.split('.').map { it.toIntOrNull() ?: 0 }
        return parts[0] > 0 || (parts.getOrNull(1) ?: 0) >= minor
    }
}

/** What a batch of lines changed, for whoever draws the chat. */
class ChatChange internal constructor(
    /** Everything held before was dropped: another epoch. */
    val reset: Boolean,
    /** Items new or replaced whole, and items grown. */
    val items: Set<String>,
    val gone: Set<String>,
    val state: Boolean,
    val ready: Boolean,
    /** A `draft` line came (0.29). */
    val draft: Boolean = false,
    /** Nothing came but more words, or more of an output, of [items] that were held: they are as they were otherwise, and so is all else. */
    val grew: Boolean = false,
)

/** An answer the program refused, in words a person can read, and what helps there ([Unable.offer]). */
class ChatRefusal(val words: String, val offer: String? = null,
    /** What would end by it: asked once more where the person says that it may (0.54). */
    val ends: List<String> = emptyList()) : Exception(words)

/** The client of one chat (CONTRACT §3), on the dispatcher of the Bridge it
 * is opened over. It keeps the items it was told, numbered by [n] within an
 * [epoch], and comes back after a lost connection with what it held: the
 * program then tells only what changed. A request keeps its key until it is
 * answered and goes again with the same key on the next connection, so the
 * program does it once; but for what stands in the field, which is told as it
 * is by then, for a line that is run, which nobody expects hours later, and for
 * what nobody waits for any more. */
class ChatLine(
    val terminal: Int,
    private val app: String,
    private val by: String,
    /** How many items the first part of a connection brings where it is not the rest of what is held: at most 500. */
    var last: Int = 40,
    /** The session of a conversation that goes on in its Terminal. What is asked is meant for it: should the Terminal
     * show another by the time it comes there, it is refused (0.19.1). Another one from the moment a chat had the
     * Terminal show that. */
    var meant: String? = null,
) {
    var hello: ChatHello? = null
        private set
    var epoch: String? = null
        private set
    var n = 0L
        private set
    var state: ChatState? = null
        private set
    /** What stands in the field, as a client last wrote it (0.29); none until one is told. */
    var draft: ChatDraft? = null
        private set
    /** Past the first part of the current connection. */
    var ready = false
        private set
    /** Why this connection ended, or why the chat can't be opened. */
    var problem: LinkException? = null
        private set
    /** The chat itself said so: this Terminal holds no chat, or the host is older. */
    var refused: String? = null
        private set
    val connected get() = pipe != null
    /** The folder its agent works in, as last told. */
    val folder: String? get() = state?.folder ?: state?.moved?.folder ?: hello?.folder?.ifEmpty { null }
    /** What it refused last. */
    var refusal: ChatRefusal? = null
        private set

    /** In their order (by `at`). */
    val items: List<ChatItem> get() = order
    fun item(id: String): ChatItem? = byId[id]

    /** The place (`at`) of the first item of the part held without a gap up to the end. Before it lie those that came alone: a question still open, the
     * turn of items held, the step of a sub-agent they are in. What is between them and this part is not held. None until a first part is here whole. */
    var floor: Double? = null
        private set
    /** Whether something lies before [floor]; taken to be so until a first part or a page says. */
    var more = true
        private set
    /** The first item held without a gap up to the end: a page is asked for from here. From the first held, all between a turn told anew and the last items
     * would never come. */
    val first: ChatItem? get() = order.firstOrNull(::follows)
    /** Whether all that came after [item] is held, and so all that is in it. */
    fun follows(item: ChatItem): Boolean = floor.let { it == null || item.at >= it }
    /** The program tells finished turns folded (0.48): what is said in them and what stays in sight of one; the rest once it is opened ([wholeTurn]). */
    var folds = false
        private set
    /** The turns told folded, each with the number of its steps: what else is in them is not held. */
    val left: Map<String, Int> get() = leftOut
    private val leftOut = HashMap<String, Int>()
    /** Whether a finished turn is asked for to have all that is in it: it was told folded, or began before the part held without a gap, which begins in it. */
    fun lacks(turn: ChatItem): Boolean = turn.id in leftOut || folds && turn.json.opt("end") is String && !follows(turn) && first?.turn == turn.id

    var onChange: (ChatChange) -> Unit = {}
    var onEnd: (LinkException) -> Unit = {}
    /** What a sub-agent did in a conversation that goes on in its Terminal: it is no item of that, and is told since somebody opened the sub-agent, here or elsewhere. Without it, it is held as all else. */
    var onInside: ((ChatItem) -> Unit)? = null
    /** More came of such a one, or of any other item: whether somebody has it who asked for it. */
    var onInsideGrew: (JSONObject) -> Boolean = { false }

    private fun lies(item: ChatItem): Boolean = onInside != null && item.within != null && item.kind != "ask" && hello?.json?.opt("follows") == true &&
        byId[item.id] == null && byId[item.within].let { it == null || it.json.optJSONObject("agent")?.opt("opens") == true }

    private val byId = HashMap<String, ChatItem>()
    private val order = ArrayList<ChatItem>()
    private var pipe: ChatPipe? = null
    private var inbox = ByteArrayOutputStream()
    private val waiting = LinkedHashMap<String, Pending>()
    private val pages = Mutex()
    /** Items that grew and are not held: each was asked for whole once. */
    private val passed = HashSet<String>()
    /** The first part of this epoch is still coming: the next `ready` ends it. */
    private var beginning = true
    /** Items made whole by an answer within a batch, told with it. */
    private val later = HashSet<String>()
    /** What the first part of another epoch brought so far, where something was held before it: that is told once it is whole, and until then whoever draws has what was there. */
    private var anew: Batch? = null

    /** All it holds, to be kept; none while the first part of an epoch is still coming, for more of it is missing then than it says. */
    fun held(): ChatHeld? {
        val told = hello?.json ?: return null
        if (beginning || order.isEmpty()) return null
        // The clock of its computer, and which part was told, are of that connection alone.
        val hello = JSONObject().apply { for (name in told.keys()) if (name != "clock" && name != "part") put(name, told.get(name)) }
        return ChatHeld(hello, epoch ?: return null, n, state?.json, floor, more, folds, HashMap(leftOut), order.toList())
    }

    /** Goes on with what was [held] before the app was started, unless its program told something already; whether it does, and then whoever draws has it at once. The next connection brings what
     * changed since; or, where that may be long ([changes]: whether it is asked for at all), the last part anew in its place. */
    fun goOn(held: ChatHeld, changes: Boolean = true): Boolean {
        if (hello != null || pipe != null) return false
        hello = ChatHello(held.hello)
        epoch = held.epoch.takeIf { changes }
        n = held.n
        state = held.state?.let(::ChatState)
        floor = held.floor
        more = held.more
        folds = held.folds
        leftOut.putAll(held.left)
        for (item in held.items) {
            byId[item.id] = item
            order.add(item)
        }
        beginning = false
        onChange(ChatChange(reset = false, items = HashSet(byId.keys), gone = emptySet(), state = true, ready = false))
        return true
    }

    /** [again]: it goes again on the next connection. */
    private class Pending(val json: JSONObject, val answer: CompletableDeferred<JSONObject>, val again: Boolean = true, val then: ((JSONObject) -> Unit)? = null) {
        /** It was written into a connection: the chat may have heard it. */
        var gone = false
    }

    /** Requests said and not yet answered, oldest first: [send]s among them wait for a connection. */
    val pending: List<JSONObject> get() = waiting.values.map { it.json }
    /** Whether the request with this [key] was written into a connection and has no answer yet: the chat may have done what it asks, or do it still. */
    fun went(key: String): Boolean = waiting[key]?.gone == true

    /** Opens the chat over [open], which a Bridge's [Bridge.chat] is: hello
     * first, with what this already holds; then every request still owed. */
    fun connect(open: (ByteArray, (ByteArray) -> Unit, (LinkException) -> Unit) -> ChatPipe) {
        pipe?.close()
        pipe = null
        ready = false
        problem = null
        refused = null
        dropOnce(LinkException(Failure.Offline))
        inbox = ByteArrayOutputStream()
        val hello = JSONObject().put("hello", 1).put("app", app).put("by", by).put("last", last.coerceIn(1, 500)).put("around", true).put("folded", true)
        epoch?.let { hello.put("since", JSONObject().put("epoch", it).put("n", n)) }
        val opening = ByteArrayOutputStream()
        opening.write(line(hello))
        for (request in waiting.values) opening.write(line(request.json))
        var current: ChatPipe? = null
        current = try {
            open(opening.toByteArray(), { bytes -> if (pipe === current) received(bytes) }, { error -> if (pipe === current) ended(error) })
        } catch (error: LinkException) {
            problem = error
            throw error
        }
        pipe = current
        for (request in waiting.values) request.gone = true
    }

    /** Ends this connection; what is owed stays owed. */
    fun close() {
        val was = pipe ?: return
        pipe = null
        ready = false
        was.close()
        dropOnce(LinkException(Failure.Offline))
    }

    /** What was asked over a connection that is no more and is not said again: what stands in the field, for somebody else may have written there since, and a line that was to run. */
    private fun dropOnce(why: LinkException) {
        for ((key, asked) in waiting.entries.map { it.key to it.value }) if (!asked.again) {
            waiting.remove(key)
            asked.answer.completeExceptionally(why)
        }
    }

    /** Says [request] with a key of its own unless it has one, and waits for
     * its answer: the members besides `re` and `ok`. Kept until answered, it
     * goes [again] on the next connection, unless whoever asked waits no more. */
    suspend fun ask(request: JSONObject, again: Boolean = true): JSONObject {
        val key = request.optString("key").ifEmpty { UUID.randomUUID().toString() }
        request.put("key", key)
        meant?.let { request.put("for", it) }
        val existing = waiting[key]
        val pending = existing ?: Pending(request, CompletableDeferred(), again = again).also { waiting[key] = it }
        if (existing == null) pipe?.let { pending.gone = it.write(line(request)) }
        try {
            return pending.answer.await()
        } catch (cancelled: CancellationException) {
            if (waiting[key] === pending) waiting.remove(key)
            throw cancelled
        }
    }

    /** Says a [request] about the conversation as it stands now: a press on what one sees. It goes over this connection or not at all, for by the next one the conversation may have gone on, or be another;
     * [again] where one that is on its way as the connection is lost goes once more all the same. */
    private suspend fun press(request: JSONObject, again: Boolean = false): JSONObject {
        if (pipe == null) throw LinkException(Failure.Offline)
        return ask(request, again)
    }

    /** [kept]: files already on the chat's computer, as a message's `files` name them (0.29, a person's client only). */
    suspend fun send(text: String, files: List<String> = emptyList(), now: Boolean = true, key: String? = null, kept: List<JSONObject> = emptyList()) =
        ask(JSONObject().put("do", "send").put("text", text).put("files", JSONArray(files).apply { kept.forEach { put(it) } })
            .put("when", if (now) "now" else "after").here().apply { if (key != null) put("key", key) })
    /** [again]: whoever says it looks after what becomes of it where the connection is lost meanwhile. [take]: what its agent has not processed comes back with the answer, and not into the
     * queue (0.55): "unread", what it has not read; "all", where the field is empty, also the message that it had only begun to think about. */
    suspend fun stop(hard: Boolean = false, again: Boolean = false, take: String? = null) =
        JSONObject().put("do", "stop").apply { if (hard) put("hard", true) }.putOpt("take", take).let { if (again) ask(it) else press(it) }
    /** [copy]: of the files that a clone lacks, those to bring along with the yes (0.50): the chat then [ChatState.wants] them. */
    suspend fun answer(ask: String, choice: String, words: String? = null, copy: List<String> = emptyList()) =
        ask(JSONObject().put("do", "answer").put("ask", ask).put("choice", choice).here().apply {
            if (!words.isNullOrBlank()) put("words", words)
            if (copy.isNotEmpty()) put("copy", JSONArray(copy))
        })
    /** [notes]: words beside the choice of a question, and [files], as they were taken in, for each, where the card has `"notes"` (0.51). */
    suspend fun answer(ask: String, answers: Map<String, List<String>>, notes: Map<String, String> = emptyMap(), files: Map<String, List<String>> = emptyMap()) =
        ask(JSONObject().put("do", "answer").put("ask", ask).here().put("answers", answers.lists()).apply {
            if (notes.isNotEmpty()) put("notes", JSONObject().apply { for ((question, words) in notes) put(question, words) })
            if (files.isNotEmpty()) put("files", files.lists())
        })
    /** The [form] a server of the agent's asked for, each field with its value (0.51). A value that does not fit is refused with the name of its field. */
    suspend fun fill(ask: String, form: JSONObject) = ask(JSONObject().put("do", "answer").put("ask", ask).here().put("form", form))
    /** The keys an agent asked for, each by its field (0.52). They go once over this line and are kept nowhere on this side. */
    suspend fun give(ask: String, keys: Map<String, String>) = ask(JSONObject().put("do", "answer").put("ask", ask).here().put("secret", JSONObject().apply { for ((field, value) in keys) put(field, value) }))
    /** All of it goes on under [profile], another account of the same agent (0.52); [go]: it is told to go on there at once. It can take a minute, and is asked again on the next connection
     * under the same key, which makes no second copy. */
    suspend fun carry(profile: String, go: Boolean): JSONObject = ask(JSONObject().put("do", "carry").put("profile", profile).apply { if (go) put("go", true) })
    /** It stays here after all; and once more, where it did not get there. */
    suspend fun stays() = press(JSONObject().put("do", "carry").put("stay", true))
    /** The conversations that this one is one with (0.52). Only read. */
    suspend fun kin(): ChatKins = ask(JSONObject().put("do", "kin"), again = false).let { told ->
        ChatKins(told.optJSONObject("from")?.let(ChatKin::of), told.optJSONArray("came").objects().mapNotNull(ChatKin::of))
    }
    /** What was said in the conversation [of], one of those that began from this one, since it began, in words for another agent (0.52). Only read. */
    suspend fun brief(of: String): JSONObject = ask(JSONObject().put("do", "brief").put("since", true).put("of", of), again = false)
    /** What was said in it, in short; with what the agent said last and how the last tests ended (0.53). Only read. */
    suspend fun brief(): JSONObject = ask(JSONObject().put("do", "brief"), again = false)
    /** The plan of an item as a file in the chat's folder (0.53): its name and where, or that one of that name is there, which only [over] writes over. */
    suspend fun savePlan(id: String, over: Boolean) = ask(JSONObject().put("do", "save-plan").put("id", id).apply { if (over) put("over", true) }, again = false)
    suspend fun carryAgain() = press(JSONObject().put("do", "carry").put("again", true))
    /** What the agent waited for was done (0.52): a person's word alone. */
    suspend fun waited(id: String) = press(JSONObject().put("do", "waited").put("id", id))
    private fun Map<String, List<String>>.lists() = JSONObject().also { all -> for ((name, list) in this) all.put(name, JSONArray(list)) }
    /** The folder the screen shows as this is said (0.50): where the conversation works in another once it comes there, a message waits for a person to send it. */
    private fun JSONObject.here() = apply { folder?.let { put("in", it) } }
    /** One of the files it [ChatState.wants], as it is on the computer it was asked from; [failed]: why it could not be had. */
    suspend fun bring(path: String, bytes: ByteArray) =
        ask(JSONObject().put("do", "bring").put("path", path).put("data", Base64.getEncoder().encodeToString(bytes)), again = false)
    suspend fun bring(path: String, failed: String) = ask(JSONObject().put("do", "bring").put("path", path).put("failed", failed), again = false)
    /** This device changes a message that waits (0.50): nothing of the queue goes, and every other one shows it as being changed, until it was said anew or this
     * [end]s. It ends by itself when the connection does. */
    suspend fun change(id: String) = ask(JSONObject().put("do", "change").put("id", id).put("by", by), again = false)
    suspend fun endChange(id: String) = ask(JSONObject().put("do", "change").put("id", id).put("end", true), again = false)
    /** The agent works on [words] until they hold; none ends that (0.53). */
    suspend fun goal(words: String) = press(JSONObject().put("do", "goal").put("text", words))
    /** Whether a long conversation is compacted before the next message, from now on (0.53). */
    suspend fun shorten(first: Boolean) = press(JSONObject().put("do", "shorten").put("first", first))
    /** Ends a server that the conversation started (0.53). */
    suspend fun endServer(port: Int) = press(JSONObject().put("do", "end-server").put("port", port))
    suspend fun option(id: String, value: String) = press(JSONObject().put("do", "option").put("id", id).put("value", value))
    /** The chats and Terminals of its account begin with [access] from now on (0.54). */
    suspend fun begins(access: String) = press(JSONObject().put("do", "begins").put("access", access))
    suspend fun edit(id: String, text: String) = ask(JSONObject().put("do", "edit").put("id", id).put("text", text))
    /** A message that waits is taken out, or one that was not sent; and where the chat [ChatState.can] "unsend", one that waits to be read is taken back from the agent, whose answer has its words and files (0.55). */
    suspend fun drop(id: String) = ask(JSONObject().put("do", "drop").put("id", id))
    suspend fun go() = press(JSONObject().put("do", "go"))
    /** An agent that sleeps is woken also by the next connection. */
    suspend fun act(id: String, action: String) = JSONObject().put("do", "act").put("id", id).put("action", action).let { if (action == "wake") ask(it) else press(it) }
    /** Its agent's own sign-in begins, where nobody is signed in and no failure says so (0.57). */
    suspend fun signIn() = press(JSONObject().put("do", "act").put("action", "sign-in-here"))
    /** The conversation goes on in [folder], where its own is gone (0.53). */
    suspend fun goesTo(id: String, folder: String) = press(JSONObject().put("do", "act").put("id", id).put("action", "folder").put("folder", folder))
    suspend fun control(what: String, form: String? = null) =
        press(JSONObject().put("do", what).apply { if (form != null) put("form", form) })
    /** A line for the shell that a person had run is stopped. */
    suspend fun stopShell() = press(JSONObject().put("do", "shell").put("stop", true))
    suspend fun commands(): List<JSONObject> = ask(JSONObject().put("do", "commands")).optJSONArray("commands").objects()
    /** A waiting message to [place] in the queue, from 0 (0.29). */
    suspend fun move(id: String, place: Int) = press(JSONObject().put("do", "move").put("id", id).put("place", place.coerceAtLeast(0)))
    /** A waiting message goes now: into the turn that runs where it can be steered, else as the next (0.29). */
    /** One written for the folder of before goes, too: from a screen that shows the one the conversation works in by now. */
    suspend fun now(id: String) = ask(JSONObject().put("do", "now").put("id", id).here())
    /** What stands in the field, as this client has it now (0.29): at most 1 MB of words. */
    suspend fun draft(text: String, quotes: List<JSONObject> = emptyList(), files: List<JSONObject> = emptyList(), anew: Boolean = false, keys: Map<String, String> = emptyMap()) =
        ask(JSONObject().put("do", "draft").put("text", text).apply {
            if (quotes.isNotEmpty()) put("quotes", JSONArray(quotes))
            if (files.isNotEmpty()) put("files", JSONArray(files))
            if (anew) put("anew", true)
            if (keys.isNotEmpty()) put("secrets", JSONArray(keys.map { (name, tail) -> JSONObject().put("name", name).put("tail", tail) }))
        }, again = false)
    /** Back to before a message that began a turn (0.29): its words and files come back, for the field; asked again with the same [key], once more.
     * [all]: the files go back in every repository that the turns after it tell of, or in none. [stop]: whatever it does then is stopped first (0.55). */
    suspend fun rewind(id: String, files: Boolean, key: String? = null, all: Boolean = false, stop: Boolean = false) = ask(JSONObject().put("do", "rewind").put("id", id).apply {
        if (stop) put("stop", true)
        if (files) put("files", true)
        if (files && all) put("all", true)
        if (key != null) put("key", key)
    })
    /** The last going back is undone. Where only the answer was lost it is asked for by the same key: what that put into the field leaves it then, and the chat undoes nothing twice. */
    suspend fun undo() = press(JSONObject().put("do", "undo"), again = true)
    /** What stands unsent in the prompt of the agent's own program is taken out of it (0.49). */
    suspend fun take(text: String) = press(JSONObject().put("do", "take").put("text", text))
    /** One of the agent's panels as it is now (0.29): status, context, mcp. */
    suspend fun look(at: String) = ask(JSONObject().put("do", "look").put("at", at))
    suspend fun mcp(server: String, act: String) = press(JSONObject().put("do", "mcp").put("server", server).put("act", act))
    /** A compaction, with what Claude Code is to keep where [words] say it (0.29). */
    suspend fun compact(words: String = "") =
        press(JSONObject().put("do", "compact").apply { if (words.isNotEmpty()) put("words", words) })
    /** Go on at the plan's reset, or not (0.29). */
    suspend fun goOn(at: String) = press(JSONObject().put("do", "go-on").put("at", at))

    /** Every sub-agent the conversation had, the one that began last first (0.52). */
    suspend fun agents(): List<ChatItem> = ask(JSONObject().put("do", "agents"), again = false).optJSONArray("agents").objects().mapNotNull { try { ChatItem.of(it) } catch (_: LinkException) { null } }

    /** The item whole: a long diff or output, or the true text after growth that didn't fit. */
    suspend fun whole(id: String): ChatItem {
        val item = ChatItem.of(ask(JSONObject().put("do", "item").put("id", id)).getJSONObject("item"))
        if (lies(item)) return item.also { onInside?.invoke(it) }
        if (passes(item)) return item
        put(item)
        onChange(ChatChange(false, setOf(item.id), emptySet(), false, false))
        return item
    }

    /** Up to [count] items before [first]; false when none are left. Of one page at a time: who asks meanwhile waits for what that brings. */
    suspend fun older(count: Int = 40): Boolean {
        if (pages.isLocked) return pages.withLock { more }
        return pages.withLock {
            // Asked again on the next connection it may be of an epoch before, and a turn may have been opened meanwhile: what it brings does not reach to where
            // this part begins now. From there it is asked for once more, for nobody else will.
            if (!page(count) && more) page(count)
            more
        }
    }

    /** What is before [first], into place; false where that is another item by the time the answer comes. */
    private suspend fun page(count: Int): Boolean {
        val request = JSONObject().put("do", "page").put("count", count.coerceIn(1, 200)).put("folded", true)
        val from = first?.id
        if (from != null) request.put("before", from)
        val answer = try {
            ask(request)
        } catch (refused: ChatRefusal) {
            // A program that began anew knows no item of before.
            if (first?.id == from) throw refused
            return false
        }
        if (first?.id != from) return false
        val got = answer.optJSONArray("items").objects().map(ChatItem::of)
        val changed = HashSet<String>()
        for (item in got) if (byId[item.id] == null) { put(item); changed.add(item.id) }
        // Told folded, the first of them may be turns that began long before it.
        val part = answer.optJSONObject("part")
        if (part != null) take(part) else got.minOfOrNull { it.at }?.let { floor = minOf(it, floor ?: it) }
        more = answer.optBoolean("more")
        onChange(ChatChange(false, changed, emptySet(), false, false))
        return true
    }

    /** All of a turn that was told folded, into place at once. The program tells the last of it first, as much at a time as one answer has room for. */
    suspend fun wholeTurn(turn: String) {
        val found = ArrayList<ChatItem>()
        var told = epoch
        var before: String? = null
        while (true) {
            val answer = ask(JSONObject().put("do", "page").put("turn", turn).put("count", 200).apply { if (before != null) put("before", before) })
            // The conversation began anew: it may have the same turn.
            if (epoch != told) {
                found.clear()
                told = epoch
                before = null
                continue
            }
            val page = answer.optJSONArray("items").objects().map(ChatItem::of)
            found += page
            before = page.firstOrNull()?.id
            if (before == null || !answer.optBoolean("more")) break
        }
        // Gone meanwhile, as they went back to before it.
        val head = byId[turn] ?: return
        val changed = HashSet<String>()
        for (item in found) if (byId[item.id] == null) { put(item); changed.add(item.id) }
        leftOut.remove(turn)
        // The part held without a gap began in it: now it begins with it.
        if (first?.turn == turn) floor = floor?.let { minOf(it, head.at) }
        onChange(ChatChange(false, changed, emptySet(), false, false))
    }

    /** What a first part or a page says of itself: from where on it is told without a gap, and which turns are told folded. */
    private fun take(part: JSONObject) {
        folds = true
        val from = part.optDouble("from")
        if (!from.isNaN()) floor = minOf(from, floor ?: from)
        val left = part.optJSONObject("left") ?: return
        for (turn in left.keys()) leftOut[turn] = left.optInt(turn)
    }

    private fun line(json: JSONObject) = (json.toString() + "\n").encodeToByteArray()

    private fun received(bytes: ByteArray) {
        val lines = ArrayList<String>()
        var start = 0
        for (i in bytes.indices) if (bytes[i] == '\n'.code.toByte()) {
            inbox.write(bytes, start, i - start)
            lines.add(inbox.toString(Charsets.UTF_8.name()))
            inbox.reset()
            start = i + 1
        }
        inbox.write(bytes, start, bytes.size - start)
        if (inbox.size() > LINE_MAX) {
            ended(LinkException(Failure.Overflow))
            pipe?.close()
            return
        }
        if (lines.isEmpty()) return
        val change = anew ?: Batch()
        for (text in lines) {
            if (text.isBlank()) continue
            val json = try { JSONObject(text) } catch (_: Exception) { continue }
            take(json, change)
            if (pipe == null) break
        }
        if (later.isNotEmpty()) change.told = true
        change.items.addAll(later)
        later.clear()
        anew = change.takeIf { it.over && !ready }
        if (anew != null) return
        if (change.any) onChange(ChatChange(change.reset, change.items, change.gone, change.state, change.ready, change.draft,
            grew = !change.told && !change.reset && !change.state && !change.ready && !change.draft && change.gone.isEmpty()))
    }

    private class Batch {
        var reset = false
        /** Something was held as that was dropped. */
        var over = false
        val items = HashSet<String>()
        val gone = HashSet<String>()
        var state = false
        var ready = false
        var draft = false
        /** An item was told whole. */
        var told = false
        val any get() = reset || items.isNotEmpty() || gone.isNotEmpty() || state || ready || draft
    }

    private fun take(json: JSONObject, change: Batch) {
        if (json.has("hello")) {
            val hello = ChatHello(json)
            if (hello.epoch != epoch) {
                // Another run of numbering: what was held means nothing now.
                change.over = change.over || order.isNotEmpty()
                byId.clear()
                order.clear()
                state = null
                draft = null
                n = 0
                floor = null
                more = true
                beginning = true
                folds = false
                leftOut.clear()
                passed.clear()
                change.reset = true
                change.items.clear()
                change.gone.clear()
            }
            this.hello = hello
            epoch = hello.epoch
            json.optJSONObject("part")?.let {
                take(it)
                more = it.optBoolean("more")
            }
            return
        }
        if (json.has("re")) {
            val pending = waiting.remove(json.optString("re")) ?: return
            if (json.has("error")) pending.answer.completeExceptionally(
                ChatRefusal(json.optString("error"), (json.opt("offer") as? String)?.ifEmpty { null }, json.optJSONArray("ends").strings().take(20)).also { refusal = it })
            else {
                pending.then?.invoke(json)
                pending.answer.complete(json)
            }
            return
        }
        if (json.has("error")) {
            // This Terminal holds no chat: the program says so and ends the stream.
            refused = json.optString("error")
            return
        }
        if (json.has("n")) n = maxOf(n, json.optLong("n"))
        json.optJSONObject("draft")?.let {
            draft = ChatDraft(it)
            change.draft = true
        }
        json.optJSONArray("gone")?.let { gone ->
            for (id in gone.strings()) {
                byId.remove(id)?.let { order.remove(it) }
                change.gone.add(id)
                change.items.remove(id)
            }
        }
        json.optJSONArray("set")?.let { set ->
            for (item in set.objects()) {
                val made = try { ChatItem.of(item) } catch (_: LinkException) { continue }
                if (lies(made)) {
                    onInside?.invoke(made)
                    continue
                }
                if (passes(made)) continue
                put(made)
                change.told = true
                change.items.add(made.id)
                change.gone.remove(made.id)
            }
        }
        json.optJSONObject("grow")?.let { grow -> grow(grow, change) }
        json.optJSONObject("state")?.let {
            state = ChatState(it)
            change.state = true
        }
        if (json.optBoolean("ready")) {
            // It brought the last items, and those they came in or the state names, which can be far older. Fewer than were asked for are all there are,
            // unless its first line said which part it is.
            if (beginning && !folds) {
                floor = order.getOrNull((order.size - last).coerceAtLeast(0))?.at
                more = order.size >= last
            }
            beginning = false
            ready = true
            change.ready = true
        }
    }

    /** Whether [item], told anew, is from before the part held without a gap and nothing here asks for it: a page brings it as it is then. In front of that
     * part it would stand as if nothing lay between. Not in the first part, which tells the turns its items came in before them. */
    private fun passes(item: ChatItem): Boolean = !beginning && more && !follows(item) && !item.unsettled && byId[item.id] == null &&
        order.none { it.turn == item.id || it.within == item.id }

    /** Text appended where the length matches; else the item is asked for whole. */
    private fun grow(grow: JSONObject, change: Batch) {
        val id = grow.optString("id")
        val item = byId[id]
        if (item == null && onInsideGrew(grow)) return
        // One from before the part held is looked at once: it goes on, or comes with its page.
        if (item == null && !passed.add(id)) return
        val from = grow.optInt("from", -1)
        val piece = grow.optString("text", grow.optString("out"))
        val isOut = !grow.has("text") && grow.has("out")
        val held = if (isOut) item?.out else item?.text
        if (item == null || held == null || held.length != from) {
            // A lost piece: the item whole says what it is now.
            val asked = waiting.values.any { it.json.optString("do") == "item" && it.json.optString("id") == id }
            if (!asked) {
                val request = JSONObject().put("do", "item").put("id", id).put("key", UUID.randomUUID().toString())
                waiting[request.getString("key")] = Pending(request, CompletableDeferred()) { answer ->
                    val whole = ChatItem.of(answer.getJSONObject("item"))
                    if (lies(whole)) onInside?.invoke(whole)
                    else if (!passes(whole)) {
                        put(whole)
                        // Told after this batch, as its own change.
                        later.add(whole.id)
                    }
                }
                pipe?.write(line(request))
            }
            return
        }
        val grown = if (isOut) item.grown(out = held + piece) else item.grown(text = held + piece)
        byId[id] = grown
        // It is one of the last, nearly always.
        val at = order.lastIndexOf(item)
        if (at >= 0) order[at] = grown else insert(grown)
        change.items.add(id)
    }

    private fun put(item: ChatItem) {
        byId.put(item.id, item)?.let { order.remove(it) }
        insert(item)
        // Nothing lies before the part held: what is put in at the very front is of it.
        if (!more) floor = floor?.let { minOf(it, item.at) }
    }

    /** Keeps [order] by `at`; an equal one goes after those before it. */
    private fun insert(item: ChatItem) {
        var low = 0
        var high = order.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (order[mid].at <= item.at) low = mid + 1 else high = mid
        }
        order.add(low, item)
    }

    private fun ended(error: LinkException) {
        pipe = null
        ready = false
        problem = refused?.let { LinkException(Failure.Remote, it) } ?: error
        dropOnce(error)
        onEnd(problem!!)
    }

    companion object {
        const val LINE_MAX = 4 shl 20
    }
}

internal fun JSONArray?.objects(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

internal fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { (opt(it) as? String) }
