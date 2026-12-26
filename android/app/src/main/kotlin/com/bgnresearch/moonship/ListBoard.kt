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
    /** Each workspace's pull request: number, title, address, state, checks (failing, running, passing, none), conflict, review. */
    val pulls = mutableStateMapOf<String, JSONObject>()
    private var pullsRead = -1L
    /** The project feet opened here: "done/ROOT", "snoozed/ROOT". */
    val open = mutableStateMapOf<String, Boolean>()
    /** What was written for the name of a group and did not become it, for the next time that is asked: by its id, or the folder of the project it was to be for. */
    val names = HashMap<String, String>()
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
    /** [ofList]: it is about the list's rows, and stands over that where the list is beside something else. [lasts]: it says what goes on; [next]: what a person
     * does next; [update]: a newer Moonship would do it, and this leads to where it is brought up to date. */
    class Note(val words: String, val undo: (() -> Unit)?, val failed: Boolean = false, val ofList: Boolean = true, val still: () -> Boolean = { true },
        val lasts: Boolean = false, val next: Boolean = false, val update: (() -> Unit)? = null)

    var note by mutableStateOf<Note?>(null)
    /** A row whose time to sleep is being chosen on a clock. */
    var snoozing by mutableStateOf<Snoozing?>(null)
    /** What is given another name. */
    var renaming by mutableStateOf<Renaming?>(null)
    /** A tab whose row was asked to close it. */
    var closing by mutableStateOf<RowClosing?>(null)
    /** A group whose name is asked for. */
    var naming by mutableStateOf<NamingGroup?>(null)
    /** An agent that would lose something if it were put to sleep. */
    var losing by mutableStateOf<Losing?>(null)
    /** Nothing is asked. */
    val free get() = snoozing == null && renaming == null && closing == null && naming == null && losing == null

    /** [still]: whether what it says is still so. */
    fun say(words: String, undo: (() -> Unit)?, failed: Boolean = false, ofList: Boolean = true, still: () -> Boolean = { true }) {
        if (words.isNotEmpty()) note = Note(words, undo, failed, ofList, still)
    }

    /** That the Moonship of a computer is too old for what was asked. */
    fun older(words: String, update: () -> Unit) {
        note = Note(words, null, failed = true, update = update)
    }

    /** What goes on, for as long as [still] says so. */
    fun goes(words: String, still: () -> Boolean) {
        note = Note(words, null, still = still, lasts = true)
    }

    /** What was done, and with [next] what is left for a person to do. */
    fun done(words: String, next: Boolean, failed: Boolean = false) {
        note = Note(words, null, failed, next = next)
    }
}

/** What the list asks about one of its rows, and where the person was as it was asked. The row can leave the list meanwhile, so the question is
 * held apart from it. */
internal sealed class RowQuestion(val spot: Fleet.Spot, val host: Computer)

internal class Snoozing(spot: Fleet.Spot, host: Computer, val row: ListRow) : RowQuestion(spot, host)

/** A workspace or a tab that is given another name. */
internal class Renaming(spot: Fleet.Spot, host: Computer, val workspace: WorkspaceInfo? = null, val tab: Target? = null) : RowQuestion(spot, host)

/** The name of a [group], or of a new one for the project in the folder [root], where that was let go of on another one, [with] that. A name that was [refused] stands in the
 * field, with [why]. */
internal class NamingGroup(spot: Fleet.Spot, host: Computer, val group: String?, val root: String = "", val refused: String? = null, val why: String? = null, val with: String? = null) :
    RowQuestion(spot, host) {
    private val key = group ?: root
    /** What was written for it before and did not become its name, now or as it was asked last. */
    val written: String? = refused ?: host.board.names.remove(key)
    fun keep(name: String) { host.board.names[key] = name }
    /** What it is asked for is not in the list any more. A computer that is reached anew first tells what it has. */
    val gone get() = host.projects.known && host.projects.listing.let { if (group != null) it.groups.none { one -> one.id == group } else root !in it.projects || with != null && with !in it.projects }
    fun again(refused: String, why: String) = NamingGroup(spot, host, group, root, refused, why, with)
}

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

internal val Row.entry: Entry?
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
 * end of the list. The heading of a group stands over the first of its projects of which something is shown; folded it keeps in sight what
 * needs the person, each row under its project. */
internal fun putAway(
    rows: List<Row>, marks: ListMarks?, now: Long, filter: String = "all", hideDone: Boolean = false, hideEmpty: Boolean = false,
    open: (String) -> Boolean = { false }, startOfDay: Long = 0,
): List<Row> {
    // It needs the person now: it asks, it failed, or nothing goes on without them after its plan's stop.
    fun needs(row: Row) = row.signal == Signal.Waiting || row.signal == Signal.Failed || row.signal == Signal.PlanNeedsYou
    fun shows(row: Row): Boolean = when {
        hideEmpty && row.entry?.let { !it.own && it.agents.isEmpty() } == true -> false
        filter == "archived" -> row.put == ListMark.Put.Archived
        row.put == ListMark.Put.Archived -> false
        // One on its way is what the person asked for a moment ago.
        filter == "all" || row is StartRow -> true
        row.put != null && !(filter == "needs" && row.put == ListMark.Put.Snoozed && row.signal == Signal.Waiting) -> false
        filter == "needs" -> needs(row)
        filter == "working" -> row.signal == Signal.Working || row.signal == Signal.Plan
        filter == "today" -> row.listRow()?.let { (marks?.touched?.get(it) ?: 0) >= startOfDay } == true
        else -> true
    }
    val out = ArrayList<Row>(rows.size)
    val headed = HashSet<GroupRow>()
    val gone = ArrayList<Row>()
    val groups = HashMap<String, GroupRow>()
    var at = 0
    while (at < rows.size) {
        val heading = rows[at++]
        // That of a group waits for the first of its projects that is shown.
        if (heading is GroupRow) groups[heading.group.id] = heading
        else if (heading !is ProjectRow) out += heading
        if (heading !is ProjectRow) continue
        var end = at
        while (end < rows.size && rows[end] !is ProjectRow && rows[end] !is GroupRow) end++
        val under = (if (heading.sum != null) heading.under else rows.subList(at, end)).marked(marks, now)
        at = end
        if (heading.archived && filter != "archived") {
            if (filter != "all") continue
            gone += heading
            if (heading.sum == null) gone += under
            continue
        }
        val shown = if (heading.archived) under.toHashSet() else if (filter == "all") under.filterTo(HashSet(), ::shows) else kept(under, ::shows)
        if (filter != "all" && shown.isEmpty() && !heading.archived) continue
        val group = heading.entry.stand.under?.let { groups[it.id] }
        if (group != null && headed.add(group)) out += group
        if (group?.sum != null) {
            val asks = kept(under) { it in shown && (it.put == null || filter != "all") && if (it is StartRow) it.start.failure != null else needs(it) }
            val sight = (if (asks.isEmpty()) emptyList() else listOf(heading)) + if (heading.sum == null) under.filter { it in asks } else emptyList()
            group.sight += sight
            out += sight
            continue
        }
        // Right under the heading of a folded group nothing stands that it could be one of.
        if (group == null) heading.endsGroup = (out.lastOrNull { it is ProjectRow || it is GroupRow } as? ProjectRow)?.entry?.stand?.under != null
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
    // What is moved past another thing goes beside what is seen there.
    if (filter == "all") arranged(out)
    if (gone.isEmpty()) return out
    out += AwayRow(ARCHIVED, ARCHIVED, gone.count { it is ProjectRow }, open(ARCHIVED))
    return if (open(ARCHIVED)) out + gone else out
}

/** Those of a project's rows that [shows] names, with what they stand under: the agent a Helper hangs from, the name of a task. That name alone says nothing. */
private fun kept(rows: List<Row>, shows: (Row) -> Boolean): Set<Row> {
    val kept = rows.filterTo(HashSet(), shows)
    for (row in rows) if (row is HelperRow && row in kept) rows.firstOrNull { it is AgentRow && it.agent.terminal == row.helper.under }?.let(kept::add)
    for (row in rows) if (row is TaskRow) {
        if (rows.any { it !== row && it.entry === row.entry && it in kept }) kept += row else if (row.entry.spreads) kept -= row
    }
    return kept
}
