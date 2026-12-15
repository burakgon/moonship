package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.waiting
import kotlinx.coroutines.launch

@Composable
internal fun ProjectRows(
    fleet: Fleet, host: Computer, rows: List<WorkspaceInfo>, query: String?,
    page: Panel.Projects? = null, chosen: () -> Unit = {},
) {
    val filter = query?.trim().orEmpty()
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val library = host.projects
    val scope = rememberCoroutineScope()
    val computers = fleet.saved.sortedBy { it !== host }
    val disclosure = page?.expanded ?: remember(host) { mutableStateMapOf() }
    val sections = computers.mapNotNull { computer -> key(computer.id) {
        val current = computer === host
        val expanded = (filter.isNotEmpty() || (disclosure[computer] ?: current)) &&
            (current || computer.interactive)
        if (expanded && !current && computer.profile.isBridge) {
            WatchSessionTitles(computer)
            val sidebar = computer.sidebar
            LaunchedEffect(computer.bridge, sidebar.projectsRevision, sidebar.ordered) { computer.projects.refresh() }
        }
        val match = filter.isEmpty() || computer.profile.name.contains(filter, true) ||
            computer.profile.endpoint.account.contains(filter, true)
        val term = if (match) "" else filter
        val visible = when {
            !expanded -> emptyList()
            current && filter == term -> rows
            else -> computer.projects.search(term)
        }
        if (!match && visible.isEmpty()) null else ProjectSection(computer, visible, term, expanded)
    } }
    var options by remember(host.bridge) { mutableStateOf<WorkspaceInfo?>(null) }
    ErrorNote(library.detail ?: library.failure?.let { t(it) }) { scope.launch { library.refresh() } }
    LazyColumn(Modifier.widthIn(max = 820.dp).fillMaxSize().testTag("project-list"),
        contentPadding = PaddingValues(horizontal = 7.dp, vertical = 6.dp)) {
        if (page != null && query == null) item("activity") { ProjectActivity(fleet, host) }
        for (section in sections) {
            val computer = section.computer
            if (computers.size > 1) item("host/" + computer.id) {
                ProjectComputer(fleet, computer, section.expanded, filter.isNotEmpty()) {
                    disclosure[computer] = !section.expanded
                }
            }
            if (section.expanded) projectTree(fleet, section, computer === host, { options = it }) {
                if (query != null) {
                    focus.clearFocus()
                    keyboard?.hide()
                }
                chosen()
            }
        }
        if (sections.isEmpty() || computers.size == 1 && sections.first().rows.isEmpty()) item {
            CopyText(t(R.string.no_results), Modifier.padding(12.dp))
        }
    }
    options?.let { workspace ->
        WorkspaceOptions(fleet, host, workspace, { options = null }) {
            library.move(fleet, workspace, it) {}
        }
    }
}

private class ProjectSection(
    val computer: Computer, val rows: List<WorkspaceInfo>, val filter: String, val expanded: Boolean,
)

/** An explicit tap in Projects may switch computers. Merely expanding a
 * group, searching or refreshing the second connection never changes focus. */
private fun Fleet.selectProjectComputer(host: Computer): Boolean {
    if (locked || host !in saved) return false
    if (selected === host) return true
    val picker = panel is Panel.Projects
    if ((!picker && panel != null) || !host.interactive) return false
    show(host)
    if (picker) open(Panel.Projects(host))
    return true
}

@Composable
private fun ProjectComputer(fleet: Fleet, host: Computer, expanded: Boolean, searching: Boolean, toggle: () -> Unit) {
    val permit = localNetwork()
    val title = host.profile.name
    val current = fleet.selected === host
    val disclosure = !searching && (current || host.interactive)
    Row(Modifier.fillMaxWidth().heightIn(min = 58.dp).padding(end = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (disclosure) Tool(if (expanded) G.ChevronDown else G.ChevronRight,
            t(if (expanded) R.string.list_hide_computer else R.string.list_show_computer, title),
            Modifier.testTag("project-fold-host-${host.id}"), color = ink.muted, onClick = toggle)
        else Spacer(Modifier.width(10.dp))
        Row(Modifier.weight(1f).heightIn(min = 48.dp).testTag("project-computer-${host.id}")
            .selectable(current, role = Role.Button, enabled = !host.connecting) {
                if (!host.interactive) {
                    if (host.profile.needsLan()) permit { fleet.connect(host) } else fleet.connect(host)
                } else if (current) {
                    if (disclosure) toggle()
                } else fleet.selectProjectComputer(host)
            }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Glyph(G.Laptop, tint = host.indicator(), size = 19.dp)
            Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
                Text(title, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, lineHeight = 19.sp)
                Text(host.status(), color = ink.muted, fontSize = 12.sp, lineHeight = 16.sp)
                Text(host.profile.endpoint.account, color = ink.muted,
                    fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            }
            Glyph(if (current) G.CircleCheck else if (host.online) G.ChevronRight else G.Plug,
                tint = if (current) ink.tint else ink.muted, size = 18.dp)
        }
    }
}

private fun LazyListScope.projectTree(
    fleet: Fleet, section: ProjectSection, current: Boolean, options: (WorkspaceInfo) -> Unit, chosen: () -> Unit,
) {
    val host = section.computer
    val filter = section.filter
    val searching = filter.isNotEmpty()
    val library = host.projects
    val active = library.active.takeIf { current }
    val listing = library.listing
    val all = listing.projects
    val groups = if (section.rows === listing.workspaces) all else section.rows.groupBy { it.root }
    val duplicates = all.values.groupingBy { it.first().project }.eachCount()
    val prefix = host.id + "/"
    groups.forEach { (root, workspaces) ->
        val project = workspaces.first().project
        val many = all[root].orEmpty().size > 1
        val disambiguate = duplicates[project] != 1
        if (many) {
            val expanded = searching || root !in library.foldedProjects
            item(prefix + "root/$root") {
                val members = all.getValue(root)
                val source = members.firstOrNull { it.folder == root } ?: members.first()
                ProjectGroup(fleet, host, source, if (disambiguate) root else project,
                    workspaces.size, expanded, searching)
            }
            if (!expanded) return@forEach
        }
        workspaces.forEach { workspace ->
            val key = workspace.id.ifEmpty { "folder/" + workspace.folder }
            val expanded = searching || key !in library.folded
            item(prefix + key) {
                ProjectRow(workspace, host, many, disambiguate, active == workspace, expanded,
                    toggle = if (searching) null else ({
                        if (expanded) library.folded.add(key) else library.folded.remove(key)
                    }),
                    options = if (current) ({ options(workspace) }) else null,
                ) {
                    if (workspace in library.listing.workspaces && fleet.selectProjectComputer(host)) {
                        chosen()
                        library.activate(fleet, workspace)
                    }
                }
            }
            if (expanded) items(library.matchingTabs(workspace, filter), key = { prefix + "terminal/$it" }) { id ->
                val session = host.sessions[id] ?: return@items
                SessionLeaf(session, workspace, current = current) {
                    if (host.sessions[id] === session && fleet.selectProjectComputer(host))
                        library.activateTab(fleet, workspace, session, chosen)
                }
            }
        }
    }
}

@Composable
private fun ProjectGroup(
    fleet: Fleet, host: Computer, source: WorkspaceInfo, title: String, count: Int,
    expanded: Boolean, searching: Boolean,
) {
    val library = host.projects
    val label = visibleText(title)
    val hint = t(if (expanded) R.string.project_fold else R.string.project_unfold, label)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        val disclosure = if (searching) Modifier else Modifier.testTag("project-group")
            .clickable(role = Role.Button, onClickLabel = hint) {
                if (expanded) library.foldedProjects.add(source.root) else library.foldedProjects.remove(source.root)
            }
        Row(Modifier.weight(1f).clip(RoundedCornerShape(9.dp)).then(disclosure)
            .heightIn(min = 48.dp).padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (!searching) Glyph(if (expanded) G.ChevronDown else G.ChevronRight, tint = ink.muted, size = 14.dp)
            Glyph(if (expanded) G.FolderOpen else G.Folder, tint = ink.muted, size = 18.dp)
            Text(label, Modifier.weight(1f, fill = false), fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                maxLines = if (title == source.root) 3 else 1, overflow = TextOverflow.Ellipsis)
            Text(count.toString(), fontSize = 12.sp, color = ink.muted)
        }
        if (fleet.selected === host && source.git && source.id.isNotEmpty()) Tool(G.Plus, t(R.string.project_create_in, label),
            Modifier.testTag("project-group-create"), color = ink.muted,
            enabled = library.available && !host.workspaceOpening) {
                if (fleet.selected === host && !fleet.locked && source in library.listing.workspaces) {
                    fleet.open(WorkspacePage(host, source))
                }
            }
    }
}

@Composable
private fun ProjectRow(
    item: WorkspaceInfo, host: Computer, many: Boolean, disambiguate: Boolean, active: Boolean,
    expanded: Boolean, toggle: (() -> Unit)?, options: (() -> Unit)?, tap: () -> Unit,
) {
    val watch = if (expanded) null else item.terminals.mapNotNull(host.sessions::get)
        .filter { it.facts.needsAttention || it.facts.status == "working" }
        .minByOrNull { if (it.latestTurn?.waiting == true || it.facts.status == "blocked") 0 else 1 }
    val title = if (many) item.name else item.project
    val secondary = if (active) ink.text.copy(alpha = 0.8f) else ink.muted
    val detail = when {
        disambiguate -> item.folder
        watch != null -> watch.activitySummary()
        !many && item.branch.isNotBlank() -> item.branch
        else -> ""
    }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(9.dp))
        .background(if (active) ink.raised.copy(alpha = if (expanded) 0.4f else 1f) else ink.base)
        .selectable(active, enabled = item.terminals.isNotEmpty() || host.projects.available,
            role = Role.Button, onClick = tap),
        verticalAlignment = Alignment.CenterVertically) {
        val hasSessions = item.terminals.isNotEmpty()
        if (hasSessions && toggle != null) {
            val hint = t(if (expanded) R.string.workspace_fold else R.string.workspace_unfold, visibleText(item.title()))
            Box(Modifier.size(48.dp).testTag("project-fold-${item.id}")
                .semantics { contentDescription = hint }.clickable(role = Role.Button, onClick = toggle),
                contentAlignment = Alignment.Center) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Glyph(if (expanded) G.ChevronDown else G.ChevronRight, tint = ink.muted, size = 14.dp)
                    Glyph(if (many) G.GitBranch else if (expanded) G.FolderOpen else G.Folder,
                        tint = if (active) ink.tint else ink.muted, size = 17.dp)
                }
            }
        } else Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            Glyph(if (many) G.GitBranch else G.Folder, tint = ink.muted, size = 17.dp)
        }
        Column(Modifier.weight(1f).padding(vertical = 7.dp)) {
            Text(visibleText(title), fontSize = 14.sp, lineHeight = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium)
            if (detail.isNotEmpty() || item.issue.isNotBlank()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (detail.isNotEmpty()) Text(visibleText(detail), Modifier.weight(1f, fill = false), fontSize = 12.sp,
                    lineHeight = 16.sp, color = secondary, maxLines = if (disambiguate) 3 else 1,
                    overflow = TextOverflow.Ellipsis)
                if (item.issue.isNotBlank()) {
                    val link = visibleText(item.issue)
                    Text("#" + link.substringAfterLast('#'), Modifier.semantics { contentDescription = link },
                        fontSize = 12.sp, lineHeight = 16.sp, color = ink.tint, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (watch != null) SessionMark(watch)
        if (item.terminals.size > 1) Text(item.terminals.size.toString(), Modifier.padding(start = 5.dp), color = secondary, fontSize = 12.sp)
        if (item.terminals.isEmpty()) {
            val hint = t(R.string.project_open_terminal)
            Glyph(G.Play, Modifier.semantics { contentDescription = hint }, ink.muted, 16.dp)
        }
        if (options != null && item.id.isNotEmpty()) Tool(G.Ellipsis, t(R.string.board_actions, visibleText(item.title())),
            Modifier.testTag("project-actions"), color = ink.muted, enabled = host.projects.available,
            onClick = options)
        else Spacer(Modifier.width(4.dp))
    }
}

@Composable
internal fun Session.activitySummary(): String {
    val turn = latestTurn ?: return facts.summary()
    return listOf(turn.agent.agentTitle(), t(turn.statusLabel), turn.model).filter(String::isNotBlank).joinToString(" · ")
}

@Composable
internal fun SessionMark(session: Session) {
    val facts = session.facts
    val turn = session.latestTurn
    val label = session.activitySummary()
    val mark = Modifier.size(16.dp).semantics { contentDescription = label }
    when {
        facts.exitStatus != null -> Glyph(G.CircleStop, mark, ink.quiet, 16.dp)
        turn?.waiting == true || facts.status == "blocked" || facts.openAsyncQuestions > 0 ->
            Glyph(G.CircleQuestionMark, mark, ink.warning, 16.dp)
        turn?.state == Turn.State.Failed || facts.status == "error" ->
            Glyph(G.CircleExclamationPoint, mark, ink.danger, 16.dp)
        turn?.pending == true || facts.status == "working" -> {
            if (prefs.reduceMotion) Glyph(G.CircleDot, mark, ink.tint, 16.dp)
            else CircularProgressIndicator(mark.size(14.dp), strokeWidth = 1.8.dp, color = ink.tint, trackColor = ink.hairline)
        }
        turn?.state == Turn.State.Answered || facts.status == "done" -> Glyph(G.CircleCheck, mark, ink.good, 16.dp)
        else -> Glyph(facts.icon, mark, if (session.active) ink.tint else ink.muted, 16.dp)
    }
}

@Composable
internal fun SessionLeaf(
    session: Session, workspace: WorkspaceInfo, board: Boolean = false, current: Boolean = true, open: () -> Unit,
) {
    val facts = session.facts
    val turn = session.latestTurn
    val chosen = current && session.active && session.document == null
    val tone = if (chosen) ink.text.copy(alpha = .8f) else ink.muted
    val folder = facts.folder.takeIf { it.isNotEmpty() && it != workspace.folder }
    val provider = (turn?.agent ?: facts.app).agentTitle()
    val detail = when {
        !turn?.answer.isNullOrBlank() -> turn.answer.summaryLine()
        turn != null -> t(turn.statusLabel)
        facts.message.isNotBlank() -> facts.message.summaryLine()
        facts.labelResource != null || facts.status.isNotBlank() -> facts.summary(showApp = false)
        folder != null -> folder.substringAfterLast('/').ifBlank { "/" }
        else -> ""
    }
    val tag = when {
        board -> "board-session-${session.id}"
        current -> "project-session-${session.id}"
        else -> "project-session-${session.host.id}-${session.id}"
    }
    Row(Modifier.fillMaxWidth().testTag(tag)
        .clip(RoundedCornerShape(8.dp)).background(if (chosen) ink.raised else Color.Transparent)
        .selectable(chosen, enabled = !session.closing, role = Role.Tab, onClick = open)
        .heightIn(min = 48.dp).padding(start = if (board) 4.dp else 23.dp, end = 9.dp, top = 4.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        SessionMark(session)
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(visibleText(session.tabTitle), Modifier.weight(1f),
                    fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp, lineHeight = 18.sp)
                if (provider.isNotBlank() && !largeText) Text(visibleText(provider), Modifier.widthIn(max = 84.dp),
                    color = tone, fontSize = 11.sp, lineHeight = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (detail.isNotBlank()) Text(visibleText(detail), fontSize = 12.sp, lineHeight = 16.sp,
                color = if (turn?.waiting == true || facts.status == "blocked") ink.warning else tone,
                maxLines = if (largeText || board && turn?.waiting == true) 2 else 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
