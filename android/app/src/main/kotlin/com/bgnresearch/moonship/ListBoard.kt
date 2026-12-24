package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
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
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The list of one computer as 0.29 keeps it (part `sidebar`): rows put away (Done, Snoozed, Archived), workspaces muted,
 * its notices, and each workspace's pull request as its watcher last saw it. Only where the computer's Sidebar tells the
 * list ([com.bgnresearch.moonship.bridge.Sidebar.list]); a computer before 0.29 has the list as it was. */
internal class ListBoard(private val host: Computer) {
    private val book = ListBook { host.request(it) }
    val noticeBook = NoticeBook(host, this, book)
    val marks: ListMarks? get() = host.sidebar.list
    val able get() = marks != null && host.interactive
    /** Each workspace's pull request: number, state, checks (failing, running, passing, none), conflict; and when that was asked, in seconds by
     * its computer's clock, 0 before it was told. */
    val pulls = mutableStateMapOf<String, JSONObject>()
    var pullsAt by mutableLongStateOf(0L)
        private set
    private var pullsRead = -1L
    /** The project feet opened here: "done/ROOT", "snoozed/ROOT". */
    val open = mutableStateMapOf<String, Boolean>()
    /** This computer's rows were once in the list with all that was to be known of them. From then on they stay there. */
    var whole by mutableStateOf(false)

    fun mark(row: ListRow) = marks?.marks?.get(row)
    fun muted(row: ListRow) = row.word in marks?.muted.orEmpty()

    private val acts = ListActs(book, { host.scope }) { error ->
        (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail ?: host.app.getString(error.failure().message())
    }

    fun act(words: String, undo: (suspend ListBook.() -> Unit)?, ended: (Boolean) -> Unit = {}, work: suspend ListBook.() -> Unit) =
        acts.act(words, undo, ended, work)

    fun done(row: ListRow, ended: (Boolean) -> Unit = {}) = act(host.app.getString(R.string.list_marked_done), { restore(row) }, ended) { done(row) }
    fun notDone(row: ListRow) = act(host.app.getString(R.string.list_not_done), { done(row) }) { restore(row) }
    fun snooze(row: ListRow, seconds: Long, until: String) =
        act(host.app.getString(R.string.list_snoozed_until, until), { restore(row) }) { snooze(row, seconds) }
    fun wake(row: ListRow) = act(host.app.getString(R.string.list_not_done), null) { restore(row) }
    fun archive(workspace: String) = act(host.app.getString(R.string.home_said_archived), { restore(ListRow(workspace = workspace)) }) { archive(workspace) }
    fun restore(row: ListRow) = act(host.app.getString(R.string.home_said_restored), null) { restore(row) }
    /** Puts the project in the folder [root] before the others for every device of its computer, or takes that back. The list shows where it went. */
    fun pinProject(root: String, on: Boolean) = act("", null) { arranges { pin(root, on) } }
    /** Takes a project out of the lists of every device with all that is in it, or brings it back. */
    fun archiveProject(root: String) = act(host.app.getString(R.string.home_said_archived), { arranges { archive(root, false) } }) { arranges { archive(root, true) } }
    fun restoreProject(root: String) = act(host.app.getString(R.string.home_said_restored), null) { arranges { archive(root, false) } }

    /** The list is read anew, whether that was done or not. */
    private suspend fun arranges(change: suspend ProjectDirectory.() -> Unit) = try {
        ProjectDirectory(host::request).change()
    } finally {
        host.scope.launch { host.projects.refresh(explicit = true) }
    }

    fun mute(row: ListRow, on: Boolean) = act(host.app.getString(if (on) R.string.list_muted else R.string.list_unmuted), { mute(row, !on) }) { mute(row, on) }

    /** What the watcher last saw of each workspace's pull request (`projects pulls`); asked with the list's revision. */
    fun readPulls(force: Boolean = false) {
        if (!able) return
        val revision = host.sidebar.projectsRevision
        if (!force && revision == pullsRead) return
        pullsRead = revision
        val asked = host.clockNow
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
                pullsAt = asked
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            }
        }
    }
}

/** Does to a computer's list what a person asked and says it at the list's foot, with Undo where there is a way back; where the computer
 * did not do it, [reason] or its own words. Undo is asked of it like anything else, so it says so too where that did not work. */
internal class ListActs(private val book: ListBook, private val scope: () -> CoroutineScope, private val reason: (Exception) -> String) {
    /** [ended] hears whether it was done. */
    fun act(words: String, undo: (suspend ListBook.() -> Unit)?, ended: (Boolean) -> Unit = {}, work: suspend ListBook.() -> Unit) {
        scope().launch {
            val refused = refusal(work)
            ended(refused == null)
            if (refused != null) ListFoot.say(refused, null, failed = true)
            else ListFoot.say(words, undo?.let { back -> { scope().launch { refusal(back)?.let { ListFoot.say(it, null, failed = true) } } } })
        }
    }

    private suspend fun refusal(work: suspend ListBook.() -> Unit): String? = try {
        book.work()
        null
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (refused: ListRefusal) {
        refused.words
    } catch (error: Exception) {
        reason(error)
    }
}

/** What there is to say of the last thing done to the list, with Undo where it can be undone, and what the list asks. The app's one line
 * over the foot takes the words from here and shows them. */
internal object ListFoot {
    /** [ofList]: it is about the list's rows, and stands over that where the list is beside something else. */
    class Note(val words: String, val undo: (() -> Unit)?, val failed: Boolean = false, val ofList: Boolean = true)

    var note by mutableStateOf<Note?>(null)
    /** A row whose time to sleep is being chosen on a clock. */
    var snoozing by mutableStateOf<Snoozing?>(null)
    /** What is given another name. */
    var renaming by mutableStateOf<Renaming?>(null)
    /** A tab whose row was asked to close it. */
    var closing by mutableStateOf<RowClosing?>(null)

    fun say(words: String, undo: (() -> Unit)?, failed: Boolean = false, ofList: Boolean = true) {
        if (words.isNotEmpty()) note = Note(words, undo, failed, ofList)
    }
}

/** What the list asks about one of its rows, and where the person was as it was asked. The row can leave the list meanwhile, so the question is
 * held apart from it. */
internal sealed class RowQuestion(val spot: Fleet.Spot, val host: Computer)

internal class Snoozing(spot: Fleet.Spot, host: Computer, val row: ListRow) : RowQuestion(spot, host)

/** A workspace or a tab that is given another name. */
internal class Renaming(spot: Fleet.Spot, host: Computer, val workspace: WorkspaceInfo? = null, val tab: Target? = null) : RowQuestion(spot, host)

/** A tab that is to be closed. */
internal class RowClosing(spot: Fleet.Spot, host: Computer, val intent: CloseIntent) : RowQuestion(spot, host)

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

private val Row.entry: Entry?
    get() = when (this) {
        is ProjectRow -> entry
        is TaskRow -> entry
        is AgentRow -> entry
        is HelperRow -> entry
        else -> null
    }

/** A folded line at a project's foot: its rows marked Done, or snoozed, with how many; a press opens it. At the end of the list it is that of the computer's
 * archived projects. */
internal class AwayRow(key: String, val kind: String, val count: Int, val open: Boolean) : Row(key, 0)

/** By what the line of the archived projects is opened. */
internal const val ARCHIVED = "archived"

/** Its project was taken out of the list with all that is in it. */
internal val Row.archived get() = entry?.stand?.archived == true

/** Where [row] is put away at [now]; a sleep whose time is over holds no more. */
internal fun ListMarks.put(row: ListRow, now: Long): ListMark.Put? = marks[row]?.takeIf { it.put != ListMark.Put.Snoozed || it.until > now }?.put

/** The rows with where each is put away, all in their places: what a search found is seen wherever it was put. */
internal fun List<Row>.marked(marks: ListMarks?, now: Long): List<Row> = onEach { row ->
    row.put = row.listRow()?.let { marks?.put(it, now) }
}

/** The rows of one computer as the list shows them, with the marks the computer keeps and the person's filter.
 *
 * What is archived is out; what is snoozed or Done waits folded at its project's foot, where [open] opens it. A filter shows what it
 * names and nothing that was put away: what needs the person (it asks, it failed; a question that sleeps too), what works, what was
 * looked at since [startOfDay], or the archived ones. A project has no heading then without a row that is shown. [hideDone] leaves the
 * Done line out, [hideEmpty] workspaces without agents. A project that was archived itself is one of those that wait under one line at the
 * end of the list. */
internal fun putAway(
    rows: List<Row>, marks: ListMarks?, now: Long, filter: String = "all", hideDone: Boolean = false, hideEmpty: Boolean = false,
    open: (String) -> Boolean = { false }, startOfDay: Long = 0,
): List<Row> {
    fun shows(row: Row): Boolean = when {
        hideEmpty && row.entry?.let { !it.own && it.agents.isEmpty() } == true -> false
        filter == "archived" -> row.put == ListMark.Put.Archived
        row.put == ListMark.Put.Archived -> false
        // One on its way is what the person asked for a moment ago.
        filter == "all" || row is StartRow -> true
        row.put != null && !(filter == "needs" && row.put == ListMark.Put.Snoozed && row.signal == Signal.Waiting) -> false
        // A conversation its plan stopped needs the person only where nothing goes on without them.
        filter == "needs" -> row.signal == Signal.Waiting || row.signal == Signal.Failed || row.signal == Signal.PlanNeedsYou
        filter == "working" -> row.signal == Signal.Working || row.signal == Signal.Plan
        filter == "today" -> row.listRow()?.let { (marks?.touched?.get(it) ?: 0) >= startOfDay } == true
        else -> true
    }
    val out = ArrayList<Row>(rows.size)
    val gone = ArrayList<Row>()
    var at = 0
    while (at < rows.size) {
        val heading = rows[at] as? ProjectRow
        if (heading == null) { out += rows[at++]; continue }
        var end = at + 1
        while (end < rows.size && rows[end] !is ProjectRow) end++
        val under = (if (heading.sum != null) heading.under else rows.subList(at + 1, end)).marked(marks, now)
        at = end
        if (heading.archived && filter != "archived") {
            if (filter != "all") continue
            gone += heading
            if (heading.sum == null) gone += under
            continue
        }
        val shown = if (heading.archived) under.toHashSet() else under.filterTo(HashSet(), ::shows)
        if (filter != "all") {
            // What a row stands under comes with it: the agent a Helper hangs from, the name of a task. That name alone says nothing.
            for (row in under) if (row is HelperRow && row in shown) under.firstOrNull { it is AgentRow && it.agent.terminal == row.helper.under }?.let(shown::add)
            for (row in under) if (row is TaskRow) {
                if (under.any { it !== row && it.entry === row.entry && it in shown }) shown += row else if (row.entry.spreads) shown -= row
            }
            if (shown.isEmpty() && !heading.archived) continue
        }
        out += heading
        if (heading.sum != null) continue
        out += under.filter { it in shown && (it.put == null || filter != "all") }
        if (filter != "all") continue
        val root = heading.entry.workspace.root
        for ((put, kind) in listOf(ListMark.Put.Snoozed to "snoozed", ListMark.Put.Done to "done")) {
            val away = under.filter { it in shown && it.put == put }
            if (away.isEmpty() || put == ListMark.Put.Done && hideDone) continue
            val opened = open("$kind/$root")
            // As many as were put away: a task once, however many agents it has.
            out += AwayRow("$kind/$root", kind, away.mapNotNull { it.listRow() }.distinct().size, opened)
            if (opened) out += away
        }
    }
    if (gone.isEmpty()) return out
    out += AwayRow(ARCHIVED, ARCHIVED, gone.count { it is ProjectRow }, open(ARCHIVED))
    return if (open(ARCHIVED)) out + gone else out
}
