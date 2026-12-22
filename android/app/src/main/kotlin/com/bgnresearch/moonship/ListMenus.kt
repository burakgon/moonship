package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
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
        item(t(R.string.list_done), G.CircleCheck, "row-done") { board.done(row) }
        more(t(R.string.home_snooze), G.Moon, "row-snooze") { snoozeRows(page, host, row) }
        if (archive != null) item(t(R.string.home_archive), G.Archive, "row-archive") { board.archive(archive) }
    }
    group {
        when (put) {
            ListMark.Put.Done -> item(t(R.string.list_mark_not_done), G.RotateCcw, "row-not-done", note = when (mark?.why) {
                ListMark.Why.Merged -> t(R.string.home_merged)
                ListMark.Why.Untouched -> t(R.string.home_untouched)
                else -> null
            }) { board.notDone(row) }
            ListMark.Put.Snoozed -> item(t(R.string.list_wake), G.Sun, "row-wake", note = mark?.let { t(R.string.home_until, page.at(it.until)) }) { board.wake(row) }
            ListMark.Put.Archived -> item(t(R.string.list_restore), G.RotateCcw, "row-restore") { board.restore(row) }
        }
        if (archive != null) item(t(R.string.home_archive), G.Archive, "row-archive") { board.archive(archive) }
    }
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

/** A workspace as a thing of its own: whether it stands first, its name, whether it may ring. */
private fun MenuRows.keepRows(page: ListPage, host: Computer, ws: WorkspaceInfo, muting: ListRow?) = group {
    val pinned = ws.terminals.filter { it in host.sidebar.pins }
    val pins = pinned.ifEmpty { listOfNotNull(host.projects.destination(ws)?.id) }
    if (pins.isNotEmpty()) item(t(if (pinned.isNotEmpty()) R.string.home_unpin else R.string.pin), if (pinned.isNotEmpty()) G.PinOff else G.Pin, "row-pin") {
        for (id in pins) if (id in host.sessions) host.perform(Request.pin(id, pinned.isEmpty()))
    }
    if (host.changes(ws) && host.projects.listing.workspaceTasks) item(t(R.string.home_rename), G.Pencil, "row-rename") {
        ListFoot.renaming = Renaming(page.fleet.spot, host, workspace = ws)
    }
    if (muting != null) muteRow(this, host, muting)
}

/** Whether a row may ring, last in its [group] of the menu. */
private fun MenuRows.muteRow(group: MenuGroup, host: Computer, row: ListRow) {
    if (!host.board.able) return
    val muted = host.board.muted(row)
    group.item(t(if (muted) R.string.list_unmute else R.string.list_mute), if (muted) G.Bell else G.BellOff, "row-mute") { host.board.mute(row, !muted) }
}

/** What begins in a workspace, and what it has on GitHub. */
private fun MenuRows.startRows(page: ListPage, host: Computer, ws: WorkspaceInfo, heading: Boolean) = group {
    val fleet = page.fleet
    if (host.changes(ws)) {
        item(t(R.string.home_new_tab), G.Plus, "row-new-tab") { host.projects.open(fleet, ws) }
        item(t(R.string.home_from_here), G.GitBranchPlus, "row-from-here") { fleet.newWorkspace(host, ws) }
    }
    host.board.pull(ws.id)?.let { item(t(R.string.home_pull, it.number), G.GitPullRequest, "row-pull") { fleet.open(PullPage(host, ws)) } }
    if (heading && host.board.able && ws.git) item(t(R.string.issues_title), G.CircleDot, "row-issues") { fleet.open(IssuesPage(fleet, host, ws.root)) }
}

/** Taking a workspace away, which is asked first: a folder Moonship made goes, any other stays. */
private fun MenuRows.leaveRows(page: ListPage, host: Computer, ws: WorkspaceInfo) = group {
    if (host.changes(ws)) item(t(if (ws.deletable) R.string.delete_space else R.string.home_remove), G.Trash, "row-delete", danger = true) {
        page.fleet.open(DeleteWorkspace(host, ws))
    }
}

internal fun taskRows(page: ListPage, host: Computer, row: TaskRow): (MenuRows.() -> Unit)? {
    if (!host.interactive) return null
    val ws = row.entry.workspace
    val mark = row.listRow()
    return {
        markRows(page, host, mark, row.put)
        keepRows(page, host, ws, mark)
        startRows(page, host, ws, heading = false)
        leaveRows(page, host, ws)
    }
}

/** A heading offers what the project's own folder does; one without it, what may start from the project. [fold] where something is under it. */
internal fun headingRows(page: ListPage, host: Computer, row: ProjectRow, fold: (() -> Unit)?): (MenuRows.() -> Unit)? {
    if (!host.interactive) return null
    val ws = row.entry.workspace
    return {
        if (row.entry.own) keepRows(page, host, ws, null)
        if (row.entry.own) startRows(page, host, ws, heading = true)
        else group {
            if (host.changes(ws)) item(t(R.string.home_from_here), G.GitBranchPlus, "row-from-here") { page.fleet.newWorkspace(host, ws) }
            if (host.board.able && ws.git) item(t(R.string.issues_title), G.CircleDot, "row-issues") { page.fleet.open(IssuesPage(page.fleet, host, ws.root)) }
        }
        if (fold != null) group {
            item(t(if (row.sum != null) R.string.home_unfold else R.string.home_fold), if (row.sum != null) G.ChevronDown else G.ChevronRight, "row-fold", onClick = fold)
        }
        if (row.entry.own) leaveRows(page, host, ws)
    }
}

/** What the row of one Terminal offers: an agent's, a Helper's or a shell's. [mark] where it is put away and muted by itself. A tab that is to be closed asks
 * on its Terminal, as it does from its own tab. */
internal fun tabRows(page: ListPage, host: Computer, terminal: Int, mark: ListRow?, put: ListMark.Put?): (MenuRows.() -> Unit)? {
    val session = host.sessions[terminal]?.takeIf { host.interactive } ?: return null
    val target = Target(session)
    val fleet = page.fleet
    return {
        if (mark != null) markRows(page, host, mark, put)
        group {
            item(t(R.string.home_rename_tab), G.Pencil, "tab-rename") { ListFoot.renaming = Renaming(fleet.spot, host, tab = target) }
            if (mark != null) muteRow(this, host, mark)
        }
        group {
            item(t(R.string.home_close_tab), G.X, "tab-close", danger = true) {
                fleet.show(host, terminal)
                fleet.closeAsked = target
            }
        }
    }
}

/** One that was not made: once more, or out of the list. */
internal fun MenuRows.startRows(fleet: Fleet, start: Starting, dismiss: () -> Unit) {
    group { item(t(R.string.home_again), G.RotateCcw) { fleet.again(start) } }
    group { item(t(R.string.start_dismiss), G.X, "start-dismiss", onClick = dismiss) }
}

/** Takes one that was not made out of the list. What was written for it comes back with Undo. */
internal fun dismiss(fleet: Fleet, start: Starting) {
    val at = fleet.starts.indexOf(start)
    if (at < 0) return
    fleet.starts.removeAt(at)
    ListFoot.say(start.host.app.getString(R.string.home_said_dismissed, visibleText(start.name)), {
        if (start !in fleet.starts) fleet.starts.add(at.coerceAtMost(fleet.starts.size), start)
    })
}

/** What a swipe does with a row: toward its end it is done; toward its start Snooze and, for a workspace, Archive come out. One that is put away is brought
 * back from its menu. */
internal fun swipe(page: ListPage, host: Computer, row: Row): ((ask: () -> Unit) -> RowSwipe)? {
    val mark = row.listRow() ?: return null
    if (!host.board.able || row.put != null || page.searching) return null
    val archive = mark.workspace
    return { ask ->
        RowSwipe({ ended -> host.board.done(mark, ended) }, listOfNotNull(
            SwipeAct(R.string.home_snooze, G.Moon, SwipeGround.snooze, "swipe-snooze", ask),
            archive?.let { SwipeAct(R.string.home_archive, G.Archive, SwipeGround.quiet, "swipe-archive") { host.board.archive(it) } },
        ))
    }
}
