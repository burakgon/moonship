package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Coming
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
    /** This computer's rows were once in the list with all that was to be known of them. From then on they stay there. */
    var whole by mutableStateOf(false)

    fun mark(row: ListRow) = marks?.marks?.get(row)
    /** Words wait in the field of [terminal] that were not sent, as its chat says. */
    fun drafts(terminal: Int) = marks?.says?.drafts?.contains(terminal) == true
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
    /** An agent that would lose something if it were put to sleep. */
    var losing by mutableStateOf<Losing?>(null)
    /** Nothing is asked. */
    val free get() = snoozing == null && renaming == null && closing == null && losing == null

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

/** A workspace or a tab that is given another name in place of [name]. */
internal class Renaming(spot: Fleet.Spot, host: Computer, val workspace: WorkspaceInfo? = null, val tab: Target? = null, val name: String = workspace?.name.orEmpty()) : RowQuestion(spot, host)

/** A tab that is to be closed. */
internal class RowClosing(spot: Fleet.Spot, host: Computer, val intent: CloseIntent) : RowQuestion(spot, host)

/** What is put away, snoozed and muted with a row of the list, by what its computer keeps of that: a piece of work by its id, with all that stands under it; an agent in a project's
 * own folder or without a project by its Terminal, and a Helper by that of its agent; none for a heading or one on its way. [whole]: all of the work that such an agent was opened
 * with was, before each of them had a row, and comes back so. */
internal fun Row.listRow(whole: Boolean = this.whole): ListRow? {
    if (whole || entry?.each == false) return work
    return when (this) {
        is AgentRow -> ListRow(terminal = agent.terminal)
        is HelperRow -> helper.under?.let { ListRow(terminal = it) }
        else -> null
    }
}

/** All of the work that a row is in or of; none for a project's own folder, and without a project. */
private val Row.work: ListRow? get() = entry?.takeIf { !it.own }?.workspace?.id?.takeIf { it.isNotEmpty() }?.let { ListRow(workspace = it) }

/** By what a row is muted: by itself, but where all of the work it is in was. */
internal fun Row.muting(muted: (ListRow) -> Boolean): ListRow? = work?.takeIf(muted) ?: listRow(whole = false)

internal val Row.entry: Entry?
    get() = when (this) {
        is TaskRow -> entry
        is AgentRow -> entry
        is HelperRow -> entry
        is FolderRow -> entry
        else -> null
    }

/** The workspace whose pull request a row tells: the project's own folder on its heading while that is open, and work in a folder of its own. Work that shares the project's
 * folder has the same one, which is told once. */
internal val Row.pulls: WorkspaceInfo?
    get() = when (this) {
        is ProjectRow -> block.own?.workspace?.takeIf { open == true }
        is TaskRow -> entry.workspace.takeIf { it.apart }
        else -> null
    }

/** A folded line at the foot of an open project: its rows marked Done, or snoozed, with how many; a press opens it. At the end of the list it is that of the archived
 * projects. [front]: what is in front is among those. */
internal class AwayRow(computer: String, key: String, val kind: String, val count: Int, val open: Boolean, val front: Boolean = false) : Row(computer, key, depth = if (kind == ARCHIVED) 0 else 1)

/** By what the line of the archived projects is opened. */
internal const val ARCHIVED = "archived"

/** Where [row] is put away at [now]; a sleep whose time is over holds no more. */
internal fun ListMarks.put(row: ListRow, now: Long): ListMark.Put? = marks[row]?.takeIf { it.put != ListMark.Put.Snoozed || it.until > now }?.put

/** What the list is to show: what a person chose in its head, and what they typed to find something. */
internal data class ListChoice(
    /** "all", or what needs the person, works, was written in today, or is archived. */
    val filter: String = "all",
    /** No line of what is Done. */
    val hideDone: Boolean = false,
    /** No workspace without an agent. */
    val hideEmpty: Boolean = false,
    val query: String = "",
    /** One computer alone, by its id. */
    val only: String? = null,
) {
    /** All there is, each project with its drawer. */
    val whole get() = filter == "all" && query.isEmpty()
}

/** Where a piece was put away, with all of its work or by itself, and says so to its rows. */
private fun Block.put(piece: Piece, now: Long): ListMark.Put? {
    val first = piece.rows.first()
    fun put(row: ListRow?) = row?.let { stock.sidebar.list?.put(it, now) }
    val all = put(first.listRow(whole = true))
    for (row in piece.rows) {
        row.whole = all != null
        row.put = all ?: put(first.listRow(whole = false))
    }
    return first.put
}

/** The pieces that have a place in the list: not what was put away, nor what the person has it leave out. */
private fun Block.placed(now: Long, hideEmpty: Boolean) = pieces.filter { put(it, now) == null && !(hideEmpty && it.empty) }

/** A project as [Order] is told of it, with those of its [pieces] that count. What was put away does not, and neither do the shells that went with it. */
private fun Block.told(pieces: List<Piece>, now: Long, stood: Long? = null): Order.Told {
    val there = entries.filter { it.own || stock.sidebar.list?.put(ListRow(workspace = it.workspace.id), now) == null }
    return Order.Told(key, time.wrote, pieces.map { it.line() }, pinned, there.maxOfOrNull { it.shells } ?: 0, stood)
}

/** The projects as [Order] is told of them. Where a computer has yet to tell what another start of its Moonship has there, they keep their places. */
internal fun told(blocks: List<Block>, now: Long, hideEmpty: Boolean = false): List<Order.Told> {
    val stood = blocks.mapNotNull { it.stock.before }.distinct().flatMap { told(it.blocks(), now, hideEmpty) }.associate { it.key to it.place.wrote }
    return blocks.filterNot { it.archived }.map { it.told(it.placed(now, hideEmpty), now, stood[it.key]) }
}

/** The list of all computers from the top down, as [shown] has its order and its drawers: each project, and under one that is open what goes on in it, the line of its older rows,
 * and folded at its foot what is snoozed or Done, where [open] opens that. What is archived is out; a project that is so waits with the others under one line at the end.
 *
 * A filter shows what it names and nothing that was put away, under its project, whatever drawer is shut: what needs the person (it asks, it failed; a question that sleeps too),
 * what works, what was written in since [startOfDay], or what is archived. So does a search: of a project that is found, by the name of its computer too, all there is.
 *
 * With [several] computers every project says which one it is on, that of the one here too. */
internal fun listRows(blocks: List<Block>, shown: List<Order.Shown>, now: Long, choice: ListChoice = ListChoice(), several: Boolean = false, startOfDay: Long = 0,
    open: (String) -> Boolean = { false }): List<Row> {
    fun on(block: Block) = if (!several || choice.only != null) null else if (block.stock.here) ProjectRow.On.Here else ProjectRow.On.There
    fun heading(block: Block, open: Boolean?, pieces: List<Piece>, one: Order.Shown? = null, rows: List<Row> = emptyList()): Row {
        val lost = block.stock.lost
        if (block.coming != null) return ComingRow(block, block.coming, if (lost) Signal.None else block.coming.signal, if (lost) Said() else block.coming.line, on(block))
        val sum = if (open == false) block.sum(pieces) else null
        // What is in an open one says itself how long ago it was, but for a shell.
        val place = one?.place ?: block.told(pieces, now).place
        val time = place.wrote.takeIf { it > 0 && (open != true || place.untold) && (sum == null || sum.signal == Signal.None) }
        val front = one != null && block.pieces.any { it.front && it.rows.first().put == ListMark.Put.Archived && it.rows.none(rows::contains) }
        return ProjectRow(block, open, sum, block.leads(pieces), time, on(block), front)
    }
    val out = ArrayList<Row>()
    val by = blocks.filter { choice.only == null || it.stock.id == choice.only }.associateBy { it.key }
    for (block in by.values) for (piece in block.pieces) block.put(piece, now)
    val listed = shown.mapNotNull { one -> by[one.key]?.let { it to one } }
    val archived = by.values.filter { it.archived }
    if (!choice.whole) {
        for ((block, one) in listed + archived.map { it to null }) {
            val place = one?.rows.orEmpty().withIndex().associate { (at, key) -> key to at }
            val pieces = block.pieces.sortedWith(compareBy({ place[it.key] ?: Int.MAX_VALUE }, { if (it.key in place) 0 else -it.time.wrote }))
            val rows = if (choice.query.isNotEmpty()) block.found(choice.query, pieces) else {
                val named = choice.names(block)
                pieces.flatMap { piece -> piece.kept { choice.shows(block, piece, it, startOfDay) } }.takeIf { it.isNotEmpty() || named }
            }
            if (rows == null) continue
            out += heading(block, true, pieces, one, rows)
            out += rows
        }
        return out
    }
    for ((block, one) in listed) {
        val pieces = block.pieces.associateBy { it.key }
        val there = one.rows.mapNotNull(pieces::get)
        val away = listOf(ListMark.Put.Snoozed to "snoozed", ListMark.Put.Done to "done").mapNotNull { (put, kind) ->
            val those = block.pieces.filter { it.rows.first().put == put && !(choice.hideEmpty && it.empty) }
            if (those.isEmpty() || put == ListMark.Put.Done && choice.hideDone) null else kind to those.sortedByDescending { it.time.wrote }
        }
        // The shells of a computer that stands alone without Moonship are all there is, and nothing to be folded.
        val bare = block.stock.bare && !several
        val opened = one.open || block.coming != null || bare
        out += heading(block, opened.takeIf { there.isNotEmpty() || away.isNotEmpty() }, there, one)
        if (!opened) continue
        val older = if (bare) 0 else one.older
        out += there.dropLast(older).flatMap { it.rows }
        if (older > 0) out += OlderRow(block, older)
        for ((kind, those) in away) {
            val key = "$kind/${block.root}"
            val unfolded = open("${block.stock.id}/$key")
            // As many as were put away: a piece of work once, however many agents it has.
            out += AwayRow(block.stock.id, key, kind, those.size, unfolded, those.any { it.front })
            if (unfolded) out += those.flatMap { it.rows }
        }
    }
    if (archived.isEmpty()) return out
    out += AwayRow("", ARCHIVED, ARCHIVED, archived.size, open("/$ARCHIVED"), archived.any { block -> block.pieces.any { it.front } })
    if (open("/$ARCHIVED")) for (block in archived) {
        val unfolded = open("$ARCHIVED/${block.key}")
        out += heading(block, unfolded.takeIf { block.pieces.isNotEmpty() }, block.pieces)
        if (unfolded) out += block.pieces.flatMap { it.rows }
    }
    return out
}

/** Whether a filter names the project itself, whatever is in it: one that was archived, or one on its way that goes on or wants the person. */
private fun ListChoice.names(block: Block) = when (filter) {
    "archived" -> block.archived
    "needs" -> !block.stock.lost && block.coming?.signal?.wants == true
    "working" -> !block.stock.lost && block.coming?.signal == Signal.Working
    else -> false
}

private fun ListChoice.shows(block: Block, piece: Piece, row: Row, startOfDay: Long): Boolean = when {
    hideEmpty && piece.empty -> false
    filter == "archived" -> row.put == ListMark.Put.Archived || block.archived
    row.put == ListMark.Put.Archived || block.archived -> false
    // One on its way is what the person asked for a moment ago.
    row is StartRow -> true
    row.put != null && !(filter == "needs" && row.put == ListMark.Put.Snoozed && row.signal == Signal.Waiting) -> false
    // It needs the person now: it asks, it failed, or nothing goes on without them after its plan's stop.
    filter == "needs" -> row.signal.wants && row.signal != Signal.Done
    filter == "working" -> row.signal == Signal.Working || row.signal == Signal.Plan
    // That they looked at it is no use of it.
    else -> piece.time.wrote >= startOfDay
}

/** How a project on its way goes, where no chat of its own says it. That a person stopped it is no failure. */
private val Coming.signal get() = when {
    stopped -> Signal.None
    state == Coming.State.Failed -> Signal.Failed
    terminal != null -> Signal.None
    goes -> Signal.Working
    else -> Signal.Waiting
}

private val Coming.line get() = when {
    stopped -> Said(word = R.string.turn_stopped)
    state == Coming.State.Failed -> Said(why)
    terminal == null && state == Coming.State.Trust -> Said(word = R.string.home_trust)
    else -> Said()
}
