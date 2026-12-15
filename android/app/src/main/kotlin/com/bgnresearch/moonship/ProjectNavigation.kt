package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.launch

// Draggable pane headers select all the tabs unless a tab is outside
// this split or a single terminal is zoomed.
private val Computer.tabsInPanes get() = projects.documents.isEmpty() && projects.tabs.let { it.size > 1 && it == group?.ids }

@Composable
internal fun ProjectHeader(state: WorkspaceState, tabs: Boolean, width: Dp) {
    val host = state.host
    val fleet = state.fleet
    val current = host.selectedSession
    val workspace = host.projects.active
    val hinge = LocalFold.current?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL }
    val endWidth = width - with(LocalDensity.current) { (hinge?.bounds?.right ?: 0).toDp() }
    val inline = tabs && host.tabsInPanes && width >= 598.dp && endWidth >= 48.dp * 7
    Row(
        Modifier.fillMaxWidth().testTag("workspace-heading").paneArea(state.drag, PaneArea.Computer, host)
            .heightIn(min = 52.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tool(G.Laptop, t(R.string.computers), Modifier.testTag("computers"), color = host.indicator()) { fleet.home() }
        val projects = t(R.string.projects)
        val compact = !tabs && current != null
        val title = if (compact) current.facts.label else workspace?.project ?: projects
        Column(Modifier.weight(1f).testTag("workspace-projects").clip(RoundedCornerShape(8.dp))
            .clickable(role = Role.Button, onClickLabel = projects) { fleet.open(Panel.Projects(host)) }
            .padding(vertical = 4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(visibleText(title), Modifier.weight(1f, fill = false),
                    fontSize = 15.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                Glyph(G.ChevronDown, Modifier.padding(start = 4.dp), ink.muted, 15.dp)
            }
            val context = if (compact) workspace?.title() else workspace?.branch
            val separator = if (largeText && !compact) "\n" else " · "
            val detail = listOf(host.profile.name, context.orEmpty()).filter { it.isNotEmpty() }
            Text(detail.joinToString(separator, transform = ::visibleText), fontSize = 12.sp, lineHeight = 16.sp, color = ink.muted,
                maxLines = if (largeText) 2 else 1, overflow = TextOverflow.Ellipsis)
        }
        if (current != null) {
            if (inline) WorkspaceCommands(state)
            Tool(G.List, t(R.string.all_terminals), Modifier.testTag("workspace-sessions"), color = ink.muted) {
                fleet.open(Panel.Terminals(host))
            }
            Tool(G.MessagesSquare, t(R.string.agents), Modifier.testTag("workspace-agents"), color = ink.muted) {
                fleet.openAgents(host)
            }
            if (compact && current.facts.conversation && current.document == null) ChatToggle(current)
            else if (compact && host.zoomed) RestorePanes(host)
            else if (host.canUseFiles) Tool(G.Folder, t(R.string.files), Modifier.testTag("workspace-files"),
                color = ink.muted, enabled = host.interactive) { fleet.open(FileBrowser(host, current)) }
        }
        Tool(G.Ellipsis, t(R.string.more_tools), Modifier.testTag("workspace-tools"), color = ink.muted) {
            if (current == null) fleet.open(Panel.Tools) else state.actions = Target(current)
        }
    }
    if (tabs && !inline) WorkspaceTabs(state, showWorkspace = false, compact = width < 598.dp)
}

@Composable
internal fun WorkspaceTabs(
    state: WorkspaceState, showWorkspace: Boolean = true, compact: Boolean = false,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    val host = state.host
    val selected = host.selected ?: return
    Row(Modifier.fillMaxWidth().background(ink.layer), verticalAlignment = Alignment.CenterVertically) {
        if (!host.tabsInPanes) TerminalTabs(state, selected, host.projects.tabs)
        else if (showWorkspace) {
            val workspace = host.projects.active
            Row(Modifier.weight(1f).heightIn(min = 48.dp).testTag("split-workspace")
                .clickable(role = Role.Button, onClickLabel = t(R.string.projects)) {
                    state.fleet.open(Panel.Projects(host))
                }.padding(horizontal = 14.dp), horizontalArrangement = Arrangement.spacedBy(7.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.FolderOpen, tint = ink.muted, size = 17.dp)
                Text(visibleText(workspace?.title().orEmpty()), Modifier.weight(1f, fill = false),
                    fontWeight = FontWeight.Medium, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Glyph(G.ChevronDown, tint = ink.muted, size = 15.dp)
            }
        } else Spacer(Modifier.weight(1f))
        WorkspaceCommands(state, compact)
        trailing()
    }
}

@Composable
private fun WorkspaceCommands(state: WorkspaceState, compact: Boolean = false) {
    val host = state.host
    val current = host.selectedSession ?: return
    if (current.facts.conversation && current.document == null) ChatToggle(current)
    val focus = LocalFocusManager.current
    Tool(G.Plus, t(R.string.workspace_new_tab), Modifier.testTag("workspace-new-tab"), color = ink.muted) {
        if (current.active) {
            focus.clearFocus()
            current.view?.hideKeyboard()
            state.launch = AgentFolder(current)
        }
    }
    if (host.zoomed) RestorePanes(host)
    if (compact) return
    Tool(G.Globe, t(R.string.browser), Modifier.testTag("workspace-browser"), color = ink.muted) {
        state.fleet.open(BrowserPage(host))
    }
    Tool(G.LayoutGrid, t(R.string.terminal_overview), Modifier.testTag("overview"), color = ink.muted) {
        host.overview(true)
    }
}

@Composable
internal fun WorkspaceLaunch(state: WorkspaceState, source: AgentFolder) {
    val host = state.host
    val fleet = state.fleet
    val current = source.session
    val folder = current.workspaceFolder
    val close = { state.launch = null }
    if (!current.active || host.sessions[current.id] !== current) {
        SideEffect(close)
        return
    }
    Sheet(t(R.string.workspace_new_tab), close) {
        val name = host.projects.active?.title()
        CopyText(listOfNotNull(host.profile.name, name).joinToString(" · ", transform = ::visibleText))
        val working = visibleText(source.folder).takeIf { source.folder != folder }
        if (working == null && folder.isNotBlank()) CopyText(visibleText(folder), color = ink.muted)
        Group {
            Detail(t(R.string.agent_new), Modifier.testTag("launch-chat"), icon = G.MessagesSquare,
                subtitle = working, enabled = source.selected) {
                if (source.selected) {
                    close()
                    fleet.open(AgentPage(host, current, forceNew = true, launch = source, openTab = true))
                }
            }
            Rule()
            Detail(t(R.string.agent_tab_new), Modifier.testTag("launch-agent"), icon = G.Bot,
                subtitle = working, enabled = source.selected) {
                if (source.selected) {
                    close()
                    fleet.open(AgentTabPage(current))
                }
            }
            Rule()
            Detail(t(R.string.new_terminal), Modifier.testTag("launch-shell"), icon = G.SquareTerminal,
                subtitle = visibleText(folder).takeIf { working != null }, enabled = source.target.selected && !host.projects.changing) {
                if (source.target.selected) {
                    close()
                    host.projects.newTerminal(fleet, current)
                }
            }
        }
        Group {
            if (current.canFindFiles) {
                Detail(t(R.string.doc_open), Modifier.testTag("launch-find-file"), icon = G.TextSearch,
                    enabled = source.selected) {
                    if (source.selected) { close(); fleet.open(ProjectFilesPage(current, workspace = fleet)) }
                }
                Rule()
            }
            if (host.canUseFiles) {
                Detail(t(R.string.files), Modifier.testTag("launch-files"), icon = G.Folder,
                    enabled = source.selected) {
                    if (source.selected) { close(); fleet.open(FileBrowser(host, current)) }
                }
                Rule()
            }
            Detail(t(R.string.browser), Modifier.testTag("launch-browser"), icon = G.Globe) {
                close()
                fleet.open(BrowserPage(host))
            }
            Rule()
            Detail(t(R.string.terminal_overview), Modifier.testTag("launch-overview"), icon = G.LayoutGrid) {
                close()
                host.overview(true)
            }
        }
    }
}

@Composable
private fun ChatToggle(session: Session) {
    val focus = LocalFocusManager.current
    val chat = session.showChat
    Tool(if (chat) G.SquareTerminal else G.MessagesSquare,
        t(if (chat) R.string.terminal else R.string.agent_thread),
        Modifier.testTag(if (chat) "show-terminal" else "show-chat"), color = ink.tint) {
        if (session.active) {
            focus.clearFocus()
            session.presentChat(!chat)
        }
    }
}

@Composable
private fun RestorePanes(host: Computer) {
    Tool(G.Columns2, t(R.string.terminal_restore), Modifier.testTag("restore-panes")) { host.zoom() }
}

@Composable
internal fun FirstProject(fleet: Fleet, host: Computer) {
    val library = host.projects
    val workspaces = library.listing.workspaces.filter { it.id.isNotEmpty() }
    val only = workspaces.singleOrNull()
    if (workspaces.isNotEmpty()) {
        Detail(only?.let { visibleText(it.title()) } ?: t(R.string.projects),
            Modifier.testTag("first-saved-project"), icon = G.FolderOpen, enabled = library.available,
            subtitle = t(if (only == null) R.string.project_saved else R.string.project_open_terminal)) {
            if (only != null) library.activate(fleet, only) else fleet.open(Panel.Projects(host))
        }
        Rule()
    }
    Detail(t(R.string.project_add), Modifier.testTag("first-add-project"), icon = G.FolderPlus,
        subtitle = t(R.string.project_add_intro).takeIf { workspaces.isEmpty() }, enabled = host.interactive) {
        fleet.open(AddProject(host))
    }
}

@Composable
internal fun ProjectPicker(fleet: Fleet, page: Panel.Projects) {
    val host = page.host
    WatchSessionTitles(host)
    val focus = LocalFocusManager.current
    val rows by remember(page) { derivedStateOf { host.projects.search(page.query) } }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize()) {
        Top(t(if (page.board) R.string.workspace_board else R.string.projects), host.profile.name,
            { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(if (page.query == null) G.Search else G.X, t(if (page.query == null) R.string.search else R.string.clear),
                Modifier.testTag("project-search")) {
                page.query = if (page.query == null) "" else null
            }
            Tool(G.FolderPlus, t(R.string.project_add), Modifier.testTag("project-add"),
                enabled = host.interactive) { fleet.open(AddProject(host)) }
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("board-refresh"),
                enabled = host.interactive && !host.projects.changing) {
                scope.launch { host.projects.refresh(explicit = true) }
            }
        }
        page.query?.let { query ->
            Field(query, t(R.string.project_search), Modifier.padding(horizontal = 12.dp).testTag("project-query"),
                icon = G.Search, focus = true, submit = { focus.clearFocus() }) { page.query = it }
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val count = projectColumns
            FlowRow(Modifier.fillMaxWidth().padding(horizontal = 8.dp), maxItemsInEachRow = count,
                horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                val tab = if (count == 2) Modifier.weight(1f) else Modifier
                ProjectTab(G.List, t(R.string.project_list), "workspace-list", tab, !page.board) { page.board = false }
                ProjectTab(G.Columns2, t(R.string.board), "workspace-board", tab, page.board) { page.board = true }
                ProjectTab(G.ListChecks, t(R.string.tasks), "workspace-tasks", modifier = tab) { fleet.open(GitHubPage(host)) }
                ProjectTab(G.Bot, t(R.string.bots), "workspace-bots", modifier = tab, waiting = host.projects.botWaiting) {
                    fleet.open(BotsPage(host))
                }
            }
        }
        HorizontalDivider(color = ink.hairline)
        if (page.board) WorkspaceBoard(fleet, host, rows)
        else Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            ProjectRows(fleet, host, rows, page.query, page)
        }
    }
}

/** One shared preview per live conversation. The selected thread loads its own
 * history separately. Interactive programs never need a transcript request. */
@Composable
internal fun WatchSessionTitles(host: Computer) {
    val conversations by remember(host) { derivedStateOf { host.facts.values.any { it.conversation } } }
    if (!host.interactive || !conversations) return
    LaunchedEffect(host, host.connectionId, host.sidebar.inboxRevision) {
        try {
            host.agents.refresh()
        } catch (_: LinkException) {
            // Keep the terminal title and status during a failed refresh.
        }
    }
}

/** Keep all four destinations and drop targets visible at large text sizes. */
internal val BoxWithConstraintsScope.projectColumns: Int
    @Composable get() = if (maxWidth.value / LocalDensity.current.fontScale < 350f) 2 else 4

@Composable
internal fun WorkspaceSelector(
    host: Computer, selected: WorkspaceInfo?, enabled: Boolean, choose: (WorkspaceInfo) -> Unit,
) {
    var picking by remember(host.bridge) { mutableStateOf(false) }
    val title = t(R.string.project_select_workspace)
    Row(Modifier.fillMaxWidth().testTag("choose-workspace")
        .clickable(role = Role.Button, onClickLabel = title, enabled = enabled) { picking = true }
        .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Glyph(G.Folder, tint = ink.muted, size = 18.dp)
        Text(selected?.let { visibleText(it.title()) } ?: title, Modifier.weight(1f), fontWeight = FontWeight.Medium,
            fontSize = 15.sp, lineHeight = 20.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Glyph(G.ChevronDown, tint = ink.muted, size = 17.dp)
    }
    if (picking && enabled) Sheet(title, { picking = false }) {
        var query by remember { mutableStateOf("") }
        CopyText(host.profile.name)
        Field(query, t(R.string.project_search), icon = G.Search) { query = it }
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
            val rows = host.projects.search(query).filter { it.id.isNotEmpty() }
            if (rows.isEmpty()) item { CopyText(t(R.string.no_results)) }
            items(rows, key = { it.id }) { workspace ->
                Detail(visibleText(workspace.title()), icon = if (workspace.id == selected?.id) G.Check else G.Folder,
                    subtitle = visibleText(workspace.folder), hint = false) {
                    picking = false
                    choose(workspace)
                }
            }
        }
    }
}

@Composable
internal fun ProjectTab(
    icon: G, title: String, tag: String, modifier: Modifier = Modifier, active: Boolean = false,
    waiting: Boolean = false, tap: () -> Unit,
) {
    Column(modifier.testTag(tag).selectable(active, role = Role.Tab, onClick = tap).heightIn(min = 48.dp),
        verticalArrangement = Arrangement.Center) {
        val tint = if (active) ink.tint else ink.muted
        Row(Modifier.padding(horizontal = 10.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            ProjectGlyph(icon, tint, 17.dp, waiting)
            Text(title, fontSize = 14.sp, color = tint, fontWeight = FontWeight.Medium)
        }
    }
}

@Composable
internal fun ProjectGlyph(icon: G, tint: Color, size: Dp, waiting: Boolean) {
    Box {
        Glyph(icon, tint = tint, size = size)
        if (waiting) {
            val hint = t(R.string.bot_needs_input)
            Spacer(Modifier.testTag("bots-waiting").align(Alignment.TopEnd).offset(3.dp, (-3).dp)
                .size(8.dp).clip(RoundedCornerShape(4.dp)).background(ink.warning)
                .semantics { contentDescription = hint })
        }
    }
}
