package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.WorkspaceStage
import com.bgnresearch.moonship.bridge.WorkspaceStage.*
import kotlinx.coroutines.launch

@Composable
private fun WorkspaceStage.title() = t(when (this) {
    Todo -> R.string.board_todo
    Doing -> R.string.board_doing
    Review -> R.string.board_review
    Done -> R.string.board_done
})

@Composable
private fun WorkspaceStage.tone() = when (this) {
    Todo -> ink.quiet
    Doing -> ink.tint
    Review -> ink.warning
    Done -> ink.good
}

@Composable
internal fun WorkspaceBoard(fleet: Fleet, host: Computer, rows: List<WorkspaceInfo>) {
    val library = host.projects
    val scope = rememberCoroutineScope()
    if (library.legacy) {
        CopyText(t(R.string.project_old), Modifier.padding(16.dp))
        return
    }
    ErrorNote(library.detail ?: library.failure?.let { t(it) }) { scope.launch { library.refresh() } }
    if (!host.interactive) ErrorNote(t(R.string.project_offline))
    val lanes = rows.filter { it.id.isNotEmpty() }.groupBy { it.stage }
    val stages = WorkspaceStage.entries
    val pager = rememberPagerState(initialPage = (library.active?.stage ?: Doing).ordinal) { stages.size }
    var options by remember(host.bridge) { mutableStateOf<WorkspaceInfo?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= if (largeText) 1100.dp else 840.dp
        val drag = remember(host.bridge, wide) {
            BoardDrag { workspace, stage ->
                library.move(fleet, workspace, stage) {
                    if (!wide) scope.launch { pager.scrollToPage(stage.ordinal) }
                }
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                for (stage in stages) {
                    if (stage != Todo) VerticalDivider(color = ink.hairline)
                    val cards = lanes[stage].orEmpty()
                    Column(Modifier.weight(1f).dropTarget(stage, drag)) {
                        LaneHeader(stage.title(), stage.tone(), cards.size)
                        WorkspaceCards(fleet, host, cards, drag) { options = it }
                    }
                }
            }
        } else {
            val count = projectColumns
            Column {
                FlowRow(Modifier.fillMaxWidth(), maxItemsInEachRow = count) {
                    for (stage in stages) {
                        val active = stage.ordinal == pager.currentPage
                        LaneHeader(stage.title(), stage.tone(), lanes[stage].orEmpty().size, Modifier.weight(1f).dropTarget(stage, drag)
                            .testTag("board-lane-${stage.key}").selectable(active, role = Role.Tab) {
                                scope.launch { pager.animateScrollToPage(stage.ordinal) }
                            }, active)
                    }
                }
                HorizontalPager(pager, Modifier.weight(1f), verticalAlignment = Alignment.Top) { index ->
                    WorkspaceCards(fleet, host, lanes[stages[index]].orEmpty(), drag) { options = it }
                }
            }
        }
        drag.card?.let { card ->
            Box(Modifier.fillMaxSize().onGloballyPositioned { drag.origin = it.positionInRoot() }) {
                Text(visibleText(card.title()), Modifier.offset {
                    (drag.point - drag.origin - Offset(56.dp.toPx(), 64.dp.toPx())).round()
                }.widthIn(max = 200.dp).clip(RoundedCornerShape(8.dp)).background(ink.raised).padding(10.dp),
                    fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        options?.let { workspace ->
            WorkspaceOptions(fleet, host, workspace, { options = null }) { drag.move(workspace, it) }
        }
    }
}

@Composable
internal fun LaneHeader(title: String, dot: Color, count: Int, modifier: Modifier = Modifier, active: Boolean? = null) {
    Column(modifier.fillMaxWidth().semantics { heading() }.heightIn(min = 54.dp),
        verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        val color = if (active == false) ink.muted else ink.text
        Row(Modifier.padding(horizontal = 7.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
            if (active == null) Text(title, Modifier.weight(1f), color = color, fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold)
            Text("$count", color = color, fontSize = 13.sp, lineHeight = 17.sp)
        }
        if (active != null) Text(title, color = color, fontWeight = FontWeight.Medium,
            fontSize = 12.sp, lineHeight = 15.sp)
        Spacer(Modifier.height(4.dp))
        Spacer(Modifier.height(2.dp).fillMaxWidth().background(if (active == true) dot else ink.base))
    }
}

internal fun WorkspaceInfo.title() = if (branch.isBlank()) project else "$project · $branch"

@Composable
internal fun WorkspaceOptions(
    fleet: Fleet, host: Computer, workspace: WorkspaceInfo, close: () -> Unit, move: (WorkspaceStage) -> Unit,
) {
    val library = host.projects
    if (workspace !in library.listing.workspaces) return
    var forgetting by remember { mutableStateOf(false) }
    if (forgetting) {
        Confirm(t(R.string.project_forget), t(R.string.project_forget_check, visibleText(workspace.folder),
            host.profile.name), t(R.string.project_forget), close, danger = true) {
            close()
            library.forget(fleet, workspace)
        }
        return
    }
    Sheet(visibleText(workspace.title()), close) {
        CopyText(host.profile.name + " · " + visibleText(workspace.folder))
        if (workspace.git) {
            val source = workspace.terminals.mapNotNull(host.sessions::get).firstOrNull {
                !it.closing && !it.ended && it.facts.exitStatus == null && it.facts.folder == workspace.folder
            }
            Detail(t(R.string.project_new), Modifier.testTag("project-new-workspace"), icon = G.GitBranch,
                enabled = library.available && !host.workspaceOpening) {
                close()
                if (source == null && fleet.selected === host && !fleet.locked) fleet.open(WorkspacePage(host, workspace))
                else if (source != null && Target(source).valid && source.facts.folder == workspace.folder &&
                    fleet.selected === host && !fleet.locked) {
                    if (!source.active) host.select(source.id)
                    fleet.open(WorkspacePage(source, createFirst = true))
                } else host.notice = R.string.project_changed
            }
        }
        Detail(t(R.string.github_tasks), Modifier.testTag("project-tasks"), icon = G.ListChecks,
            enabled = library.available) {
            close()
            fleet.open(GitHubPage(host, workspace))
        }
        if (workspace.issue.isNotEmpty()) {
            Detail(t(R.string.project_unlink, workspace.issue), Modifier.testTag("project-unlink"), icon = G.LinkBroken,
                subtitle = t(R.string.task_local), hint = false, enabled = library.available) {
                close()
                library.link(fleet, workspace, null)
            }
        }
        if (workspace.terminals.isEmpty()) {
            Detail(t(R.string.project_forget), Modifier.testTag("project-forget"), icon = G.Trash,
                danger = true, enabled = library.available, hint = false) { forgetting = true }
        }
        Section(t(R.string.board_move))
        Group {
            for (stage in WorkspaceStage.entries) Detail(stage.title(), Modifier.testTag("board-move-${stage.key}"),
                icon = if (stage == workspace.stage) G.CircleCheck else G.Circle, tone = stage.tone(),
                enabled = library.available && stage != workspace.stage, hint = false) {
                close()
                move(stage)
            }
        }
        CopyText(t(R.string.board_local, host.profile.name))
    }
}

/** Local pointer drag only. Nothing enters the clipboard or another app.
 * On phones the four persistent stage tabs are also drop targets. */
private class BoardDrag(val move: (WorkspaceInfo, WorkspaceStage) -> Unit) {
    val targets = mutableMapOf<WorkspaceStage, Rect>()
    var origin by mutableStateOf(Offset.Zero)
    var point by mutableStateOf(Offset.Zero)
    var card by mutableStateOf<WorkspaceInfo?>(null)
    val target get() = targets.entries.firstOrNull { point in it.value }?.key.takeIf { card != null }
}

@Composable
private fun Modifier.dropTarget(stage: WorkspaceStage, drag: BoardDrag) =
    onGloballyPositioned { drag.targets[stage] = it.boundsInRoot() }
        .background(if (drag.target == stage) stage.tone().copy(alpha = 0.14f) else Color.Transparent)

@Composable
private fun Modifier.dragCard(item: WorkspaceInfo, drag: BoardDrag, enabled: Boolean): Modifier {
    var origin by remember { mutableStateOf(Offset.Zero) }
    return onGloballyPositioned { origin = it.positionInRoot() }.pointerInput(item, drag, enabled) {
        if (!enabled) return@pointerInput
        try {
            detectDragGesturesAfterLongPress(
                onDragStart = { drag.point = origin + it; drag.card = item },
                onDragCancel = { drag.card = null },
                onDragEnd = {
                    val target = drag.target
                    drag.card = null
                    if (target != null) drag.move(item, target)
                },
                onDrag = { change, delta -> change.consume(); drag.point += delta },
            )
        } finally {
            if (drag.card == item) drag.card = null
        }
    }
}

@Composable
private fun WorkspaceCards(
    fleet: Fleet, host: Computer, cards: List<WorkspaceInfo>, drag: BoardDrag, options: (WorkspaceInfo) -> Unit,
) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(9.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (cards.isEmpty()) item {
            CopyText(t(R.string.board_empty), Modifier.padding(10.dp))
        }
        items(cards, key = { it.id }) { workspace ->
            val terminal = host.projects.destination(workspace)
            val active = terminal?.active == true
            val info = terminal?.facts
            val shape = RoundedCornerShape(12.dp)
            val actions = t(R.string.board_actions, visibleText(workspace.title()))
            val enabled = host.projects.available
            Column(Modifier.fillMaxWidth().testTag("board-card-${workspace.stage.key}")
                .clip(shape).background(ink.layer)
                .then(if (active) Modifier.border(1.dp, ink.tint, shape) else Modifier)
                .dragCard(workspace, drag, enabled)
                .semantics {
                    if (enabled) customActions = listOf(CustomAccessibilityAction(actions) { options(workspace); true })
                }
                .onPreviewKeyEvent { key ->
                    val menu = key.key == Key.Menu || key.key == Key.F10 && key.isShiftPressed
                    if (enabled && menu && key.type == KeyEventType.KeyDown) {
                        options(workspace)
                        true
                    } else false
                }
                .selectable(active, role = Role.Button, enabled = enabled) { host.projects.activate(fleet, workspace) }
                .padding(start = 13.dp, bottom = 13.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(visibleText(workspace.project), Modifier.weight(1f), fontSize = 15.sp, lineHeight = 20.sp,
                        fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Tool(G.Ellipsis, actions, Modifier.testTag("board-actions"), color = ink.muted, enabled = enabled) {
                        options(workspace)
                    }
                }
                Column(Modifier.padding(end = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    BoardLine(if (workspace.git) G.GitBranch else G.Folder,
                        workspace.branch.ifEmpty { workspace.folder })
                    if (workspace.issue.isNotEmpty()) BoardLine(G.Link, workspace.issue)
                    if (info == null) BoardLine(G.Play, t(R.string.board_closed))
                    else {
                        val count = workspace.terminals.size
                        val agents = workspace.terminals.mapNotNull(host.sessions::get)
                            .filter { it.facts.conversation || it.facts.needsAttention || it.facts.status == "working" }
                            .sortedBy { activityGroup(it.facts, true, it.latestTurn)?.ordinal ?: Int.MAX_VALUE }
                        if (terminal !in agents) {
                            val label = if (count > 1) info.label + " · " +
                                pluralStringResource(R.plurals.terminal_count, count, count) else info.label
                            BoardLine(info.icon, label)
                        } else if (agents.size < count) {
                            BoardLine(G.SquareTerminal, pluralStringResource(R.plurals.terminal_count, count, count))
                        }
                        if (agents.isNotEmpty()) {
                            var all by remember(workspace.id) { mutableStateOf(false) }
                            Column {
                                HorizontalDivider(color = ink.hairline)
                                for (session in if (all) agents else agents.take(3)) key(session) {
                                    SessionLeaf(session, workspace, board = true) {
                                        host.projects.activateTab(fleet, workspace, session)
                                    }
                                }
                                if (agents.size > 3) TextButton({ all = !all }) {
                                    Text(t(if (all) R.string.workspace_fold else R.string.workspace_unfold, workspace.title()))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun BoardLine(icon: G, label: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
        val tone = ink.muted
        Glyph(icon, tint = tone, size = 15.dp)
        Text(visibleText(label), color = tone, fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2,
            overflow = TextOverflow.Ellipsis)
    }
}
