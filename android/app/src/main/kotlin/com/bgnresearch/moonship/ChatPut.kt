package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.WorkspaceInfo

// A conversation and its row in the list, by which it is put away from its own page.

/** The row that what is in [terminal] has in the list, by what its computer keeps of it: by itself in a project's own folder and without a project, also where several were begun there
 * as one piece of work, and else with all of the work it is in (`Entry.each`). [talks] says which are agents that no other agent opened. */
internal fun rowOf(terminal: Int, workspaces: List<WorkspaceInfo>, talks: (Int) -> Boolean): ListRow {
    val all = workspaces.filterNot { it.temp || it.id.isEmpty() }
    val work = all.firstOrNull { terminal in it.terminals }
    val each = work == null || work in heads(all) || !work.apart && work.terminals.count(talks) > 1
    return if (each) ListRow(terminal = terminal) else ListRow(workspace = work!!.id)
}

internal fun Computer.rowOf(terminal: Int): ListRow {
    val tabs = tabs { it }
    return rowOf(terminal, projects.listing.workspaces) { it !in sidebar.parents && tabs[it]?.isAgent == true }
}

/** How what is in [terminal] is put away at [now], in seconds by this phone's clock: by itself or with all of the work it is in; none where it stands in the list. */
internal fun Computer.putOf(terminal: Int, now: Long): ListMark? {
    val list = sidebar.list ?: return null
    val work = projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && terminal in it.terminals }
    return listOfNotNull(ListRow(terminal = terminal), work?.let { ListRow(workspace = it.id) }).firstNotNullOfOrNull { row -> list.marks[row]?.takeIf { list.put(row, now) != null } }
}
