package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRefusal
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Notices
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The list of one computer as 0.29 keeps it (part `sidebar`): rows put away (Done, Snoozed, Archived), workspaces muted,
 * the bell's list, and each workspace's pull request as its watcher last saw it. Only where the computer's Sidebar tells the
 * list ([com.bgnresearch.moonship.bridge.Sidebar.list]); a computer before 0.29 has the list as it was. */
internal class ListBoard(private val host: Computer) {
    private val book = ListBook { host.request(it) }
    val marks: ListMarks? get() = host.sidebar.list
    val able get() = marks != null && host.interactive
    var notices by mutableStateOf<Notices?>(null)
        private set
    /** How many notices are unread: the list's own count, of every kind this phone names (0.31), once it was read; else the
     * Sidebar's, which counts the six kinds of before 0.31. */
    val unread: Int get() = notices?.unread ?: marks?.unread ?: 0
    private var noticesRead = -1L
    /** Each workspace's pull request: number, state, checks (failing, running, passing, none), conflict. */
    val pulls = mutableStateMapOf<String, JSONObject>()
    private var pullsRead = -1L
    /** The project feet opened here: "done/ROOT", "snoozed/ROOT". */
    val open = mutableStateMapOf<String, Boolean>()

    fun mark(row: ListRow) = marks?.marks?.get(row)

    /** A row put away or brought back, said at the list's foot with Undo where there is one; the Core's words where it refused. */
    fun act(words: String, undo: (suspend ListBook.() -> Unit)?, work: suspend ListBook.() -> Unit) {
        host.scope.launch {
            try {
                book.work()
                ListFoot.say(words, undo?.let { back -> { host.scope.launch { try { book.back() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} } } })
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ListRefusal) {
                ListFoot.say(refused.words, null)
            } catch (error: Exception) {
                ListFoot.say((error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
                    ?: host.app.getString(error.failure().message()), null)
            }
        }
    }

    fun done(row: ListRow) = act(host.app.getString(R.string.list_marked_done), { restore(row) }) { done(row) }
    fun notDone(row: ListRow) = act(host.app.getString(R.string.list_not_done), { done(row) }) { restore(row) }
    fun snooze(row: ListRow, seconds: Long, until: String) =
        act(host.app.getString(R.string.list_snoozed_until, until), { restore(row) }) { snooze(row, seconds) }
    fun wake(row: ListRow) = act(host.app.getString(R.string.list_woken), null) { restore(row) }
    fun archive(workspace: String) = act(host.app.getString(R.string.list_archived), { restore(ListRow(workspace = workspace)) }) { archive(workspace) }
    fun restore(row: ListRow) = act(host.app.getString(R.string.list_restored), null) { restore(row) }
    fun mute(row: ListRow, on: Boolean) = act(host.app.getString(if (on) R.string.list_muted else R.string.list_unmuted), null) { mute(row, on) }

    /** The bell's list, read again only when its revision moved. */
    fun readNotices(force: Boolean = false) {
        val revision = marks?.notices ?: return
        if (!force && revision == noticesRead && notices != null) return
        noticesRead = revision
        host.scope.launch {
            notices = try { book.notices() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { notices }
        }
    }

    fun read(number: Long, read: Boolean) = act("", null) { if (read) read(number) else unread(number) }.also { noticesRead = -1 }
    fun readAll() = act(host.app.getString(R.string.bell_all_read), null) { readAll() }.also { noticesRead = -1 }

    /** What the watcher last saw of each workspace's pull request (`projects pulls`); asked with the list's revision. */
    fun readPulls(force: Boolean = false) {
        if (!able) return
        val revision = host.sidebar.projectsRevision
        if (!force && revision == pullsRead) return
        pullsRead = revision
        host.scope.launch {
            try {
                val answer = ProjectDirectory(host::request).answer("pulls")
                val list = answer.optJSONArray("pulls") ?: return@launch
                val seen = HashMap<String, JSONObject>()
                for (at in 0 until minOf(list.length(), 1024)) {
                    val pull = list.optJSONObject(at) ?: continue
                    val workspace = pull.optString("workspace").takeIf { it.isNotEmpty() } ?: continue
                    if ((pull.opt("number") as? Number)?.toLong()?.let { it > 0 } == true) seen[workspace] = pull
                }
                pulls.keys.retainAll(seen.keys)
                pulls.putAll(seen)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            }
        }
    }
}

/** What the list's foot says of the last thing done to it, with Undo where it can be undone; it goes after a while. */
internal object ListFoot {
    class Note(val words: String, val undo: (() -> Unit)?, val at: Long = System.currentTimeMillis())

    var note by mutableStateOf<Note?>(null)
    /** A row whose time to sleep is being chosen. */
    var snoozing by mutableStateOf<Pair<Computer, ListRow>?>(null)

    fun say(words: String, undo: (() -> Unit)?) {
        if (words.isNotEmpty()) note = Note(words, undo)
    }
}

/** The mark of a row of the list: a workspace made for a task by its id; an agent in a project's own folder by its Terminal;
 * an agent or a Helper of a task by its workspace; none for a heading or one on its way. */
internal fun Row.listRow(): ListRow? = when (this) {
    is TaskRow -> entry.workspace.id.takeIf { it.isNotEmpty() }?.let { ListRow(workspace = it) }
    is AgentRow -> if (entry.own) ListRow(terminal = agent.terminal) else entry.workspace.id.takeIf { it.isNotEmpty() }?.let { ListRow(workspace = it) }
    is HelperRow -> if (entry.own) helper.under?.let { ListRow(terminal = it) } else entry.workspace.id.takeIf { it.isNotEmpty() }?.let { ListRow(workspace = it) }
    else -> null
}

private val Row.signal: Signal?
    get() = when (this) {
        is TaskRow -> entry.signal
        is AgentRow -> agent.signal
        is HelperRow -> helper.signal
        else -> null
    }

/** A folded line at a project's foot: its rows marked Done, or snoozed, with how many; a press opens it. */
internal class AwayRow(key: String, val root: String, val kind: String, val count: Int, val open: Boolean, val hue: Int) : Row(key, 0)

/** The rows of one computer as the list shows them with 0.29's marks and the person's filter: what is archived is out; what is
 * Done or snoozed waits folded at its project's foot ([open] opens it); the filter keeps what needs the person (asks or
 * failed), what works, or what was looked at since [startOfDay]; [hideDone] leaves the Done line out, [hideEmpty] workspaces
 * without agents. Nothing changes where there are no marks and the filter is All. */
internal fun putAway(
    rows: List<Row>, marks: ListMarks?, now: Long, filter: String = "all", hideDone: Boolean = false, hideEmpty: Boolean = false,
    open: (String) -> Boolean = { false }, startOfDay: Long = 0,
): List<Row> {
    if (marks == null && filter == "all" && !hideEmpty) return rows
    val out = ArrayList<Row>(rows.size)
    var at = 0
    while (at < rows.size) {
        val heading = rows[at] as? ProjectRow
        if (heading == null) { out += rows[at]; at++; continue }
        var end = at + 1
        while (end < rows.size && rows[end] !is ProjectRow) end++
        val under = rows.subList(at + 1, end)
        at = end
        val kept = ArrayList<Row>()
        val done = ArrayList<Row>()
        val snoozed = ArrayList<Row>()
        for (row in under) {
            val key = row.listRow()
            val mark = key?.let { marks?.marks?.get(it) }
            if (hideEmpty && row is TaskRow && row.entry.agents.isEmpty()) continue
            if (hideEmpty && row is HelperRow && !row.entry.own && row.entry.agents.isEmpty()) continue
            when {
                mark?.put == ListMark.Put.Archived -> Unit
                mark?.put == ListMark.Put.Done -> done += row
                mark?.put == ListMark.Put.Snoozed && mark.until > now -> snoozed += row
                else -> kept += row
            }
        }
        // The filter: a task's name stays with an agent of it that is kept.
        val shown = if (filter == "all") kept else {
            fun holds(row: Row): Boolean = when (filter) {
                // A conversation its plan stopped needs the person only where nothing goes on without them.
                "needs" -> row.signal == Signal.Waiting || row.signal == Signal.Failed || row.signal == Signal.PlanNeedsYou
                "working" -> row.signal == Signal.Working || row.signal == Signal.Plan
                "today" -> row.listRow()?.let { (marks?.touched?.get(it) ?: 0) >= startOfDay } == true
                else -> true
            }
            val held = kept.filter { it is StartRow || holds(it) }.toMutableSet()
            for (row in kept) if (row is TaskRow && kept.any { it is AgentRow && it.entry === row.entry && it in held }) held += row
            for (row in kept) if (row is AgentRow && held.any { it is TaskRow && it.entry === row.entry && !row.entry.spreads }) held += row
            kept.filter { it in held }
        }
        val root = heading.entry.workspace.root
        val away = buildList {
            if (!hideDone && done.isNotEmpty()) {
                val opened = open("done/$root")
                add(AwayRow("d/$root", root, "done", done.size, opened, heading.entry.hue))
                if (opened) addAll(done)
            }
            if (snoozed.isNotEmpty()) {
                val opened = open("snoozed/$root")
                add(AwayRow("z/$root", root, "snoozed", snoozed.size, opened, heading.entry.hue))
                if (opened) addAll(snoozed)
            }
        }
        // A project stays in the list as it was; under a filter, only where something of it is kept.
        if (filter != "all" && shown.isEmpty() && away.isEmpty() && heading.sum == null) continue
        out += heading
        out += shown
        out += away
    }
    return out
}
