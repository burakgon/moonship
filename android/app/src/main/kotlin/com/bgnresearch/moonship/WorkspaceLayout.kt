package com.bgnresearch.moonship

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToLong

/** Keep the canvas at one composition site as tools open and close. A fold
 * still belongs to the pane planner, and an IME resize must not change modes. */
@Composable
internal fun WorkspaceLayout(
    state: WorkspaceState, width: Dp, height: Dp, wide: Boolean, content: @Composable ColumnScope.() -> Unit,
) {
    val host = state.host
    val fleet = state.fleet
    WatchSessionTitles(host)
    val window = LocalWindowInfo.current.containerSize
    val tablet = host.profile.isBridge && LocalFold.current == null && width >= 840.dp &&
        with(LocalDensity.current) { window.height.toDp() } >= 540.dp
    val frame = tablet && !host.fullScreen
    val both = width >= if (largeText) 1180.dp else 1040.dp
    val library = host.projects
    val showTools = frame && (library.showContext ?: (both && host.selectedSession != null))
    val showProjects = frame && library.showProjects && (both || !showTools)
    val current = host.selectedSession
    val toggleProjects = {
        library.showProjects = !showProjects
        if (library.showProjects && !both) library.showContext = false
    }
    val toggleTools = { library.showContext = !showTools }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().weight(1f)) {
            if (frame) {
                WorkspaceRail(fleet, host, showProjects, toggleProjects)
                if (showProjects) {
                    Column(Modifier.width((width * .19f).coerceIn(216.dp, 288.dp)).fillMaxHeight()) {
                        ProjectSidebar(fleet, host)
                    }
                }
                VerticalDivider(color = ink.hairline)
            }
            Column(Modifier.weight(1f).fillMaxHeight()) {
                if (!host.fullScreen) {
                    // Keep sibling tabs reachable above a phone keyboard without
                    // reserving a second toolbar on very short or enlarged layouts.
                    val siblings = !wide && !largeText && host.profile.isBridge &&
                        library.tabs.size + library.documents.size > 1
                    val tabs = current != null && height >= if (siblings) 336.dp else 410.dp
                    when {
                        frame -> {
                            val actions: @Composable RowScope.() -> Unit = {
                                Tool(G.Ellipsis, t(R.string.more_tools), Modifier.testTag("workspace-tools"), color = ink.muted) {
                                    if (current == null) fleet.open(Panel.Tools) else state.actions = Target(current)
                                }
                                if (!showTools) ContextToggle(false, toggleTools)
                            }
                            Box(Modifier.fillMaxWidth().testTag("workspace-heading")
                                .paneArea(state.drag, PaneArea.Computer, host)) {
                                if (current == null) Row(Modifier.fillMaxWidth().background(ink.layer),
                                    horizontalArrangement = Arrangement.End, content = actions)
                                else WorkspaceTabs(state, trailing = actions)
                            }
                        }
                        host.profile.isBridge -> ProjectHeader(state, tabs, width)
                        else -> {
                            WorkspaceHeader(state, wide, tabs)
                            if (tabs) Destinations(fleet, host, LaunchPoint.Workspace)
                        }
                    }
                    HorizontalDivider(color = ink.hairline)
                }
                content()
            }
            if (showTools) {
                VerticalDivider(color = ink.hairline)
                Column(Modifier.width((width * .21f).coerceIn(256.dp, 336.dp)).fillMaxHeight()) {
                    ContextPanel(fleet, host, toggleTools)
                }
            }
        }
        if (frame) WorkspaceStatus(host)
    }
}

@Composable
private fun WorkspaceRail(fleet: Fleet, host: Computer, projects: Boolean, toggle: () -> Unit) {
    Column(Modifier.width(52.dp).fillMaxHeight().testTag("workspace-rail"),
        horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            Image(painterResource(R.drawable.moonship_mark), null, Modifier.size(48.dp))
            RailAction(G.Folders, t(R.string.projects), "project-toggle", projects, action = toggle)
            RailAction(G.MessagesSquare, t(R.string.agents), "workspace-agents") { fleet.openAgents(host) }
            RailAction(G.Columns2, t(R.string.workspace_board), "workspace-board") {
                fleet.open(Panel.Projects(host, board = true))
            }
            RailAction(G.ListChecks, t(R.string.github_tasks), "workspace-tasks") { fleet.open(GitHubPage(host)) }
            RailAction(G.Bot, t(R.string.bots), "workspace-bots", waiting = host.projects.botWaiting) {
                fleet.open(BotsPage(host))
            }
            ActivityTool(fleet)
            RailAction(G.List, t(R.string.all_terminals), "workspace-sessions") { fleet.open(Panel.Terminals(host)) }
        }
        RailAction(G.Laptop, t(R.string.computers), "computers") { fleet.home() }
        RailAction(G.Settings, t(R.string.settings), "project-settings") { fleet.open(Panel.Settings) }
    }
}

@Composable
internal fun RailAction(
    icon: G, title: String, tag: String, active: Boolean = false, waiting: Boolean = false, action: () -> Unit,
) {
    Box(Modifier.size(48.dp).testTag(tag).clip(RoundedCornerShape(10.dp))
        .semantics { contentDescription = title; selected = active }
        .clickable(role = Role.Button, onClick = action), contentAlignment = Alignment.Center) {
        Box(Modifier.size(36.dp).clip(RoundedCornerShape(8.dp)).background(if (active) ink.raised else ink.base),
            contentAlignment = Alignment.Center) {
            ProjectGlyph(icon, if (active) ink.text else ink.muted, 20.dp, waiting)
        }
    }
}

@Composable
private fun ProjectSidebar(fleet: Fleet, host: Computer) {
    var query by remember(host) { mutableStateOf<String?>(null) }
    val rows by remember(host) { derivedStateOf { host.projects.search(query) } }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).testTag("workspace-projects").clickable(role = Role.Button) {
            fleet.open(Panel.Projects(host))
        }) {
            Text(t(R.string.projects), Modifier.semantics { heading() }, fontSize = 14.sp,
                lineHeight = 19.sp, fontWeight = FontWeight.SemiBold)
            Text(if (fleet.saved.size > 1) t(R.string.all_computers) else host.profile.name,
                color = ink.muted, fontSize = 12.sp, lineHeight = 16.sp,
                overflow = TextOverflow.Ellipsis, maxLines = 1)
        }
        Tool(if (query == null) G.Search else G.X, t(if (query == null) R.string.search else R.string.clear),
            Modifier.testTag("project-search"), color = ink.muted) { query = if (query == null) "" else null }
        Tool(G.FolderPlus, t(R.string.project_add), Modifier.testTag("project-add"), color = ink.muted,
            enabled = host.interactive) { fleet.open(AddProject(host)) }
    }
    query?.let { text ->
        Field(text, t(R.string.search), Modifier.testTag("project-query").padding(horizontal = 8.dp), focus = true) {
            query = it
        }
    }
    ProjectRows(fleet, host, rows, query) { query = null }
}

@Composable
private fun WorkspaceStatus(host: Computer) {
    val workspace = host.projects.active
    val terminal = host.selectedSession
    val document = terminal?.document
    val conversation = terminal?.showChat == true && document == null
    val location = when {
        document != null -> document.path
        terminal == null -> ""
        workspace == null -> terminal.facts.folder
        terminal.facts.folder == workspace.folder -> workspace.project
        terminal.facts.folder.startsWith(workspace.folder.trimEnd('/') + "/") ->
            workspace.project + "/" + terminal.facts.folder.removePrefix(workspace.folder.trimEnd('/') + "/")
        else -> terminal.facts.folder
    }
    val route = when {
        host.link?.direct != null -> "Direct"
        host.link?.login != null -> "SSH"
        else -> host.status()
    }
    HorizontalDivider(color = ink.hairline)
    Row(Modifier.fillMaxWidth().heightIn(min = 25.dp).padding(horizontal = 12.dp, vertical = 3.dp)
        .testTag("workspace-status"), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        Spacer(Modifier.size(7.dp).clip(RoundedCornerShape(4.dp)).background(host.indicator()))
        Text(host.profile.name, Modifier.widthIn(max = 190.dp), fontSize = 12.sp, lineHeight = 16.sp,
            color = ink.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(route, fontSize = 12.sp, lineHeight = 16.sp, color = ink.muted)
        if (workspace != null && workspace.branch.isNotBlank()) {
            Glyph(G.GitBranch, tint = ink.muted, size = 13.dp)
            Text(visibleText(workspace.branch), Modifier.widthIn(max = 210.dp), color = ink.muted, fontSize = 12.sp,
                lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(visibleText(location), Modifier.weight(1f), fontSize = 12.sp,
            lineHeight = 16.sp, color = ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (document != null && document.dirty) Text(t(R.string.file_draft), fontSize = 12.sp, color = ink.tint)
        if (conversation) Text(terminal.activitySummary(), Modifier.widthIn(max = 270.dp),
            fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = ink.muted)
        else if (document == null) terminal?.screen?.let { screen ->
            Text("${screen.columns} × ${screen.rows}", fontSize = 12.sp, lineHeight = 16.sp, color = ink.muted)
        }
        host.health.latency?.let { Text(t(R.string.time_ms, it.roundToLong()),
            fontSize = 12.sp, lineHeight = 16.sp, color = ink.muted) }
    }
}
