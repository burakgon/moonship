package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows

/* What the rows of the list offer: to a long press as a menu, to TalkBack as the row's own actions, and the first of it to a swipe. Nothing is offered
 * while the computer is away, for nothing of it could be done. */

/** How a row is put away; or for one that was, how it comes back, with why it was put away or until when. */
private fun MenuRows.markRows(page: ListPage, host: Computer, row: ListRow?, put: ListMark.Put?) {
    val board = host.board
    if (row == null || !board.able) return
    val mark = board.mark(row)
    val archive = row.workspace?.takeIf { put != ListMark.Put.Archived }
    if (put == null) return trio {
        item(t(R.string.list_mark_done), G.CircleCheck, "row-done") { board.done(row) }
        more(t(R.string.home_snooze), G.Clock3, "row-snooze") { snoozeRows(page, host, row) }
        if (archive != null) item(t(R.string.home_archive), G.Archive, "row-archive") { board.archive(archive) }
    }
    group {
        when (put) {
            ListMark.Put.Done -> item(t(R.string.list_mark_not_done), G.RotateCcw, "row-not-done", note = when (mark?.why) {
                ListMark.Why.Merged -> t(R.string.home_merged)
                ListMark.Why.Untouched -> t(R.string.home_untouched)
                else -> null
            }) { board.notDone(row) }
            ListMark.Put.Snoozed -> item(t(R.string.list_wake), G.RotateCcw, "row-wake", note = mark?.let { t(R.string.home_until, page.at(it.until)) }) { board.wake(row) }
            ListMark.Put.Archived -> item(t(R.string.list_restore), G.RotateCcw, "row-restore") { board.restore(row) }
        }
        if (archive != null) item(t(R.string.home_archive), G.Archive, "row-archive") { board.archive(archive) }
    }
}

/** Has a conversation at rest wait as an answer nobody read does. */
private fun MenuRows.laterRow(host: Computer, session: Session?) {
    if (session == null || !host.board.able || host.board.marks?.says == null || session.signal != Signal.None || session.facts.app.isEmpty()) return
    group { item(t(R.string.bell_mark_unread), G.CircleDot, "row-unread") { host.readLater(session.id) } }
}

/** Until when a row can sleep, each with the time that is. */
private fun MenuRows.snoozeRows(page: ListPage, host: Computer, row: ListRow) = group(t(R.string.home_snooze_until)) {
    for ((words, until) in snoozeChoices(System.currentTimeMillis() / 1000)) {
        val at = page.at(until)
        item(t(words), note = at, tag = "snooze-$words") { host.board.snoozeUntil(row, until, at) }
    }
    item(t(R.string.snooze_until), tag = "snooze-until") { ListFoot.snoozing = Snoozing(page.fleet.spot, host, row) }
}

internal fun snoozes(page: ListPage, host: Computer, row: ListRow?): (MenuRows.() -> Unit)? =
    if (row == null || !host.board.able) null else ({ snoozeRows(page, host, row) })

/** Whether the workspace is kept by its computer and can be changed there now. */
private fun Computer.changes(ws: WorkspaceInfo) = interactive && projects.available && ws.id.isNotEmpty()

/** Whether the agents of [terminals] sleep, last in its [group] of the menu. */
private fun MenuRows.sleepRow(group: MenuGroup, page: ListPage, host: Computer, terminals: List<Int>) =
    sleepRow(group, host.sleeping.offer(terminals), host.sleeping::say) { host.sleeping.act(page.fleet, it, ofList = true) }

/** A workspace as a thing of its own: whether it stands first, its name, whether it may ring, whether its agents sleep. Where its [first] agent was given a name in its tab, that is
 * what all of it is called. The row of a branch with several has none: its name, [called], is the work's alone, and each of them keeps its own. */
private fun MenuRows.keepRows(page: ListPage, host: Computer, ws: WorkspaceInfo, muting: ListRow?, first: Session?, called: String) = group {
    pinRow(this, host, ws)
    val tab = first?.takeIf { it.facts.name.isNotBlank() }?.let { Target(it) }
    if (tab == null) renameRow(this, page, host, ws, called)
    else item(t(R.string.home_rename), G.Pencil, "row-rename") { ListFoot.renaming = Renaming(page.fleet.spot, host, tab = tab) }
    if (muting != null) muteRow(this, host, muting)
    sleepRow(this, page, host, ws.terminals)
}

/** A project in the lists of all devices of its computer, where that keeps it: whether it stands first, whatever is pinned in it, and whether it was taken out with all that is in it;
 * and the name of its own folder and whether the agents there sleep, where that is there. */
private fun MenuRows.projectRows(page: ListPage, host: Computer, block: Block) = group {
    val ws = block.workspace ?: return@group
    val own = block.own != null
    val keeps = host.projects.listing.shelves && ws.id.isNotEmpty()
    if (keeps) item(t(if (block.pinned) R.string.home_unpin else R.string.pin), if (block.pinned) G.PinOff else G.Pin, "row-pin") { host.board.pinProject(ws.root, !block.pinned) }
    if (block.archived) item(t(R.string.list_restore), G.RotateCcw, "project-restore") { host.board.restoreProject(ws.root) }
    else if (keeps) item(t(R.string.home_archive), G.Archive, "project-archive") { host.board.archiveProject(ws.root) }
    if (own) {
        renameRow(this, page, host, ws)
        sleepRow(this, page, host, ws.terminals)
    }
}

/** What puts a piece of work before the others in its project: a Terminal that is open in [ws]. All that puts it there goes at once. */
private fun MenuRows.pinRow(group: MenuGroup, host: Computer, ws: WorkspaceInfo) {
    val pinned = ws.terminals.filter { it in host.sidebar.pins }
    if (pinned.isNotEmpty()) return unpinRow(group, host, pinned)
    val open = host.projects.destination(ws)?.id ?: return
    group.item(t(R.string.pin), G.Pin, "row-pin") { if (open in host.sessions) host.perform(Request.pin(open, true)) }
}

/** What takes that back from these [terminals]. */
private fun MenuRows.unpinRow(group: MenuGroup, host: Computer, terminals: List<Int>) = group.item(t(R.string.home_unpin), G.PinOff, "row-pin") {
    for (id in terminals) if (id in host.sessions) host.perform(Request.pin(id, false))
}

private fun MenuRows.renameRow(group: MenuGroup, page: ListPage, host: Computer, ws: WorkspaceInfo, called: String = ws.name) {
    if (host.changes(ws) && host.projects.listing.workspaceTasks) group.item(t(R.string.home_rename), G.Pencil, "row-rename") {
        ListFoot.renaming = Renaming(page.fleet.spot, host, workspace = ws, name = called)
    }
}

/** Whether a row may ring, in the [group] of the menu that is about the row itself. */
private fun MenuRows.muteRow(group: MenuGroup, host: Computer, row: ListRow) {
    if (!host.board.able) return
    val muted = host.board.muted(row)
    group.item(t(if (muted) R.string.list_unmute else R.string.list_mute), if (muted) G.Bell else G.BellOff, "row-mute") { host.board.mute(row, !muted) }
}

/** What begins in a workspace, and what it has on GitHub. */
private fun MenuRows.startRows(page: ListPage, host: Computer, ws: WorkspaceInfo) = group {
    val fleet = page.fleet
    if (host.changes(ws)) {
        item(t(R.string.home_new_tab), G.Plus, "row-new-tab") { host.projects.open(fleet, ws) }
        item(t(R.string.home_from_here), G.GitBranchPlus, "row-from-here") { fleet.newBranch(host, ws) }
        val more = host.joins.offer(ws)
        fun MenuGroup.offer(words: (ProjectRepository) -> String) {
            for (one in more) item(words(one), tag = "row-add-${one.name}") { host.joins.join(ws, one) }
        }
        // Read aloud its name is whole.
        if (more.isNotEmpty()) more(t(R.string.repository_add), G.FolderPlus, "row-add-repository",
            flat = { offer { t(R.string.repository_says, t(R.string.repository_add), visibleText(it.name)) } }) { group { offer((more + ws.repositories)::short) } }
    }
    host.board.pull(ws)?.let { item(t(R.string.home_pull, it.number), G.GitPullRequest, "row-pull", note = ws.short(it.of)) { fleet.open(PullPage(host, ws, of = it.of)) } }
}

/** Taking a workspace away, which is asked first: a folder Moonship made goes, any other stays. A project's own row takes the project with it. */
private fun MenuRows.leaveRows(page: ListPage, host: Computer, ws: WorkspaceInfo, heads: Boolean = false) = group {
    val project = heads && host.removesProject(ws)
    if (host.changes(ws)) item(t(if (project) R.string.remove_project else if (ws.deletable) R.string.delete_space else R.string.home_remove), G.Trash, "row-delete", danger = true) {
        page.fleet.open(if (project) RemoveProject(host, ws.root, ws.project) else DeleteWorkspace(host, ws))
    }
}

/** Closes all that is open in the row of work in the project's own folder, which leaves the list with that. Its folder is the project's, and nothing is deleted. */
private fun MenuRows.closeRow(page: ListPage, host: Computer, row: TaskRow) = group {
    val parents = host.sidebar.parents
    val tabs = row.entry.workspace.terminals.filter { id -> generateSequence(parents[id]) { parents[it] }.none { it in host.sessions } }.mapNotNull(host.sessions::get)
        .sortedBy { it.id != (row.agent?.terminal ?: row.entry.last) }
    if (tabs.isNotEmpty()) item(t(R.string.close), G.X, "row-close", note = if (tabs.size > 1) t(R.string.home_close_tabs, tabs.size) else null) {
        CloseIntent.of(tabs, visibleText(row.entry.name)) { ListFoot.closing = RowClosing(page.fleet.spot, host, it) }
    }
}

internal fun taskRows(page: ListPage, host: Computer, row: TaskRow): (MenuRows.() -> Unit)? {
    if (!host.interactive) return null
    val ws = row.entry.workspace
    val mark = row.listRow()
    return {
        markRows(page, host, mark, row.put)
        laterRow(host, row.agent?.let { host.sessions[it.terminal] })
        row.agent?.let { turnRows(page.fleet, host, it.terminal) }
        keepRows(page, host, ws, mark, row.agent?.let { host.sessions[it.terminal] }, called = if (row.entry.branches) row.entry.name else ws.name)
        startRows(page, host, ws)
        if (ws.apart) leaveRows(page, host, ws) else closeRow(page, host, row)
    }
}

/** A heading offers new work in its project and what the project's own folder does; one without it, what may start from the project; and that of what is in no project, new work and
 * what is under it. [fold] where that is something. Of a computer that is away it can still be opened and shut. */
internal fun headingRows(page: ListPage, host: Computer, row: ProjectRow, fold: (() -> Unit)?): (MenuRows.() -> Unit)? {
    val there = host.interactive
    if (!there && fold == null) return null
    val block = row.block
    val ws = block.workspace?.takeIf { block.root.isNotEmpty() }
    val own = block.own != null
    return {
        if (there) {
            if (block.begins != null && host.profile.isBridge) group { item(t(R.string.new_work_asked), G.Plus, "row-new-work") { page.fleet.beginIn(host, block) } }
            if (ws != null) projectRows(page, host, block)
            if (ws != null && own) startRows(page, host, ws)
            else if (ws != null) group {
                if (host.changes(ws)) item(t(R.string.home_from_here), G.GitBranchPlus, "row-from-here") { page.fleet.newBranch(host, ws) }
            }
        }
        if (fold != null) group {
            item(t(if (row.open == false) R.string.home_unfold else R.string.home_fold), if (row.open == false) G.ChevronDown else G.ChevronRight, "row-fold", onClick = fold)
        }
        if (there && ws != null && own) leaveRows(page, host, ws, heads = true)
    }
}

/** What a folder without a project offers: whether it stands before the others there, and its tabs. */
internal fun folderRows(page: ListPage, host: Computer, row: FolderRow): (MenuRows.() -> Unit)? {
    if (!host.interactive || row.entry.last == null) return null
    val alone = row.entry.workspace.terminals.singleOrNull()
    if (alone != null) return tabRows(page, host, alone, null, null, pinned = row.pinned)
    return { group { pinRow(this, host, row.entry.workspace) } }
}

/** What the row of one Terminal offers: an agent's, a Helper's or a shell's. [mark] where it is put away by itself, and [muting] by what it is muted then; [pinned] where the row says that
 * it is. Its tab is the agent's own: a file that lies over it there stays as it is. */
internal fun tabRows(page: ListPage, host: Computer, terminal: Int, mark: ListRow?, put: ListMark.Put?, muting: ListRow? = mark, pinned: Boolean = false): (MenuRows.() -> Unit)? {
    val session = host.sessions[terminal]?.takeIf { host.interactive } ?: return null
    val target = Target(session)
    val fleet = page.fleet
    return {
        if (mark != null) markRows(page, host, mark, put)
        laterRow(host, session)
        turnRows(fleet, host, terminal)
        group {
            if (pinned) unpinRow(this, host, listOf(terminal))
            item(t(R.string.home_rename_tab), G.Pencil, "tab-rename") { ListFoot.renaming = Renaming(fleet.spot, host, tab = target) }
            item(t(R.string.session_copy_number), G.Copy, "tab-number") {
                session.copyNumber()
                ListFoot.say(fleet.app.getString(R.string.copied), undo = null)
            }
            if (muting != null) muteRow(this, host, muting)
            sleepRow(this, page, host, listOf(terminal))
        }
        group {
            item(t(R.string.close), G.X, "tab-close") { CloseIntent.of(session) { ListFoot.closing = RowClosing(fleet.spot, host, it) } }
        }
    }
}

/** One that did not start: once more from its page, or out of the list. */
internal fun MenuRows.startRows(fleet: Fleet, start: Starting, dismiss: () -> Unit) {
    group { item(t(R.string.home_again), G.RotateCcw, "start-again") { fleet.open(start) } }
    group { item(t(R.string.start_dismiss), G.X, "start-dismiss", onClick = dismiss) }
}

/** Takes one that did not start out of the list. What was written for it comes back with Undo. */
internal fun dismiss(fleet: Fleet, start: Starting) {
    val back = fleet.dismiss(start) ?: return
    ListFoot.say(fleet.app.getString(R.string.home_said_dismissed, visibleText(start.name)), back)
}

/** What a swipe does with a row: toward its end it is done; toward its start Snooze and, for a workspace, Archive come out. One that is put away is brought
 * back from its menu. */
internal fun swipe(page: ListPage, host: Computer, row: Row): ((ask: () -> Unit) -> RowSwipe)? {
    val mark = row.listRow() ?: return null
    if (!host.board.able || row.put != null || page.searching) return null
    val archive = mark.workspace
    return { ask ->
        RowSwipe({ ended -> host.board.done(mark, ended) }, listOfNotNull(
            SwipeAct(R.string.home_snooze, G.Clock3, SwipeGround.snooze, "swipe-snooze", ask),
            archive?.let { SwipeAct(R.string.home_archive, G.Archive, SwipeGround.quiet, "swipe-archive") { host.board.archive(it) } },
        ))
    }
}
