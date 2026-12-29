package com.bgnresearch.moonship.bridge

sealed interface Reply {
    data class Opened(val id: Int) : Reply
    data object Done : Reply
    data class Failed(val reason: String) : Reply
    class Output(val data: ByteArray) : Reply
    data class Exited(val status: Int) : Reply
    data class Attached(val columns: Int, val rows: Int, val length: Long) : Reply
    class Scroll(val top: Long, val start: Long, val end: Long, val data: ByteArray) : Reply
    /** The rows of a taller screen of the same program, without what is linked and drawn in them. */
    class Above(val columns: Int, val rows: Int, val data: ByteArray) : Reply
    data class Numbered(val first: Long) : Reply
    data class Layout(val sidebar: Sidebar) : Reply
    data class Info(val facts: Facts) : Reply
    data class Foreground(val program: String, val running: Boolean) : Reply
    data class Restored(val ids: List<Int>) : Reply
    data class Match(val hit: SearchHit?) : Reply
    data class Text(val text: String) : Reply
    data class Moved(val position: Position, val start: Long) : Reply
    data class Turns(val items: List<Turn>) : Reply
    class Project(val data: ByteArray) : Reply

    companion object {
        internal fun decode(frame: ByteArray): Reply = with(Reader(frame)) {
            when (byte()) {
                1 -> Opened(id())
                3 -> Done
                4 -> Failed(string())
                6 -> Output(blob())
                7 -> Exited(int())
                8 -> {
                    val packed = int()
                    val columns = packed ushr 16
                    val rows = packed and 65535
                    val length = long()
                    verify(columns in 1..1024 && rows in 1..512 && length in 0L..(256L * MIB))
                    Attached(columns, rows, length)
                }
                11 -> {
                    val top = row()
                    val start = row()
                    val end = row()
                    verify(top in start..end)
                    Scroll(top, start, end, blob())
                }
                12 -> Numbered(row())
                13 -> Layout(sidebar())
                14 -> Info(facts())
                15 -> Foreground(string(), flag())
                16 -> Restored(ids())
                17 -> Match(if (flag()) SearchHit(position(), position(), int(), int()) else null)
                18 -> Text(string())
                19 -> {
                    val p = position()
                    val start = row()
                    verify(start <= p.row && p.column < 1024)
                    Moved(p, start)
                }
                22 -> Turns(List(count(limit = 64)) { turn() })
                28 -> {
                    val packed = int()
                    val columns = packed ushr 16
                    val rows = packed and 65535
                    verify(columns in 1..1024 && rows in 1..512)
                    Above(columns, rows, blob())
                }
                else -> throw LinkException(Failure.Invalid)
            }
        }
    }
}

private fun Reader.facts(): Facts {
    val id = id()
    val title = string()
    val program = string()
    val ended = flag()
    val code = int()
    val status = string()
    val kind = string()
    // How it stands with sleep is told in the place of the exit status, which a program that runs has not, and what goes with that in the
    // place of its kind: a phone of before reads neither there. Only a question needs its kind, and says enough itself.
    val sleep = !ended && code != 0
    val asks = status == "blocked"
    val base = Facts(
        id, title, program, if (ended) code else null,
        status, if (sleep && !asks) "" else kind, string(), string(), long(),
        inferred = remaining > 0 && flag(),
        folder = if (remaining > 0) string() else "",
        name = if (remaining > 0) string() else "",
        conversation = remaining > 0 && flag(),
        sleep = if (sleep) Sleep.of(code) else Sleep.None,
        sleepSays = if (!sleep) "" else if (asks) Sleep.ASKS else kind,
    )
    if (remaining == 0) return base
    val questions = int()
    val revision = long()
    verify(questions in 1..128 && revision != 0L)
    // What is asked, in words, where the computer tells them (0.52).
    val told = remaining >= 8
    val elsewhere = told && int() == 1
    return base.copy(openAsyncQuestions = questions, questionRevision = revision, elsewhere = elsewhere, asksFor = if (told) string() else "")
}

private fun Reader.pane(depth: Int): Pane {
    verify(depth <= 64)
    val kind = int()
    if (kind == 0) return Pane.Terminal(id())
    val n = count(stride = 16)
    verify(kind in 1..2 && n >= 2)
    val weights = ArrayList<Long>(n)
    val children = List(n) {
        val child = pane(depth + 1)
        weights.add(long().also { verify(it > 0) })
        child
    }
    return Pane.Split(kind == 1, children, weights)
}

private fun Reader.sidebar(): Sidebar {
    val source = List(count(stride = 8)) { pane(0) }
    val ids = HashSet<Int>()
    for (row in source) for (id in row.ids) verify(ids.add(id) && ids.size <= 65536)
    val pins = ids().toSet()
    val unseen = ids().toSet()
    val parents = mutableMapOf<Int, Int>()
    repeat(count(stride = 8)) {
        val child = id()
        val parent = id()
        verify(child > parent && child in ids && parent in ids && parents.put(child, parent) == null)
    }
    val rows = source.filterNot { it is Pane.Terminal && it.id in parents }
    val focused = int()
    val inbox = if (remaining > 0) long() else 0
    // The chats follow both revisions: 0.18 writes them whenever it has a chat.
    val both = remaining >= 8
    val projects = if (both) long() else 0
    val chats = if (both && remaining >= 4) chats(ids) else emptyMap()
    // 0.19 names the conversations that go on in their Terminals after the chats, and counts them also when there are none.
    val follows = both && remaining >= 4
    val talks = if (follows) talks(ids - chats.keys) else emptyMap()
    // 0.24 tells since when each agent is as it is, and then its own clock.
    val since = HashMap<Int, Long>()
    val timed = follows && remaining > 0
    val clock = if (timed) {
        repeat(count(stride = 12)) {
            val terminal = int()
            val second = long()
            // One that is not in the list was closed meanwhile: no reason to refuse the rest.
            if (terminal in ids) since[terminal] = second
        }
        long()
    } else 0L
    // 0.25 names the Terminals started through another profile than their agent's own. What comes after that is left
    // unread.
    val profiles = HashMap<Int, String>()
    if (timed && remaining > 0) repeat(count(stride = 8)) {
        val terminal = int()
        val profile = string(256)
        if (terminal in ids) verify(profile.isNotEmpty() && profiles.put(terminal, profile) == null)
    }
    // 0.26 tells whether the computer is kept awake; 0.29 tells the list after it, and the flag again at the end. A tail
    // that does not read leaves what came before it as it is.
    val list = if (timed && remaining >= 4) {
        int()
        try { listMarks(ids) } catch (_: LinkException) { null } catch (_: java.nio.BufferUnderflowException) { null }
    } else null
    val ending = Ending()
    if (list != null) try { ending(ending) } catch (_: LinkException) { } catch (_: java.nio.BufferUnderflowException) { }
    val sidebar = Sidebar(
        rows, pins, unseen, parents, if (focused > 0) focused - 1 else null,
        inboxRevision = inbox,
        projectsRevision = projects,
        chats = chats,
        talks = talks,
        follows = follows,
        since = since,
        clock = clock,
        profiles = profiles,
        list = list?.copy(wrote = ending.wrote, says = ending.says),
        updates = ending.updates,
    )
    verify(sidebar.ordered.size == ids.size)
    return sidebar
}

/** What 0.29 tells after the awake flag, forward in its order; none where nothing follows the flag. */
private fun Reader.listMarks(terminals: Set<Int>): ListMarks? {
    if (remaining < 4) return null
    val workspaces = HashMap<Int, String>()
    repeat(count(stride = 8)) {
        val terminal = int()
        val workspace = string(256)
        if (terminal in terminals) workspaces[terminal] = workspace
    }
    fun row(): ListRow? = when (int()) {
        0 -> ListRow(workspace = string(256))
        1 -> ListRow(terminal = int())
        else -> null
    }
    val marks = HashMap<ListRow, ListMark>()
    repeat(count(stride = 25)) {
        val row = row() ?: throw LinkException(Failure.Invalid)
        val put = ListMark.Put.entries.getOrNull(int())
        val until = long()
        val at = long()
        val why = ListMark.Why.entries.getOrNull(int()) ?: ListMark.Why.Person
        if (put != null) marks[row] = ListMark(put, until, at, why)
    }
    val muted = List(count(stride = 4)) { string(256) }.toSet()
    val touched = HashMap<ListRow, Long>()
    repeat(count(stride = 16)) {
        val row = row() ?: throw LinkException(Failure.Invalid)
        touched[row] = long()
    }
    val notices = if (remaining >= 12) long() else 0
    val unread = if (remaining >= 4) int().coerceIn(0, 1_000_000) else 0
    // What does not read leaves the rest of the list as it is; what comes behind it cannot be found then.
    val plans = try { plans(terminals) } catch (_: LinkException) { leave(); emptyMap() } catch (_: java.nio.BufferUnderflowException) { leave(); emptyMap() }
    return ListMarks(workspaces, marks, muted, touched, notices, unread, plans)
}

/** What stands at the very end, as far as it was read. */
private class Ending(var updates: List<UpdateEntry> = emptyList(), var wrote: WroteTimes? = null, var says: RowsSaid? = null)

/** The updates that the computer keeps (0.42.2), then when a person wrote in what the list shows (0.50), and lines that say something of a row (0.51). Before them come the Helpers that a chat
 * shows and the agents asleep, both told in other ways too. Each part is there only where it or one behind it holds something, and the awake flag closes
 * it. One that does not read whole is not told, and what comes behind it cannot be found then. */
private fun Reader.ending(told: Ending) {
    if (remaining < 8) return
    int()
    repeat(count(stride = 8)) { int(); blob() }
    int()
    if (remaining < 4) return
    repeat(count(stride = 12)) { int(); long() }
    int()
    if (remaining < 4) return
    told.updates = UpdateEntry.book(string(MIB))
    int()
    if (remaining < 8) return
    told.wrote = wrote()
    int()
    if (remaining >= 8) told.says = said()
}

/** A line for each thing that is said of a row: its first word says what. One that only a later version knows is read past. */
private fun Reader.said(): RowsSaid {
    val drafts = HashSet<Int>()
    repeat(count(stride = 4)) {
        val words = string(4096).split(' ')
        if (words[0] == "draft") words.getOrNull(1)?.toIntOrNull()?.let(drafts::add)
    }
    return RowsSaid(drafts)
}

/** Each thing a person writes in, by what it is and its name there, with when they last did and when they last looked at it. A kind that only a later
 * version knows is read past. */
private fun Reader.wrote(): WroteTimes {
    val workspaces = HashMap<String, Wrote>()
    val terminals = HashMap<Int, Wrote>()
    val projects = HashMap<String, Wrote>()
    repeat(count(stride = 24)) {
        val kind = int()
        val key = string(4096)
        val at = Wrote(long().coerceAtLeast(0), long().coerceAtLeast(0))
        when (kind) {
            0 -> workspaces[key] = at
            1 -> key.toIntOrNull()?.let { terminals[it] = at }
            2 -> projects[key] = at
        }
    }
    return WroteTimes(workspaces, terminals, projects)
}

/** Each Terminal whose conversation waits for its plan (`layout.rs`, `PlanStop::write`): its number, its way's word, the
 * time (0 for none) and its limit's name. The awake flag ends the answer after them: a Core that tells none of them ends
 * with that flag alone, four bytes that are no count. One of a way not known here is read past, as is one not listed. */
private fun Reader.plans(terminals: Set<Int>): Map<Int, PlanStop> {
    if (remaining < 8) return emptyMap()
    // Each takes 24 bytes at least: its number, its way's word with its length, the time and its name's length.
    val count = int().also { verify(it in 0..(remaining - 4) / 24) }
    val plans = HashMap<Int, PlanStop>()
    repeat(count) {
        val terminal = int()
        val case = PlanStop.Case.named(string(256))
        val until = long()
        val limit = string(256)
        if (case != null && terminal in terminals) plans[terminal] = PlanStop(case, until.coerceAtLeast(0), PlanStop.called(limit))
    }
    return plans
}

/** After the revisions, 0.18 names the Terminals that hold a chat. Ids
 * outside this list are refused, a chat id is 1 to 64 letters and digits. */
private fun Reader.chats(terminals: Set<Int>): Map<Int, String> {
    val n = count(stride = 8)
    val chats = HashMap<Int, String>(n)
    repeat(n) {
        val terminal = id()
        val chat = string(64)
        verify(terminal in terminals && chat.isNotEmpty() && chat.all { it.isLetterOrDigit() && it.code < 128 })
        chats[terminal] = chat
    }
    return chats
}

/** Each Terminal once, with the session its agent told. */
private fun Reader.talks(terminals: Set<Int>): Map<Int, String> {
    val n = count(stride = 8)
    val talks = HashMap<Int, String>(n)
    repeat(n) {
        val terminal = id()
        val session = string()
        verify(terminal in terminals && session.isNotEmpty() && talks.put(terminal, session) == null)
    }
    return talks
}

private fun Reader.turn(): Turn {
    val id = string()
    val terminal = int()
    val number = int()
    val depth = int()
    val flags = int()
    val parent = int()
    val agent = string()
    val model = string()
    val task = flag()
    val question = string()
    val key = string()
    val folder = string()
    val state = Turn.State.entries.getOrNull(int()) ?: throw LinkException(Failure.Invalid)
    return Turn(
        id, terminal, number, depth,
        isUser = flags and 1 != 0, unread = flags and 2 != 0,
        ran = flags and 4 != 0, shortened = flags and 8 != 0,
        parent, agent, model, task, question, key, state, answer = string(), folder = folder,
    )
}
