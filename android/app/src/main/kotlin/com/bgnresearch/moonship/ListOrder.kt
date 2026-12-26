package com.bgnresearch.moonship

import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull

/* The order a person gives a computer's list, and the groups there: the computer keeps both for every window and phone (`crates/moonship/src/projects/order.rs`).
 * One change names what a thing is put beside and never a whole order, so that what two people move at once both stays. */

/** What a row of the list can be moved past, one step up and one step down. */
internal class Steps(val up: Row?, val down: Row?)

/** What a person moves with a row, by what its computer knows it by: a project by its folder, a group and a workspace by their ids. */
internal val Row.thing: String?
    get() = when (this) {
        is GroupRow -> group.id
        is ProjectRow -> entry.workspace.root.takeIf { saved }
        is TaskRow -> entry.workspace.id.takeIf { it.isNotEmpty() }
        else -> null
    }

/** Among what stands what stands by itself: the groups, and the projects of none. */
internal val ALONE = listOf<String?>("alone")
/** And the projects of one [group]. */
internal fun among(group: String) = listOf<String?>("group", group)

/** Tells each of the [rows] what it can be moved past: what stands beside it there. A project of a group moves among that group's, one that is pinned among the pinned
 * ones of its group or of none, any other among what stands by itself, over a whole group and never into it, and so does a group; a workspace moves among those of its
 * project, and an agent among those of its workspace that are pinned as it is, the tabs of a Split together. What a pinned Terminal puts in its place stays there, and so
 * does what still stands under a folded group. */
internal fun arranged(rows: List<Row>) {
    val folded = rows.filter { it is GroupRow && it.sum != null }.map { it.thing }
    // What stands in one row with it goes by the same words.
    fun row(of: Row): List<String?>? {
        if (of is GroupRow) return ALONE
        val entry = of.entry ?: return null
        val stand = entry.stand
        return when {
            stand.archived || of.put != null || stand.under?.id in folded -> null
            of is AgentRow -> of.agent.tab?.let { listOf("tab", entry.workspace.id, entry.workspace.folder, of.agent.pinned.toString()) }
            of.thing == null -> null
            of is TaskRow -> if (entry.pinned) null else listOf("work", entry.workspace.root)
            stand.top == Stand.Top.Terminal -> null
            stand.top == Stand.Top.Pinned -> listOf("pinned", stand.group?.id)
            else -> stand.group?.let { among(it.id) } ?: ALONE
        }
    }
    for (row in rows) row.among = row(row)
    for ((name, beside) in rows.groupBy { it.among }) if (name != null) beside.forEachIndexed { at, row ->
        fun other(one: Row) = one !is AgentRow || one.agent.tab != (row as AgentRow).agent.tab
        row.steps = Steps(beside.subList(0, at).lastOrNull(::other), beside.subList(at + 1, beside.size).firstOrNull(::other))
    }
}

/** The words by which its computer moves [thing] past what stands above or below it in these rows; none where nothing does. */
internal fun List<Row>.past(thing: String, up: Boolean): List<String>? {
    val steps = firstOrNull { it.thing == thing }?.steps
    return (if (up) steps?.up else steps?.down)?.thing?.let { listOf("order", thing, if (up) "before" else "after", it) }
}

/** The words that make a group again that was taken apart, of those of its projects that are in none of the [groups] there are by then; none where all of them are. */
internal fun ProjectGroup.again(groups: List<ProjectGroup>): List<String>? =
    projects.filter { root -> groups.none { root in it.projects } }.takeIf { it.isNotEmpty() }?.let { listOf("groups", "new", name) + it }

/** The words that then give it the colour it had: it is another group to its computer, with a colour that no other one has. */
internal fun ProjectGroup.coloured(groups: List<ProjectGroup>): List<String>? =
    groups.firstOrNull { it.name == name }?.let { listOf("groups", "color", it.id, color?.let(WorkspaceInfo.COLORS::get) ?: "none") }

/** Why the list of a computer was not changed as a person asked. */
internal sealed class Unarranged {
    /** Its Moonship keeps no order of a person's yet. */
    data object Older : Unarranged()
    /** It is not connected. */
    data object Away : Unarranged()
    /** It did not say whether it was done. */
    data object Unanswered : Unarranged()
    /** It refused, in its [words]. */
    data class Refused(val words: String) : Unarranged() {
        /** That is about the name that was written: another one may do. */
        val ofName get() = words == TAKEN || words == "A group needs a name." || words == "Enter a group name on one line, up to 512 bytes."
    }

    fun words(host: Computer): String {
        val name = visibleText(host.profile.name)
        return when (this) {
            Older -> host.app.getString(R.string.list_older, name)
            Away -> host.app.getString(R.string.list_unmoved, name)
            Unanswered -> host.app.getString(R.string.list_unanswered, name)
            is Refused -> words
        }
    }

    companion object {
        /** What the computer says to a name another group has. */
        const val TAKEN = "There is a group of that name."

        fun of(error: Exception): Unarranged = error.remoteWords()?.let { Refused(visibleText(it)) } ?: Unanswered
    }
}

/** Changes the order of a computer's list and its groups, one change after the other: [link] is the connection it is asked on, none while the computer is away, [told] the
 * list as it was told last, [busy] why nothing can be changed now, and [change] asks for what the words of its own command say, and has the list that answers. */
internal class ListTurns(private val link: () -> Any?, private val told: () -> ProjectListing?, private val busy: () -> String?, private val change: suspend (List<String>) -> Unit) {
    private val turn = Mutex()

    /** [words] says the change once the one before it is in the list, or nothing where nothing is left to change by then. Gives back why it was not done. Where the answer
     * was lost it may have been, and nothing is asked twice; what waited behind it goes with the connection it was asked on. */
    suspend fun take(words: () -> List<String>?): Unarranged? {
        val on = link()
        return turn.withLock {
            val listing = told()
            if (on == null || on !== link() || listing == null) return Unarranged.Away
            if (!listing.arranges) return Unarranged.Older
            val asked = words() ?: return null
            busy()?.let { return Unarranged.Refused(it) }
            try {
                change(asked)
                null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                Unarranged.of(error)
            }
        }
    }
}

/** What arranges the list of [host], from the menus of its rows. Where it was not done, the list's foot says why. */
internal class Arranger(private val fleet: Fleet, private val host: Computer) {
    /** Its Moonship keeps the order a person gives the list. */
    val able get() = host.projects.listing.arranges
    val groups: List<ProjectGroup> get() = host.projects.listing.groups

    /** Moves a row past what stands above or below it by then. */
    fun move(row: Row, up: Boolean) {
        if (row !is AgentRow) return change { row.thing?.let { host.whole(fleet)?.past(it, up) } }
        host.scope.launch {
            val steps = host.whole(fleet)?.firstOrNull { it.key == row.key }?.steps ?: return@launch
            ((if (up) steps.up else steps.down) as? AgentRow)?.let { land(row, Landing.Beside(it, after = !up)) }
        }
    }

    /** Does what a row was let go of for, and is through once its computer's list shows that. Where it was not done, the list's foot says why. */
    suspend fun land(row: Row, landing: Landing) {
        val beside = (landing as? Landing.Beside)?.takeIf { row is AgentRow }
        (if (beside == null) host.projects.arrange { landing.words(row) } else tab((row as AgentRow).agent.terminal, (beside.other as AgentRow).agent.terminal, beside.after))?.let(::say)
    }

    /** Puts the tab of an agent beside that of another one: the list shows them by the order of their tabs. */
    private suspend fun tab(terminal: Int, other: Int, after: Boolean): Unarranged? {
        val place = host.sidebar.place(terminal, other, after) ?: return null
        fun there() = host.sidebar.rows.getOrNull(place - 1)?.ids?.contains(terminal) == true
        if (!host.interactive) return Unarranged.Away
        if (there()) return null
        try {
            host.request(Request.move(terminal, place))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            return if (!host.interactive) Unarranged.Away else Unarranged.of(error)
        }
        // Its Sidebar can come before the answer or after it.
        withTimeoutOrNull(2_000) { snapshotFlow { there() }.first { it } }
        return null
    }

    /** Puts the project in the folder [root] into a group, or into none. */
    fun put(root: String, group: String?) {
        if (groups.firstOrNull { root in it.projects }?.id != group) change { listOf("groups", "put", root, group ?: "none") }
    }

    fun colour(group: String, colour: Int?) = change { listOf("groups", "color", group, colour?.let(WorkspaceInfo.COLORS::get) ?: "none") }

    /** Takes a group apart: its projects stay where they stand. That is said, with the way back. */
    fun apart(group: ProjectGroup) {
        host.scope.launch {
            host.projects.arrange { listOf("groups", "apart", group.id) }?.let { return@launch say(it) }
            ListFoot.say(host.app.getString(R.string.group_apart_done), { again(group) })
        }
    }

    private fun again(group: ProjectGroup) {
        host.scope.launch { (host.projects.arrange { group.again(groups) } ?: host.projects.arrange { group.coloured(groups) })?.let(::say) }
    }

    /** Says that its Moonship is too old for this. */
    fun older() = say(Unarranged.Older)
    /** Why its list cannot be changed now by moving a row: the tabs of its agents had an order before anything else there. */
    fun hinders(row: Row): Unarranged? = if (!host.interactive) Unarranged.Away else if (row !is AgentRow && !able) Unarranged.Older else null

    /** Gives a group its name, or makes the group that was asked for with it. A name that cannot be is asked for again, as it was written and with why; whatever else
     * was in the way, it stands in the field when that is next asked. */
    fun name(ask: NamingGroup, name: String) {
        host.scope.launch {
            val why = host.projects.arrange { if (ask.group != null) listOf("groups", "rename", ask.group, name) else listOf("groups", "new", name) + listOfNotNull(ask.with, ask.root) }
                ?: return@launch
            if (why is Unarranged.Refused && why.ofName && ListFoot.free && fleet.spot == ask.spot) ListFoot.naming = ask.again(name, why.words)
            else {
                ask.keep(name)
                say(why)
            }
        }
    }

    private fun change(words: () -> List<String>?) {
        host.scope.launch { host.projects.arrange(words)?.let(::say) }
    }

    fun say(why: Unarranged) =
        if (why == Unarranged.Older) ListFoot.older(why.words(host)) { fleet.openUpdates(host) } else ListFoot.say(why.words(host), null, failed = true)
}

/** This computer's list as it is now; none while that shows less than all there is, as what lies between two rows is not seen then. */
private fun Computer.whole(fleet: Fleet): List<Row>? {
    val prefs = fleet.settings
    val filters = fleet.filters()
    if (fleet.search.isNotBlank() || filters && prefs.listFilter != "all") return null
    return putAway(rows(fleet, { it }, "", folded), board.marks, System.currentTimeMillis() / 1000, hideEmpty = filters && prefs.hideEmpty)
}

/** What the keys move while this row is lit: what that is of, as in the window. An agent moves among those of its folder, and one that is alone there with its work; so does a
 * Helper with the agent it stands under. */
internal fun List<Row>.ofLit(lit: Row): Row? {
    val entry = lit.entry
    if (lit is ProjectRow || lit is TaskRow || entry == null) return lit
    val agent = if (lit is HelperRow) firstOrNull { it is AgentRow && it.agent.terminal == lit.helper.under } else lit
    if (agent?.steps?.let { it.up ?: it.down } != null) return agent
    return firstOrNull { if (entry.own) it is ProjectRow && it.entry.workspace.root == entry.workspace.root else it is TaskRow && it.entry === entry }
}
