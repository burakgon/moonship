package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/* The order a person gives a computer's list, and the groups there: the computer keeps both for every window and phone (`crates/moonship/src/projects/order.rs`).
 * One change names what a thing is put beside and never a whole order, so that what two people move at once both stays. */

/** What a row of the list can be moved past, one step up and one step down, by what its computer knows that by. */
internal class Steps(val up: String?, val down: String?)

/** What a person moves with a row, by what its computer knows it by: a project by its folder, a group and a workspace by their ids. */
internal val Row.thing: String?
    get() = when (this) {
        is GroupRow -> group.id
        is ProjectRow -> entry.workspace.root.takeIf { saved }
        is TaskRow -> entry.workspace.id.takeIf { it.isNotEmpty() }
        else -> null
    }

/** Tells each of the [rows] what it can be moved past: what stands beside it there. A project of a group moves among that group's, one that is pinned among the pinned
 * ones of its group or of none, any other among what stands by itself, over a whole group and never into it, and so does a group; a workspace moves among those of its
 * project. What a pinned Terminal puts in its place stays there, and so does what still stands under a folded group. */
internal fun arranged(rows: List<Row>) {
    val folded = rows.filter { it is GroupRow && it.sum != null }.map { it.thing }
    // What stands in one row with it goes by the same words.
    fun row(of: Row): List<String?>? {
        val entry = when (of) {
            is GroupRow -> return listOf("alone")
            is ProjectRow -> of.entry
            is TaskRow -> of.entry
            else -> return null
        }
        val stand = entry.stand
        return when {
            of.thing == null || stand.archived || stand.under?.id in folded -> null
            of is TaskRow -> if (of.put != null || entry.pinned) null else listOf("work", entry.workspace.root)
            stand.top == Stand.Top.Terminal -> null
            stand.top == Stand.Top.Pinned -> listOf("pinned", stand.group?.id)
            else -> stand.group?.let { listOf("group", it.id) } ?: listOf("alone")
        }
    }
    for ((name, beside) in rows.groupBy(::row)) if (name != null) beside.forEachIndexed { at, row ->
        row.steps = Steps(beside.getOrNull(at - 1)?.thing, beside.getOrNull(at + 1)?.thing)
    }
}

/** The words by which its computer moves [thing] past what stands above or below it in these rows; none where nothing does. */
internal fun List<Row>.past(thing: String, up: Boolean): List<String>? {
    val steps = firstOrNull { it.thing == thing }?.steps
    return (if (up) steps?.up else steps?.down)?.let { listOf("order", thing, if (up) "before" else "after", it) }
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
                error.remoteWords()?.let { Unarranged.Refused(visibleText(it)) } ?: Unarranged.Unanswered
            }
        }
    }
}

/** What arranges the list of [host], from the menus of its rows. Where it was not done, the list's foot says why. */
internal class Arranger(private val fleet: Fleet, private val host: Computer) {
    /** Its Moonship keeps the order a person gives the list. */
    val able get() = host.projects.listing.arranges
    val groups: List<ProjectGroup> get() = host.projects.listing.groups

    /** Moves a [thing] past what stands above or below it by then. */
    fun move(thing: String, up: Boolean) = change { host.whole(fleet)?.past(thing, up) }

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

    /** Gives a group its name, or makes the group that was asked for with it. A name that cannot be is asked for again, as it was written and with why; whatever else
     * was in the way, it stands in the field when that is next asked. */
    fun name(ask: NamingGroup, name: String) {
        host.scope.launch {
            val why = host.projects.arrange { if (ask.group != null) listOf("groups", "rename", ask.group, name) else listOf("groups", "new", name, ask.root) } ?: return@launch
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

    private fun say(why: Unarranged) = ListFoot.say(why.words(host), null, failed = true)
}

/** This computer's list as it is now; none while that shows less than all there is, as what lies between two rows is not seen then. */
private fun Computer.whole(fleet: Fleet): List<Row>? {
    val prefs = fleet.settings
    val filters = fleet.filters()
    if (fleet.search.isNotBlank() || filters && prefs.listFilter != "all") return null
    return putAway(rows(fleet, { it }, "", folded), board.marks, System.currentTimeMillis() / 1000, hideEmpty = filters && prefs.hideEmpty)
}
