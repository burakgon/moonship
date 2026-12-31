package com.bgnresearch.moonship.bridge

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal const val MIB = 1024 * 1024

/** Little-endian, length-prefixed Core messages carried inside MOONBR01. */
internal class Writer(initial: Int = 64) {
    private val out = ByteArrayOutputStream(initial)

    fun byte(value: Int) = out.write(value)
    fun int(value: Int) {
        byte(value)
        byte(value ushr 8)
        byte(value ushr 16)
        byte(value ushr 24)
    }
    fun long(value: Long) {
        int(value.toInt())
        int((value ushr 32).toInt())
    }
    fun flag(value: Boolean) = int(if (value) 1 else 0)
    fun tag(code: Int, vararg numbers: Int) {
        byte(code)
        numbers.forEach(::int)
    }
    fun raw(bytes: ByteArray, offset: Int = 0, count: Int = bytes.size - offset) {
        verify(count <= 64 * MIB - out.size(), Failure.Overflow)
        out.write(bytes, offset, count)
    }
    fun blob(bytes: ByteArray) {
        int(bytes.size)
        raw(bytes)
    }
    fun string(text: String) = blob(text.encodeToByteArray())
    fun position(p: Position) {
        long(p.row)
        int(p.column)
    }
    fun launch(args: List<String>, folder: String) {
        int(args.size)
        args.forEach(::string)
        string(folder)
        int(0)
    }
    fun grid(size: GridSize) {
        int((size.columns shl 16) or size.rows)
        int((size.cellWidth shl 16) or size.cellHeight)
        int(size.foreground)
        int(size.background)
        int(size.cursor)
    }
    fun data(): ByteArray = out.toByteArray()
    fun frame(): ByteArray {
        verify(out.size() in 1..(16 * MIB), Failure.Overflow)
        val bytes = ByteBuffer.allocate(out.size() + 4).order(ByteOrder.LITTLE_ENDIAN)
        return bytes.putInt(out.size()).put(data()).array()
    }
}

internal class Reader(bytes: ByteArray) {
    private val data = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
    val remaining get() = data.remaining()
    fun byte(): Int { verify(remaining >= 1); return data.get().toInt() and 255 }
    fun int(): Int { verify(remaining >= 4); return data.int }
    fun long(): Long { verify(remaining >= 8); return data.long }
    fun flag(): Boolean = when (int()) {
        0 -> false
        1 -> true
        else -> throw LinkException(Failure.Invalid)
    }
    fun count(limit: Int = 65536, stride: Int = 1): Int =
        int().also { verify(it in 0..minOf(limit, remaining / stride)) }
    fun blob(limit: Int = 64 * MIB) = ByteArray(count(limit)).also { data.get(it) }
    fun string(limit: Int = 64 * MIB): String =
        validated { blob(limit).decodeToString(throwOnInvalidSequence = true) }
    fun position() = Position(row(), int().also { verify(it in 0..1024) })
    fun row() = long().also { verify(it in 0L..(Long.MAX_VALUE / 2)) }
    fun id() = int().also { verify(it > 0) }
    fun ids() = List(count(stride = 4)) { id() }
    fun finish() = verify(remaining == 0)
    /** Nothing more is read of it. */
    fun leave() { data.position(data.limit()) }
}

data class Greeting(val installation: String, val keeper: String) {
    fun verifyWith(device: String?, prior: String?) {
        if (device != null && device != installation) throw LinkException(Failure.Installation)
        if (prior != null && prior != keeper) throw LinkException(Failure.Keeper)
    }
    fun encoded(): ByteArray = MAGIC + installation.fromBase64() + keeper.fromBase64()

    companion object {
        private val LOST = "MOONKP01".encodeToByteArray()
        private val MAGIC = "MOONBR01".encodeToByteArray()
        /** Words an account's shell may print at its start (a line in ~/.bashrc) that are let go before the Bridge's
         * first bytes; more than this is no greeting. */
        private const val WORDS = 64 shl 10

        /** The Bridge's 36 bytes, after whatever the shell said first, as the desktop reads them (`bridge/worker.rs`,
         * `greeting`): what comes before "MOONBR01" is let go, what may still become it is kept. Nothing after the
         * 36 bytes is read. */
        fun read(pipe: BytePipe): Greeting {
            val hello = ByteArray(36)
            var got = 0
            var before = 0
            while (got < hello.size) {
                val read = pipe.read(hello, got, hello.size - got)
                verify(read > 0, Failure.Ended)
                got += read
                val skip = words(hello, got)
                hello.copyInto(hello, 0, skip, got)
                got -= skip
                before += skip
                verify(before <= WORDS, Failure.Incompatible)
            }
            return parse(hello)
        }

        /** How many of the first [size] bytes come before the Bridge's own first ones, or what may become them. */
        private fun words(bytes: ByteArray, size: Int): Int = (0 until size).firstOrNull { at ->
            val rest = size - at
            (0 until minOf(rest, MAGIC.size)).all { bytes[at + it] == MAGIC[it] } ||
                (0 until minOf(rest, LOST.size)).all { bytes[at + it] == LOST[it] }
        } ?: size

        fun parse(bytes: ByteArray): Greeting {
            if (bytes.size == 36 && bytes.copyOfRange(0, 8).contentEquals(LOST))
                throw LinkException(Failure.Offline, if (bytes[8].toInt() == 1) "keeper-mac" else "keeper")
            verify(bytes.size == 36 && bytes.copyOfRange(0, 8).contentEquals(MAGIC), Failure.Incompatible)
            return Greeting(bytes.copyOfRange(8, 24).base64(), bytes.copyOfRange(24, 36).base64())
        }
    }
}

enum class Side { Left, Right, Up, Down }

sealed interface Pane {
    val ids: List<Int>
    data class Terminal(val id: Int) : Pane {
        override val ids = listOf(id)
    }
    data class Split(val horizontal: Boolean, val children: List<Pane>, val weights: List<Long>) : Pane {
        override val ids = children.flatMap { it.ids }
    }
}

data class Sidebar(
    val rows: List<Pane> = emptyList(),
    val pins: Set<Int> = emptySet(),
    val unseen: Set<Int> = emptySet(),
    val parents: Map<Int, Int> = emptyMap(),
    val focus: Int? = null,
    val inboxRevision: Long = 0,
    val projectsRevision: Long = 0,
    /** Terminal id to chat id, for each Terminal whose program is `moonship chat` (0.18 on). */
    val chats: Map<Int, String> = emptyMap(),
    /** The Terminals whose program's conversation can be shown as a chat while the program goes on (0.19), with the
     * agent's session: [Bridge.chat] opens it as it does a chat. */
    val talks: Map<Int, String> = emptyMap(),
    /** The computer shows a conversation that goes on in its Terminal as a chat, 0.19 or newer. */
    val follows: Boolean = false,
    /** Since which second the agent in a Terminal works, waits, rests or is gone (0.24 on), by the clock of [clock]: none
     * where that is not known. */
    val since: Map<Int, Long> = emptyMap(),
    /** The clock [since] is told by: the computer's own as it wrote this; none once [byClock] told it by another. */
    val clock: Long = 0,
    /** The Terminals started through a profile that is not their agent's own (0.25), with the profile's id: `claude@work`. */
    val profiles: Map<Int, String> = emptyMap(),
    /** What 0.29 tells of the list (rows put away, workspaces muted, the bell): none from a computer before it. */
    val list: ListMarks? = null,
    /** The updates it keeps (0.42.2), as they stand now. */
    val updates: List<UpdateEntry> = emptyList(),
) {
    /** The same, with [since] told by the clock that says [now], as this phone's does, and not by the computer's: another
     * computer's clock may be hours off. It keeps no clock then, so that the same message again is the same Sidebar. */
    fun byClock(now: Long) = if (clock == 0L) this
        else copy(since = since.mapValues { (_, second) -> now - (clock - second).coerceAtLeast(0) }, clock = 0,
            list = list?.byClock(clock, now))

    val ordered: List<Int> = buildList {
        val children = parents.keys.sorted().groupBy { parents[it] }
        val stack = ArrayDeque(rows.flatMap { it.ids }.asReversed())
        while (stack.isNotEmpty()) {
            val id = stack.removeLast()
            add(id)
            children[id]?.asReversed()?.forEach(stack::addLast)
        }
    }

    fun helpers(id: Int): List<Int> {
        val branch = mutableSetOf(id)
        return ordered.filter { child ->
            if (parents[child] in branch) branch.add(child) else false
        }
    }
}

/** A row of the list a person put away (0.29): a workspace by its id, or an agent by its Terminal. */
data class ListRow(val workspace: String? = null, val terminal: Int? = null) {
    /** As `moonship list` takes it. */
    val word get() = workspace ?: terminal.toString()
}

/** How a row is put away, since when, and why: done (by a person, a merge, a rule of days or a task), snoozed until a
 * time, or archived. Times are seconds since 1970 by this phone's clock once [Sidebar.byClock] told them. */
data class ListMark(val put: Put, val until: Long, val at: Long, val why: Why) {
    enum class Put { Done, Snoozed, Archived }
    enum class Why { Person, Merged, Untouched, Task }
}

/** When a person last wrote somewhere or began it, and when they last looked at it (0.50): seconds since 1970, 0 where that is not known. */
data class Wrote(val wrote: Long, val looked: Long)

/** What is said of the rows of the list (0.51). */
data class RowsSaid(
    /** The Terminals in whose field, or at whose prompt, words wait that were not sent. */
    val drafts: Set<Int> = emptySet(),
)

/** [Wrote] of what the list shows of a computer: each workspace by its id, each agent by its Terminal, and each project by its folder, where "" is all that is
 * in none there. */
data class WroteTimes(
    val workspaces: Map<String, Wrote> = emptyMap(),
    val terminals: Map<Int, Wrote> = emptyMap(),
    val projects: Map<String, Wrote> = emptyMap(),
) {
    internal fun byClock(shift: (Long) -> Long): WroteTimes {
        fun Wrote.here() = Wrote(if (wrote == 0L) 0 else shift(wrote), if (looked == 0L) 0 else shift(looked))
        return WroteTimes(workspaces.mapValues { it.value.here() }, terminals.mapValues { it.value.here() }, projects.mapValues { it.value.here() })
    }
}

/** What 0.29 tells after the Sidebar's awake flag: each Terminal's workspace, the rows put away, the workspaces muted, the
 * rows looked at lately, how the bell's list changed with how many of it are unread, and each Terminal whose conversation
 * waits for its plan. */
data class ListMarks(
    val workspaces: Map<Int, String> = emptyMap(),
    val marks: Map<ListRow, ListMark> = emptyMap(),
    val muted: Set<String> = emptySet(),
    val touched: Map<ListRow, Long> = emptyMap(),
    val notices: Long = 0,
    val unread: Int = 0,
    /** By Terminal: told only while its program runs and its Status is `error`, which the plan's stop is said for. */
    val plans: Map<Int, PlanStop> = emptyMap(),
    /** When a person last wrote in all of it, also where that was long ago; none from a computer that does not tell. */
    val wrote: WroteTimes? = null,
    /** What its chats say of themselves; none from a computer of before 0.51, which marks nothing as unread either. */
    val says: RowsSaid? = null,
) {
    fun mark(workspace: String) = marks[ListRow(workspace = workspace)]
    fun mark(terminal: Int) = marks[ListRow(terminal = terminal)]

    internal fun byClock(clock: Long, now: Long): ListMarks {
        fun shift(at: Long) = now - (clock - at).coerceAtLeast(0)
        return copy(marks = marks.mapValues { (_, mark) ->
            mark.copy(at = shift(mark.at), until = if (mark.put == ListMark.Put.Snoozed) now + (mark.until - clock).coerceAtLeast(0) else mark.until)
        }, touched = touched.mapValues { (_, at) -> shift(at) }, plans = plans.mapValues { (_, stop) -> stop.byClock(clock, now) },
            wrote = wrote?.byClock(::shift))
    }
}

data class Facts(
    val id: Int,
    val title: String = "",
    val program: String = "",
    val exitStatus: Int? = null,
    val status: String = "",
    val kind: String = "",
    val app: String = "",
    val message: String = "",
    val marks: Long = 0,
    val inferred: Boolean = false,
    val folder: String = "",
    val name: String = "",
    val conversation: Boolean = false,
    val openAsyncQuestions: Int = 0,
    val questionRevision: Long = 0,
    /** What is asked is done [elsewhere] than in its chat, or answered there; and what it is, in its computer's words. */
    val elsewhere: Boolean = false,
    val asksFor: String = "",
    val sleep: Sleep = Sleep.None,
    /** What goes with [sleep]: what a sleeper said last, or why one did not wake or cannot sleep now. */
    val sleepSays: String = "",
) {
    /** What the Terminal is called, as the window calls it: the name a person gave it, else what it is about, which an
     * agent's conversation says, else its agent, else its program. */
    val label get() = name.ifBlank { (if (conversation) talk else title).ifBlank { agentOrProgram } }
    /** Where one agent asks another the title ends with what its composer does next (`consult::Mode`), which is no part of
     * the name. */
    private val talk get() = COMPOSER.firstOrNull(title::endsWith)?.let(title::removeSuffix) ?: title
    private val agentOrProgram get() = AgentProgram.told(app, program)?.label
        // A chat that has told nothing of itself yet runs Moonship's program.
        ?: if (app.isBlank() && program == "moonship") "Chat" else app.ifBlank { program.ifBlank { "Terminal $id" } }
    val needsAttention get() = exitStatus == null &&
        (openAsyncQuestions > 0 || status == "blocked" || status == "done" || status == "error")
    /** Its agent is a job its shell holds stopped, as Ctrl-Z leaves one, until `fg` (0.29, the Core's `Facts::stopped`): it
     * is there, rings nothing and takes no words. */
    val stopped get() = exitStatus == null && status == "idle" && message == STOPPED_JOB

    companion object {
        /** The computer's line of an agent stopped with Ctrl-Z (`core::STOPPED_JOB`). */
        const val STOPPED_JOB = "Stopped with Ctrl-Z · type fg"
        private val COMPOSER = listOf(" · Ask", " · Task", " · Reply", " · Reply to Task")
    }
}

data class Turn(
    val id: String,
    val terminal: Int,
    val number: Int,
    val depth: Int,
    val isUser: Boolean,
    val unread: Boolean,
    val ran: Boolean,
    val shortened: Boolean,
    val parent: Int,
    val agent: String,
    val model: String,
    val task: Boolean,
    val question: String,
    val key: String,
    val state: State,
    val answer: String,
    val folder: String = "",
) {
    enum class State { Running, Answered, Failed, Cancelled, Queued, NeedsInput, Paused, Clarified, Stopping }
    override fun toString() = "Turn(terminal=$terminal, number=$number, state=$state)"
}

data class Position(val row: Long, val column: Int)
data class SearchHit(val first: Position, val last: Position, val index: Int, val total: Int)
data class GridSize(
    val columns: Int, val rows: Int,
    val cellWidth: Int, val cellHeight: Int,
    val foreground: Int, val background: Int, val cursor: Int,
) {
    init {
        verify(columns in 1..1024 && rows in 1..512 && cellWidth in 1..65535 && cellHeight in 1..65535)
    }
}

/** Construct each command once. The transport owns its one delivery attempt. */
class Request private constructor(
    internal val tag: Int,
    internal val frame: ByteArray,
    private val variant: Int?,
    internal val projectLimit: Int?,
    internal val projectGreeting: Greeting?,
    private val directoryOperation: String? = null,
) {
    /** Open and Beside return a new terminal number before or after the sidebar changes. */
    val opensTerminal get() = tag == 1 || tag == 27

    internal val timeout get() = when (tag) {
        45 -> 35_000L
        46 -> 125_000L
        47 -> 40_000L
        // It asks an agent's own program, and for a version also whoever makes it.
        64, 65 -> 45_000L
        // It waits there for whatever else sets up the agents.
        132 -> 45_000L
        // An MCP server is started or asked to be tried, and what changes the list goes into the agents' own files, too.
        62 -> when (directoryOperation) {
            "try" -> 110_000L
            "add", "use", "remove" -> 55_000L
            "list", "carry" -> 30_000L
            else -> 20_000L
        }
        57 -> 90_000L
        // Allow the host to finish the confirmed operation and send its receipt.
        56 -> when (directoryOperation) {
            // Another computer reads its agents' files first, or opens the one that goes on; a task in a conversation is
            // made once its computer found that conversation among them.
            "ship", "pr", "bases", "conversations", "resume", "tasks" -> 80_000L
            // GitHub's own answers through the computer, as long as a window waits for them (0.31).
            "pull-page", "pull-more", "pull-diff", "pull-log", "pull-ask", "pull-do", "pull-watch", "pull-shown", "pulls",
            "write-stop", "pr-choices", "commits", "upload-part" -> 80_000L
            // A Git step the window lets run 200 seconds (a merge, a rebase, a switch of a large tree, the hooks); its preview
            // takes less.
            "pull", "update", "continue", "abort", "amend", "switch", "discard", "restore", "resolve", "fetch", "branches", "refused" -> 205_000L
            // The conversation of each agent that falls asleep is kept first.
            "create", "share", "join", "delete", "remove", "push", "commit", "sleep", "temp" -> 155_000L
            // A server is asked through the computer, or a folder is made there; a clone is stopped once its program ended.
            "repositories", "look", "left", "begin", "coming-stop", "locate" -> 45_000L
            // Every commit is pushed, or every workspace of a project joined to it where it is now.
            "publish", "relocate" -> 80_000L
            // An agent takes a conversation up in another folder, or goes back.
            "turn", "turn-undo" -> 80_000L
            else -> 20_000L
        }
        else -> 20_000L
    }
    internal val blocksRecovery get() = when (tag) {
        8, 11, 21, 39, 42, 64, 65, 77, 78, 130, 131, 132 -> false
        40 -> variant != 2 && variant != 11 && variant != 14
        62 -> directoryOperation == null
        // What only reads, and what is asked again with the key it was asked with.
        56 -> directoryOperation !in setOf("list", "ship", "bases", "files", "conversations", "ports", "places", "repositories", "look", "check", "left", "left-file",
            "begin", "begin-file", "coming", "coming-stop", "turn-look", "turn", "locate")
        else -> true
    }
    internal val blocksUpgrade get() = tag != 8 && tag != 21

    companion object {
        internal fun command(
            code: Int,
            vararg values: Int,
            projectLimit: Int? = if (code in 45..46) 6 * MIB else null,
            projectGreeting: Greeting? = null,
            fill: Writer.() -> Unit = {},
        ): Request {
            val writer = Writer()
            writer.tag(code, *values)
            writer.fill()
            return Request(code, writer.frame(), values.firstOrNull(), projectLimit, projectGreeting)
        }

        fun open(args: List<String> = emptyList(), cwd: String = "") = command(1) { launch(args, cwd) }
        internal fun projects(args: Array<out String>): Request {
            val frame = Writer().apply {
                tag(56, args.size)
                args.forEach { blob(it.encodeToByteArray(throwOnInvalidSequence = true)) }
            }.frame()
            verify(frame.size <= (if (args.first() == "begin") 68 else 32) * 1024 + 4, Failure.Overflow)
            return Request(56, frame, null, null, null, args.first())
        }
        /** `moonship list` in its words (0.29, tag 130): rows put away and the bell. */
        internal fun list(vararg words: String): Request {
            val frame = Writer().apply {
                tag(130, words.size)
                words.forEach { blob(it.encodeToByteArray(throwOnInvalidSequence = true)) }
            }.frame()
            verify(frame.size <= 8 * 1024, Failure.Overflow)
            return Request(130, frame, null, null, null)
        }
        /** A person looks at a Terminal: what came there is seen, on every device (0.40). No window goes there by it, as by [focus]. */
        fun seen(id: Int) = list("seen", "$id")
        /** Alerts by push for one phone: `add` with what it is known by, `remove`, `test`. */
        fun alerts(vararg words: String) = list("alerts", *words)
        internal fun write(id: Int, data: ByteArray) = command(4, id) { blob(data) }
        internal fun resize(id: Int, size: GridSize) = command(8, id) { grid(size) }
        fun attach(id: Int) = command(9, id)
        fun scroll(id: Int, top: Long) = command(11, id) { long(top) }
        /** What Claude Code would show on a screen of so many [rows], at the place where it stands (0.54): it keeps what is above its screen to
         * itself. An older computer calls it malformed: see [Bridge.above]. */
        internal fun above(id: Int, rows: Int) = command(77, id, rows)
        fun join(id: Int, other: Int, side: Side) = command(13, id, other, side.ordinal)
        fun tab(id: Int, at: Int) = command(14, id, at)
        fun move(id: Int, at: Int) = command(15, id, at)
        fun pin(id: Int, on: Boolean) = command(16, id) { flag(on) }
        fun focus(id: Int) = command(18, id)
        fun sidebar() = command(19)
        /** Opens a Terminal's chat: from here on the stream carries its lines (tag 59, the id, and 0: a phone is no
         * program inside a Terminal). */
        internal fun chat(terminal: Int) = command(59, terminal, 0)
        /** Whether the computer has simulators or emulators, and which of them run (0.61, tag 78): a look that begins nothing there, answered with [DeviceGlance]'s words. A Moonship
         * of before ends the talk at it, so only one that knows it is asked. */
        internal val devices get() = command(78, 1)
        /** Speech heard with a model of the computer (0.30, tag 140): `models`, answered with what is there; or `listen MODEL LANGUAGE 0`, after which the stream takes [sound] and
         * says what is heard. */
        internal fun hear(vararg words: String) = command(140, words.size) { words.forEach(::string) }
        /** Sound for that (tag 141); none is its end. */
        internal fun sound(samples: FloatArray) = command(141) { blob(soundBytes(samples)) }
        /** A program in a workspace's folder, as a tab of that workspace (tag 58); the host gives its environment. */
        fun workspaceProgram(workspace: String, args: List<String>, folder: String) = command(58) {
            string(workspace)
            int(args.size)
            args.forEach(::string)
            string(folder)
            int(0)
        }
        /** Puts a chat in a Claude Code Terminal's place, going on with its conversation (tag 60), answered Opened. */
        fun asChat(terminal: Int) = command(60, terminal)
        fun divide(id: Int, side: Side, at: Int) = command(20, id, side.ordinal, at)
        fun focused(id: Int, on: Boolean) = command(21, id) { flag(on) }
        fun foreground(id: Int) = command(22, id)
        fun restore() = command(23) { launch(emptyList(), "") }
        fun find(id: Int, query: String, from: Position, backwards: Boolean) = command(25, id) {
            string(query)
            position(from)
            flag(backwards)
            flag(true)
        }
        fun clear(id: Int) = command(26, id)
        fun beside(id: Int, side: Side, cwd: String = "") = command(27, id, side.ordinal) { launch(emptyList(), cwd) }
        fun text(id: Int) = command(28, id)
        fun rename(id: Int, value: String) = command(29, id) { string(value) }
        fun balance(id: Int) = command(30, id)
        fun motion(id: Int, from: Position, tag: Int, count: Int = 1, text: String = "") = command(31, id) {
            position(from)
            int(tag)
            int(count)
            string(text)
        }
        fun copy(id: Int, from: Position, to: Position, shape: Int = 0) = command(32, id) {
            position(from)
            position(to)
            int(shape)
        }
        fun copyFind(id: Int, from: Position, query: String, backwards: Boolean) = command(33, id) {
            position(from)
            string(query)
            flag(backwards)
        }
        fun helper(id: Int, args: List<String>, cwd: String = "", focus: Boolean = true) = command(34, id) {
            launch(args, cwd)
            flag(focus)
        }
        fun close(id: Int, helpers: List<Int>) = command(35, id) { helpers.forEach(::int) }
        fun programs() = command(39)

        fun ask(
            parent: Int, agent: String, model: String, task: Boolean, text: String, receipt: String,
            tab: Boolean = false, start: Boolean = false,
        ) = command(40, when {
            start && tab -> 17
            tab -> 15
            start -> 6
            else -> 1
        }, parent) {
            string(agent)
            string(model)
            flag(task)
            string(text)
            string(receipt)
            string("")
            int(0)
        }
        fun history(receipt: String) = command(40, 2) { string(receipt); flag(true) }
        fun turn(receipt: String) = command(40, 2) { string(receipt); flag(false) }
        fun followUp(parent: Int, receipt: String, task: Boolean, text: String, key: String) =
            command(40, 20, parent) {
                string(receipt)
                flag(task)
                string(text)
                string(key)
            }
        fun reply(parent: Int, receipt: String, text: String, key: String, human: Boolean = false) =
            command(40, if (human) 18 else 7, parent) {
                string(receipt)
                string(text)
                string(key)
            }
        fun dismissQuestions(id: Int, revision: Long) = command(49, id) {
            verify(id > 0 && revision != 0L)
            long(revision)
        }
        fun resume(parent: Int, receipt: String) = command(40, 8, parent) { string(receipt) }
        fun cancel(parent: Int, receipt: String, queued: Boolean) = command(40, 9, parent) {
            string(receipt)
            flag(queued)
        }
        fun overview() = command(40, 14)
        fun inbox(parent: Int) = command(40, 11, parent)
        fun collected(receipt: String) = command(40, 12) { string(receipt) }
        fun models(agent: String) = command(41) { string(agent) }
        /** The Core's Moonship version as text, "0.30.1" (0.29 on). */
        fun coreVersion() = command(69)
        /** The computer's profiles anew (0.25), answered with the same JSON its list has; [words] as `moonship profiles`
         * takes them, none to only read them. */
        fun profiles(words: List<String> = emptyList()) = command(62) {
            int(words.size)
            words.forEach(::string)
        }
        /** The MCP servers a computer gives to its agents (0.40, tag 62 with `mcp`), in the words of [McpBook]. */
        internal fun mcp(vararg words: String) = said(62, arrayOf("mcp", *words), words.first())
        /** The profiles of a computer's browser (tag 62 with `browser`), in the words of [BrowserBook]. */
        internal fun browserProfiles(vararg words: String) = said(62, arrayOf("browser", *words), "list".takeIf { it == words.first() })
        /** What the plan behind a profile has left (0.25): asked of its own program on the computer, which may take
         * seconds; [fresh] where a reading of the last minutes will not do. */
        fun usage(profile: String, fresh: Boolean = false) = command(64) {
            string(profile)
            flag(fresh)
        }
        /** The version of a profile's agent and the newest there is (0.26), or of Moonship itself by [VersionReading.MOONSHIP] (0.47); [fresh] where what was
         * read in the last hour will not do. Only of a computer that says it tells them ([UpdateAbility]): one of before ends the talk at it. */
        fun versions(profile: String, fresh: Boolean = false) = command(65) {
            string(profile)
            flag(fresh)
        }
        /** The updates that a computer keeps (0.42.2, tag 131), in the words of [UpdateBook]. */
        internal fun updates(vararg words: String) = said(131, words)
        /** What Moonship gives to the agents of a computer (0.43, tag 132), in the words of [AgentSetup.wishes]. */
        internal fun setup(vararg words: String) = said(132, words)

        private fun said(code: Int, words: Array<out String>, operation: String? = null): Request {
            val frame = Writer().apply {
                tag(code, words.size)
                words.forEach { blob(it.encodeToByteArray(throwOnInvalidSequence = true)) }
            }.frame()
            verify(frame.size <= 64 * 1024, Failure.Overflow)
            return Request(code, frame, null, null, null, operation)
        }
        internal fun present(id: Int, size: GridSize?, claim: Boolean) = command(42, id) {
            if (size != null) { flag(claim); grid(size) }
        }
    }
}
