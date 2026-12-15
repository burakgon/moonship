package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GitHubTask
import com.bgnresearch.moonship.bridge.GitHubTask.Kind
import com.bgnresearch.moonship.bridge.GitHubTask.State
import com.bgnresearch.moonship.bridge.GitHubTasks
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.launch

/** Only an explicit visit to Tasks asks gh on the selected computer.
 * Changing workspace discards the previous repository and every action. */
internal class GitHubPage(val host: Computer, initial: WorkspaceInfo? = host.projects.active) : TaskPanel() {
    private val origin = host.bridge
    private var id by mutableStateOf(initial?.id.orEmpty())
    val current get() = host.interactive && origin != null && origin === host.bridge
    val workspace get() = host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.id == id }
    val available get() = current && !busy && host.projects.available
    var report by mutableStateOf<GitHubTasks?>(null)
        private set
    var detail by mutableStateOf<String?>(null)
        private set
    var selected by mutableStateOf<GitHubTask?>(null)
    var board by mutableStateOf(true)
    var status by mutableStateOf<State?>(null)
    var filter by mutableStateOf<Kind?>(null)
        private set
    var query by mutableStateOf<String?>(null)

    init { refresh() }

    fun chooseKind(value: Kind?) {
        filter = value
        if (value == Kind.Issue && status.pullOnly) status = null
    }

    fun choose(value: WorkspaceInfo) {
        if (!available || value !in host.projects.listing.workspaces) return
        id = value.id
        filter = null
        status = null
        query = null
        refresh()
    }

    fun refresh() {
        val row = workspace ?: return
        if (!current || busy) return
        selected = null
        report = null
        detail = null
        run(onError = {
            detail = if (it is LinkException && it.failure == Failure.Remote) it.detail?.take(512)?.let(::visibleText) else null
            problem = it.projectMessage()
        }) {
            val result = ProjectDirectory(host::request).github(row.id)
            if (current && row.id == workspace?.id) report = result
        }
    }

    fun confirmed(fleet: Fleet, item: GitHubTask) {
        val row = workspace ?: return
        if (!available || fleet.panel !== this || item !== selected || item.kind != Kind.Issue ||
            item !in report?.items.orEmpty()) return
        // Drop the reviewed state before writing. Even if the reply is lost,
        // another write requires a fresh lookup and confirmation.
        selected = null
        report = null
        host.projects.changeIssue(fleet, row, item, ::refresh)
    }

    fun startWorkspace(fleet: Fleet, row: WorkspaceInfo, item: GitHubTask) {
        if (!available || host.workspaceOpening || fleet.panel !== this || fleet.selected !== host || fleet.locked ||
            item !== selected || item !in report?.items.orEmpty() || row != workspace
        ) return
        selected = null
        fleet.open(WorkspacePage(host, row, item))
    }
}

@Composable
internal fun GitHubScreen(fleet: Fleet, page: GitHubPage) {
    val host = page.host
    val library = host.projects
    val focus = LocalFocusManager.current
    val window = LocalWindowInfo.current.containerSize
    val wide = with(LocalDensity.current) {
        window.height.toDp() >= 540.dp && window.width.toDp() >= if (largeText) 1100.dp else 840.dp
    }
    val board = wide && page.board
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.github_tasks), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(if (page.query == null) G.Search else G.X, t(if (page.query == null) R.string.search else R.string.clear),
                Modifier.testTag("task-search")) {
                page.query = if (page.query == null) "" else null
            }
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("tasks-refresh"),
                enabled = page.available && page.workspace != null, onClick = page::refresh)
        }
        if (library.legacy || !page.current) {
            CopyText(t(if (library.legacy) R.string.project_old else R.string.project_offline), Modifier.padding(16.dp))
            return
        }
        val workspace = page.workspace
        WorkspaceSelector(host, workspace, page.available, page::choose)
        if (workspace == null) {
            CopyText(t(R.string.task_need_workspace), Modifier.padding(16.dp))
            return
        }
        page.query?.let {
            Field(it, t(R.string.task_search), Modifier.padding(horizontal = 12.dp).testTag("task-query"),
                icon = G.Search, focus = true, submit = { focus.clearFocus() }) { value -> page.query = value }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp)) {
            FlowRow(Modifier.weight(1f)) {
                ProjectTab(G.ListChecks, t(R.string.task_all), "tasks-all", active = page.filter == null) { page.chooseKind(null) }
                ProjectTab(G.CircleDot, t(R.string.task_issues), "tasks-issues", active = page.filter == Kind.Issue) {
                    page.chooseKind(Kind.Issue)
                }
                ProjectTab(G.GitPullRequest, t(R.string.task_pulls), "tasks-pulls", active = page.filter == Kind.Pull) {
                    page.chooseKind(Kind.Pull)
                }
            }
            if (wide) {
                ProjectTab(G.Columns2, t(R.string.board), "tasks-board", active = board) {
                    page.status = null
                    page.board = true
                }
                ProjectTab(G.List, t(R.string.project_list), "tasks-list", active = !board) { page.board = false }
            }
        }
        HorizontalDivider(color = ink.hairline)
        if (page.busy || library.changing) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.problemText(), page::refresh)
        val scope = rememberCoroutineScope()
        ErrorNote(library.detail ?: library.failure?.let { t(it) }) {
            scope.launch { library.refresh() }
            if (page.report == null) page.refresh()
        }
        val report = page.report ?: return
        val query = page.query?.trim().orEmpty()
        val matches = report.items.filter { item ->
            (page.filter == null || item.kind == page.filter) &&
                (board || page.status == null || item.state == page.status) &&
                (item.title.contains(query, true) || item.reference.contains(query, true) || item.author.contains(query, true))
        }
        val content = if (board) Modifier else Modifier.widthIn(max = 840.dp)
        Row(content.fillMaxWidth().padding(start = 16.dp, end = 6.dp).heightIn(min = 40.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(report.repository, Modifier.weight(1f).semantics { heading() }, color = ink.muted,
                fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (!board) TaskStatusPicker(page)
        }
        if (matches.isEmpty()) CopyText(
            if (report.items.isEmpty()) t(R.string.task_empty, report.repository) else t(R.string.no_results),
            Modifier.padding(16.dp))
        if (board) GitHubBoard(matches, workspace.issue) { page.selected = it }
        else Box(content) { TaskRows(matches, workspace.issue, cards = false) { page.selected = it } }
        page.selected?.let { item ->
            if (item in report.items) TaskActions(fleet, page, workspace, item)
        }
    }
}

// Projects v1 sends safe text. Localize the common setup prompts and
// preserve explanations from newer computers that we do not recognize.
@Composable
private fun GitHubPage.problemText() = when (val message = detail) {
    "Choose a Git workspace with a github.com origin on this computer." -> t(R.string.task_need_workspace)
    "Install GitHub CLI (gh) on this computer, then refresh Tasks." -> t(R.string.task_install_gh)
    "Check your connection and run gh auth login --hostname github.com on this computer." ->
        t(R.string.task_sign_in, "gh auth login --hostname github.com")
    else -> message ?: problem?.let { t(it) }
}

@Composable
private fun GitHubTask.subtitle(): String {
    val reference = t(if (kind == Kind.Issue) R.string.task_issue_number else R.string.task_pull_number, number)
    return listOf(reference, state.label(), author).filter { it.isNotBlank() }.joinToString(" · ")
}

private val taskStates = listOf(State.Open, State.Draft, State.Closed, State.Merged)
private val State?.pullOnly get() = this == State.Draft || this == State.Merged

@Composable
private fun TaskStatusPicker(page: GitHubPage) {
    val filter = t(R.string.task_status)
    val any = t(R.string.task_any_status)
    var choosing by remember { mutableStateOf(false) }
    Row(Modifier.testTag("tasks-status").heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = filter) {
        choosing = true
    }.padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(page.status?.label(plural = true) ?: any, fontSize = 14.sp, color = ink.tint)
        Glyph(G.ChevronDown, size = 16.dp)
    }
    if (choosing) Sheet(filter, { choosing = false }) {
        Group {
            for (state in listOf(null) + taskStates) {
                if (page.filter == Kind.Issue && state.pullOnly) continue
                val active = page.status == state
                val tag = state?.name?.lowercase() ?: "all"
                Detail(state?.label(plural = true) ?: any, Modifier.testTag("status-$tag").semantics { selected = active },
                    icon = if (active) G.CircleCheck else G.Circle, tone = state?.tone() ?: ink.tint, hint = false) {
                    choosing = false
                    page.status = state
                }
            }
        }
    }
}

@Composable
private fun State.label(plural: Boolean = false) = t(when (this) {
    State.Open -> R.string.task_open
    State.Draft -> if (plural) R.string.task_drafts else R.string.task_draft
    State.Closed -> R.string.task_closed
    State.Merged -> R.string.task_merged
})

@Composable
private fun State.tone() = when (this) {
    State.Open -> ink.good
    State.Draft -> ink.warning
    State.Closed -> ink.muted
    State.Merged -> ink.tint
}

/** A view of the same GitHub report as the list. No workspace stages
 * or drop targets here. Only the reviewed issue action can change state. */
@Composable
private fun GitHubBoard(tasks: List<GitHubTask>, issue: String, select: (GitHubTask) -> Unit) {
    val lanes = tasks.groupBy { it.state }
    Row(Modifier.fillMaxSize()) {
        for (state in taskStates) {
            if (state != State.Open) VerticalDivider(color = ink.hairline)
            val items = lanes[state].orEmpty()
            Column(Modifier.weight(1f).testTag("github-lane-${state.name.lowercase()}")) {
                LaneHeader(state.label(plural = true), state.tone(), items.size)
                TaskRows(items, issue, cards = true, select)
            }
        }
    }
}

@Composable
private fun TaskRows(tasks: List<GitHubTask>, issue: String, cards: Boolean, select: (GitHubTask) -> Unit) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(if (cards) 9.dp else 0.dp),
        verticalArrangement = Arrangement.spacedBy(if (cards) 8.dp else 0.dp)) {
        items(tasks, key = { it.reference }) { item ->
            TaskRow(item, issue.equals(item.reference, ignoreCase = true), cards) { select(item) }
        }
    }
}

@Composable
private fun TaskRow(task: GitHubTask, linked: Boolean, card: Boolean, open: () -> Unit) {
    val tone = task.state.tone()
    val tag = if (linked) "task-linked-${task.number}" else "task-${task.number}"
    val surface = if (card) Modifier.clip(RoundedCornerShape(12.dp)).background(ink.layer) else Modifier
    Row(Modifier.fillMaxWidth().testTag(tag).then(surface).clickable(role = Role.Button, onClick = open)
        .padding(horizontal = if (card) 12.dp else 16.dp, vertical = 13.dp), horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Glyph(if (task.kind == Kind.Issue) G.CircleDot else G.GitPullRequest, tint = tone, size = 19.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(task.title, fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium, maxLines = 3,
                overflow = TextOverflow.Ellipsis)
            Text(task.subtitle() + if (linked) " · " + t(R.string.task_linked) else "",
                fontSize = 13.sp, lineHeight = 18.sp, color = tone)
        }
        if (linked) Glyph(G.Link, tint = ink.tint, size = 16.dp)
        else if (!card) Glyph(G.ChevronRight, tint = ink.quiet, size = 16.dp)
    }
}

@Composable
private fun TaskActions(fleet: Fleet, page: GitHubPage, workspace: WorkspaceInfo, item: GitHubTask) {
    val close = { page.selected = null }
    var web by remember(item) { mutableStateOf<WebInvitation?>(null) }
    var confirming by remember(item) { mutableStateOf(false) }
    val closing = item.state == State.Open
    val action = t(if (closing) R.string.task_close else R.string.task_reopen)
    if (confirming) {
        Confirm(t(if (closing) R.string.task_close_check else R.string.task_reopen_check, item.reference),
            t(R.string.task_confirm, page.host.profile.name, item.title.take(160)), action, close, danger = closing) {
            page.confirmed(fleet, item)
        }
        return
    }
    web?.let {
        WebReview(it, close)
        return
    }
    Sheet(item.reference, close) {
        Text(item.title, fontWeight = FontWeight.Medium)
        CopyText(item.subtitle())
        CopyText(page.host.profile.name)
        Detail(t(R.string.project_new), Modifier.testTag("task-create-workspace"), icon = G.GitBranch,
            subtitle = t(R.string.task_new_link, item.reference), enabled = page.available && !page.host.workspaceOpening) {
            page.startWorkspace(fleet, workspace, item)
        }
        val linked = workspace.issue.equals(item.reference, ignoreCase = true)
        val hint = if (!linked && workspace.issue.isNotEmpty()) t(R.string.task_replace, workspace.issue)
            else t(R.string.task_local)
        Detail(t(if (linked) R.string.task_unlink else R.string.task_link, visibleText(workspace.title())),
            Modifier.testTag(if (linked) "task-unlink" else "task-link"), subtitle = hint,
            icon = if (linked) G.LinkBroken else G.Link, enabled = page.available, hint = false) {
            if (page.selected === item && fleet.panel === page && page.available) {
                close()
                page.host.projects.link(fleet, workspace, item.takeUnless { linked })
            }
        }
        Detail(t(R.string.task_view_web), Modifier.testTag("task-web"), icon = G.ExternalLink, subtitle = item.url) {
            web = WebInvitation(page.host, item.url)
        }
        if (item.kind == Kind.Issue) Detail(action, Modifier.testTag("task-change-state"),
            icon = if (closing) G.CircleCheck else G.RotateCcw, enabled = page.available,
            danger = closing, subtitle = t(R.string.task_shared)) { confirming = true }
    }
}
