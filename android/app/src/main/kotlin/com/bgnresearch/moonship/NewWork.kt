package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.Closeable
import java.util.Locale
import java.util.TimeZone

/* The page of a project, and every way to it: its name in the list, "+" and its key, a row with no tab to go to, a new branch from a row, a folder that was opened. There is
 * one such page at a time. */

/** A conversation that has not begun, on the page of its project. What is written for it and chosen is the draft's, which stays where the page goes. */
@Stable
internal class NewWork(val fleet: Fleet, draft: StartDraft) : StartPage(fleet.app.starts, draft, { fleet.startWorld() }), Panel, Closeable {
    /** A tab of the folder is being opened. */
    var opening by mutableStateOf(false)
    /** Whose commands go without the project's variables, as the computer told last. */
    var withheld by mutableStateOf<StartWithheld?>(null)
    /** Why a conversation was not gone on with. */
    var refusal by mutableStateOf<ResumeNote?>(null)
    /** The computer of the project is to be reached, as the page opens over one that is away. */
    var reaches by mutableStateOf(false)

    private var heeded = 0
    /** Whether the words were to take the keyboard since the last time. */
    fun called(): Boolean = (heeded != calls).also { heeded = calls }
    private var named = 0
    fun nameCalled(): Boolean = (named != nameCalls).also { named = nameCalls }

    override val subject: Any get() = sent?.let { listOf("new-work", it.id) } ?: listOf("new-work", draft.key)

    override fun close() {
        sent = null
        drafts.left(draft)
    }
}

/** What stands on the page as new work is begun with nothing named for it: the words that were left last, with all that was chosen for them. Where none wait it is what was in
 * front on [computer]: its project, or of a conversation without one its folder there, [loose]. */
internal fun StartDrafts.next(world: StartWorld, computer: String?, loose: String? = null): StartDraft {
    waiting()?.let { return it }
    val draft = begin()
    if (loose != null) draft.choose(StartAim.Loose(loose.takeIf { it != world.site(computer)?.places?.home }), computer)
    else world.first(computer).let { (on, item) -> draft.choose(item, on.orEmpty()) }
    return draft
}

/** The page of new work, where one is open. */
internal val Fleet.newWork: NewWork? get() = pages(HomeTab.Agents).firstNotNullOfOrNull { it as? NewWork }

/** "+", and its key. The words that were left last stand there again with their project; where none wait it is the project in front, or one of the computer named [on].
 * On the page already, the field takes the keyboard. */
internal fun Fleet.newWork(on: Computer? = null) {
    if (locked) return
    val page = newWork
    if (page != null && page.sent == null && page.draft.start == null && (on == null || !page.draft.empty || page.draft.computer == on.id)) return present(page.draft, keyboard = true)
    val waiting = app.starts.waiting()
    if (waiting != null) return present(waiting, keyboard = true)
    val host = on?.takeIf { it in saved } ?: begins() ?: return open(Panel.Computers)
    val draft = app.starts.begin()
    draft.choose(host.begins(), host.id)
    present(draft, keyboard = true)
}

/** The page of [item]'s project, as a press on its name opens it: nothing starts, and the keyboard waits for the field to be pressed, unless new work was asked for by that
 * name: [asked]. A computer that is away is reached meanwhile. */
internal fun Fleet.openProject(host: Computer, item: WorkspaceInfo, asked: Boolean = false) {
    if (locked || host !in saved) return
    present(draft(host, host.projects.listing.primary(item.root) ?: item), keyboard = asked, host)
}

/** The page with the folder chosen that the work [item] has, for a row with no tab to go to: none is opened unasked. */
internal fun Fleet.openFolder(host: Computer, item: WorkspaceInfo) {
    if (locked || host !in saved) return
    val draft = draft(host, item)
    if (draft.row != null) draft.place = StartPlace.Row
    else if (host.projects.listing.primary(item.root)?.id != item.id) draft.place = StartPlace.Folder
    present(draft, keyboard = false, host)
}

/** New work on a branch that goes on from [item]'s own, or from the project's where it has none of its own. */
internal fun Fleet.newBranch(host: Computer, item: WorkspaceInfo) {
    if (locked || host !in saved) return
    val draft = draft(host, item)
    val ticks = if (draft.row == null) null else StartTicks.of(item, host.projects.listing)
    draft.ticks = ticks
    draft.place = if (draft.row == null || ticks != null || item.on.isEmpty()) StartPlace.Main else StartPlace.From(item.on)
    present(draft, keyboard = true, host)
}

/** A folder is a project now, and the page that opened it is gone: its own opens. New work that waited for it, [waits], takes its words along; words for another project stay
 * with that one. In the place where the projects are kept it is a row there, and no more. */
internal fun Fleet.added(host: Computer, item: WorkspaceInfo, waits: NewWork?) {
    if (!tab.holdsWork) return
    if (waits != null && waits === newWork && waits.sent == null) waits.pick(StartThing.Project(host.id, item.root)) else openProject(host, item)
}

/** The page once more for [start]: where it stands in the list, a press on it leads there. Its session, once that is there. */
internal fun Fleet.open(start: Starting) {
    if (locked) return
    val made = start.made
    val host = lookup(start.order.computer)
    if (made != null && host != null) show(host, made) else present(start.draft, keyboard = false, ofList = true)
}

/** The words for [item]'s project: those that stand on its page, or that wait for it, else none yet. Words no project was known for go with the page. */
private fun Fleet.draft(host: Computer, item: WorkspaceInfo): StartDraft {
    val here = newWork?.draft?.takeIf { it.start == null && !it.empty && (it.source == null || it.computer == host.id && it.source?.root == item.root) }
    val draft = here ?: app.starts.waiting(host.id, item.root) ?: app.starts.begin()
    draft.choose(item, host.id)
    return draft
}

private fun Fleet.present(draft: StartDraft, keyboard: Boolean, host: Computer) {
    present(draft, keyboard, ofList = true)
    if (!host.online && !host.connecting) newWork?.reaches = true
}

/** Brings the page to the front with [draft]. There is one: where it lies under others, those go. From a row of the list it stands in the stead of what was open. */
internal fun Fleet.present(draft: StartDraft, keyboard: Boolean, ofList: Boolean = false) {
    if (!tab.holdsWork) choose(HomeTab.Agents)
    val there = newWork
    there?.show(draft)
    val page = there ?: NewWork(this, draft)
    if (there != null || ofList) openRow(page) else open(page)
    if (keyboard) page.call()
}

/** The computer new work begins on where none is named: the one in front, also while it is reached again. Another one only where that cannot be, or has no project to start
 * in. */
private fun Fleet.begins(): Computer? {
    val able = saved.filter { it.profile.isBridge }
    val front = selected?.takeIf { it in able }
    val hosts = listOfNotNull(front?.takeIf { it.online || it.connecting }) + (listOfNotNull(front) + able).filter { it.interactive && it.projects.known }
    return hosts.firstOrNull { !it.projects.known || it.begins() != null } ?: hosts.firstOrNull() ?: front ?: able.firstOrNull()
}

/** The project new work begins with there. */
private fun Computer.begins(): WorkspaceInfo? = StartThere(id, "", projects.listing, projects.known, front = projects.active).first()

/** The computer the words are for, else the one they would go to. */
internal fun Fleet.computerOf(draft: StartDraft): Computer? = draft.computer?.let(::lookup) ?: begins()

/** The computers new work can begin on, as its page sees them. Who is at work in a folder there is only told in the words of the list, [say]. */
internal fun Fleet.startWorld(say: (String) -> String = { it }, words: Words = { id, values -> app.getString(id, *values) }, clock: PlanClock? = null, opening: Boolean = false) =
    StartWorld(saved.filter { it.profile.isBridge }.map { host -> host.there(this, say, words, clock ?: PlanClock(host.clockNow, TimeZone.getDefault(), Locale.ROOT), opening) }, finds)

/** What would start now, by all that was chosen and all that the computer told. */
@Composable
internal fun NewWork.now(): StartNow {
    val host = fleet.computerOf(draft)
    val say = engineSays()
    val words = appWords()
    val clock = planClock(host?.clockNow ?: 0)
    return StartNow(host?.there(fleet, say, words, clock, opening), draft, branches, withheld)
}
