package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.WorkspaceLocation
import com.bgnresearch.moonship.bridge.WorkspaceProject
import com.bgnresearch.moonship.bridge.WorkspaceTree

@Composable
internal fun WorkspacesScreen(fleet: Fleet, page: WorkspacePage) {
    val host = page.host
    val back = { page.previous(fleet) }
    BackHandler(onBack = back)
    val project = page.project
    val loading = host.workspaceOpening
    val initial = page.terminal?.facts?.folder.orEmpty()
    LaunchedEffect(host.interactive, initial.isEmpty(), loading) {
        if (host.interactive && initial.isNotEmpty() && !loading && !page.busy && project == null &&
            page.step == WorkspaceStep.List && (page.problem == null || page.problem == R.string.project_folder_changed)
        ) page.refresh()
    }
    Box(Modifier.fillMaxSize()) {
        if (loading) {
            Column(
                Modifier.fillMaxSize().padding(22.dp), verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                CircularProgressIndicator(Modifier.size(28.dp))
                Spacer(Modifier.height(18.dp))
                Text(t(R.string.project_opening))
                Spacer(Modifier.height(10.dp))
                TextButton(onClick = back) { Text(t(R.string.project_background)) }
            }
        } else if (page.saved != null) {
            when {
                project == null || page.base == null -> Page(t(R.string.project_new), back, host.profile.name) {
                    if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                    else ErrorNote(t(page.status ?: R.string.project_no_history), page::refresh)
                }
                page.step == WorkspaceStep.Bases -> BaseList(page, project, back)
                else -> WorkspaceForm(fleet, page, project)
            }
        } else {
            TwoPanes(
                showDetail = page.step != WorkspaceStep.List,
                master = { expanded -> WorkspaceList(fleet, page, expanded) },
                detail = {
                    when (page.step) {
                        WorkspaceStep.Folders -> ProjectFolders(fleet, page)
                        WorkspaceStep.Sessions -> if (project != null) page.workspace?.let {
                            Sessions(fleet, page, project, it, back)
                        }
                        WorkspaceStep.List -> project?.workspaces?.firstOrNull { it.current }?.let {
                            Sessions(fleet, page, project, it, back)
                        } ?: ProjectStart(page)
                        WorkspaceStep.Create -> if (project != null) WorkspaceForm(fleet, page, project)
                        WorkspaceStep.Bases -> if (project != null) BaseList(page, project, back)
                    }
                },
            )
        }
        if (page.choosingHost) ProjectSwitch(fleet, page)
    }
}

@Composable
private fun WorkspaceList(fleet: Fleet, page: WorkspacePage, expanded: Boolean) {
    val host = page.host
    val project = page.project
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.workspaces), listOfNotNull(host.profile.name, project?.name).joinToString(" · "), {
            Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() }
        }) {
            Tool(G.Laptop, t(R.string.project_switch)) { page.choosingHost = true }
            Tool(G.FolderOpen, t(R.string.project_open_folder), Modifier.testTag("workspace-folders"),
                enabled = page.available) { page.browse() }
            Tool(G.RefreshCw, t(R.string.refresh), enabled = !page.busy && host.interactive, onClick = page::refresh)
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        page.terminal?.let { OpenProjectFile(fleet, it, compact = true, available = !page.busy) }
        if (page.status == R.string.project_no_repo) {
            if (!expanded) ProjectStart(page)
            return
        }
        ErrorNote(page.status?.let { t(it) }, page::refresh)
        if (project == null) return
        val live = page.grouped(project)
        val filter = page.query.trim()
        val rows = project.workspaces.filter { tree ->
            filter.isEmpty() || tree.title.contains(filter, true) || tree.path.contains(filter, true) ||
                live[tree].orEmpty().any { it.facts.searchable().contains(filter, true) }
        }
        LazyColumn(
            Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(11.dp),
        ) {
            item {
                if (project.bases.isNotEmpty()) {
                    Action(t(R.string.project_new), Modifier.testTag("workspace-new"), icon = G.Plus,
                        enabled = page.available) { page.step = WorkspaceStep.Create }
                    if (project.workspaces.size == 1) CopyText(t(R.string.project_new_hint), Modifier.padding(8.dp))
                } else CopyText(t(R.string.project_no_history), Modifier.padding(8.dp))
            }
            if (project.workspaces.size > 3 || filter.isNotEmpty()) item {
                Field(page.query, t(R.string.project_search), icon = G.Search) { page.query = it }
            }
            item { Section(t(R.string.project_branches)) }
            if (rows.isEmpty()) item { CopyText(t(R.string.no_results), Modifier.padding(10.dp)) }
            items(rows, key = { it.key }) { tree ->
                val sessions = live[tree].orEmpty()
                val waiting = sessions.firstOrNull { it.facts.status == "blocked" || it.facts.openAsyncQuestions > 0 }
                val target = waiting ?: sessions.firstOrNull { it === page.terminal } ?: sessions.firstOrNull()
                val color = when {
                    tree.missing -> ink.danger
                    waiting != null -> ink.warning
                    tree.current -> ink.good
                    else -> ink.tint
                }
                val status = when {
                    tree.missing -> t(R.string.project_unavailable)
                    waiting != null -> waiting.facts.label + " · " + waiting.facts.summary(false)
                    tree.current -> t(R.string.project_here)
                    target != null -> target.facts.label
                    else -> t(R.string.project_open_terminal)
                }
                Group {
                    Detail(
                        visibleText(tree.title), subtitle = visibleText(project.shortPath(tree.path)),
                        modifier = Modifier.testTag("tree-" + tree.branch), tone = color, icon = G.GitBranch,
                        enabled = page.available && !tree.missing,
                        end = {
                            Tool(G.Ellipsis, t(R.string.project_details) + " · " + visibleText(tree.title),
                                enabled = page.available && !tree.missing) { page.details(tree) }
                        },
                    ) {
                        when {
                            target != null -> page.choose(fleet, target)
                            expanded -> page.details(tree)
                            else -> page.launch(fleet, tree, null)
                        }
                    }
                    Row(Modifier.padding(start = 17.dp, end = 18.dp, bottom = 13.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Glyph(if (waiting != null) waiting.facts.icon else if (tree.current) G.CircleCheck else G.Terminal,
                            size = 17.dp, tint = color)
                        Text(status, Modifier.weight(1f), color = color, fontSize = 13.sp, lineHeight = 17.sp,
                            fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (tree.locked) Text(t(R.string.project_locked), fontSize = 12.sp, color = ink.muted)
                        if (sessions.size > 1) Text(sessions.size.toString(), color = ink.muted, fontSize = 13.sp)
                    }
                }
            }
        }
    }
}

@Composable
private fun ProjectStart(page: WorkspacePage) {
    Box(Modifier.fillMaxSize().padding(26.dp), contentAlignment = Alignment.Center) {
        Column(Modifier.widthIn(max = 460.dp), horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(15.dp)) {
            Glyph(G.Folders, size = 42.dp)
            Text(t(R.string.project_choose), fontSize = 21.sp, fontWeight = FontWeight.SemiBold)
            CopyText(t(R.string.project_choose_hint))
            Action(t(R.string.project_open_folder), Modifier.testTag("choose-project"), G.FolderOpen,
                enabled = page.available) { page.browse() }
        }
    }
}

@Composable
private fun Sessions(
    fleet: Fleet, page: WorkspacePage, project: WorkspaceProject, tree: WorkspaceTree, back: () -> Unit,
) {
    val active = page.grouped(project)[tree].orEmpty()
    Page(visibleText(tree.title), back, page.host.profile.name) {
        SelectionContainer {
            Text(visibleText(project.shortPath(tree.path)), fontFamily = FontFamily.Monospace,
                color = ink.muted, fontSize = 13.sp)
        }
        ErrorNote(page.status?.let { t(it) }, page::refresh)
        if (active.isNotEmpty()) {
            Section(t(R.string.project_terminals))
            Group {
                active.forEachIndexed { index, session ->
                    if (index > 0) Rule()
                    val info = session.facts
                    Detail(info.label, Modifier.testTag("workspace-switch-" + session.id),
                        subtitle = info.summary(), icon = info.icon, tone = info.accent(), enabled = page.available,
                        end = { if (session.active) Glyph(G.Check) }) { page.choose(fleet, session) }
                }
            }
        }
        Section(t(R.string.project_start))
        Group {
            Detail(t(R.string.new_terminal), Modifier.testTag("workspace-terminal"), icon = G.Terminal,
                enabled = page.available && !tree.missing) { page.launch(fleet, tree, null) }
            for (agent in project.agents) {
                Rule()
                Detail(agent.label, icon = G.Bot, enabled = page.available && !tree.missing) {
                    page.launch(fleet, tree, agent)
                }
            }
        }
        if (page.host.canUseFiles && !tree.missing) {
            Action(t(R.string.files), secondary = true, icon = G.Folder, enabled = page.available) {
                fleet.open(FileBrowser(page.host, page.terminal, tree.path))
            }
        }
    }
}

@Composable
private fun WorkspaceForm(fleet: Fleet, page: WorkspacePage, project: WorkspaceProject) {
    var agents by remember { mutableStateOf(false) }
    var confirm by remember { mutableStateOf(false) }
    val base = page.base
    val slug = WorkspaceProject.slug(page.name)
    val conflict = project.conflict(slug)
    val valid = slug.isNotEmpty() && !conflict
    val path = project.shortPath(project.destination + "/" + slug)
    val agent = page.agent
    val focus = LocalFocusManager.current
    fun review() {
        if (!valid || base == null || !page.available) return
        focus.clearFocus()
        confirm = true
    }
    Page(t(R.string.project_new), { page.previous(fleet) }, "${page.host.profile.name} · ${project.name}") {
        page.task?.let { Detail(it.reference, subtitle = visibleText(it.title), icon = G.Link) }
        page.saved?.let { CopyText(visibleText(it.folder)) }
        ErrorNote(page.status?.let { t(it) }, page::refresh)
        Field(page.name, t(R.string.project_label), Modifier.testTag("workspace-title"), icon = G.GitBranch,
            invalid = page.name.isNotBlank() && !valid, focus = page.task == null, submit = ::review) {
            page.name = it.take(256)
        }
        when {
            conflict -> ErrorNote(t(R.string.project_conflict))
            page.name.isNotBlank() && !valid -> ErrorNote(t(R.string.project_invalid))
            slug.isEmpty() -> CopyText(t(R.string.project_label_hint))
            else -> Group { Detail("ms/$slug", subtitle = visibleText(path), icon = G.Folder) }
        }
        Group {
            Detail(t(R.string.project_base), Modifier.testTag("choose-base"),
                subtitle = base?.let { visibleText(it.name) + " · " + it.short }, icon = G.GitCommitHorizontal,
                enabled = page.available) { page.step = WorkspaceStep.Bases }
            Rule()
            Detail(t(R.string.project_open_with), subtitle = agent?.label ?: t(R.string.terminal),
                icon = if (agent == null) G.Terminal else G.Bot, enabled = project.agents.isNotEmpty()) { agents = true }
        }
        CopyText(t(R.string.project_new_hint))
        Action(t(R.string.project_create), Modifier.testTag("workspace-create"), G.Plus,
            enabled = valid && base != null && page.available, onClick = ::review)
    }
    if (agents) Sheet(t(R.string.project_choose_agent), { agents = false }) {
        Group {
            fun choose(selection: AgentProgram?) { page.agent = selection; agents = false }
            Detail(t(R.string.terminal), icon = G.Terminal, end = { if (agent == null) Glyph(G.Check) }) { choose(null) }
            for (program in project.agents) {
                Rule()
                Detail(program.label, icon = G.Bot, end = { if (agent == program) Glyph(G.Check) }) { choose(program) }
            }
        }
    }
    if (confirm && base != null && valid && page.available) Confirm(
        t(R.string.project_confirm_title, "ms/$slug"),
        listOfNotNull(
            t(R.string.project_confirm, base.short, visibleText(path), page.host.profile.name),
            page.task?.let { t(R.string.task_new_link, it.reference) },
        ).joinToString("\n\n"), t(R.string.project_create),
        { confirm = false },
    ) { confirm = false; page.create(fleet) }
}

@Composable
private fun BaseList(page: WorkspacePage, project: WorkspaceProject, back: () -> Unit) {
    var query by remember { mutableStateOf("") }
    val rows = project.bases.filter { it.name.contains(query, true) || it.short.contains(query, true) }
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.project_base), project.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) })
        Field(query, t(R.string.search), Modifier.padding(horizontal = 12.dp), icon = G.Search) { query = it }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(9.dp)) {
            if (rows.isEmpty()) item { CopyText(t(R.string.no_matches), Modifier.padding(16.dp)) }
            items(rows, key = { it.key }) { item ->
                val type = when {
                    item.current -> R.string.project_branch_current
                    item.remote -> R.string.project_branch_remote
                    else -> R.string.project_branch_local
                }
                Detail(visibleText(item.name), subtitle = t(type) + " · " + item.short, icon = G.GitBranch,
                    end = { if (item == page.base) Glyph(G.Check) }) {
                    page.base = item
                    back()
                }
                Rule()
            }
        }
    }
}

@Composable
private fun ProjectFolders(fleet: Fleet, page: WorkspacePage) {
    val source = page.folders
    var query by remember(source?.path) { mutableStateOf("") }
    val available = page.available
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.project_open_folder), page.host.profile.name,
            { Tool(G.ArrowLeft, t(R.string.back)) { page.previous(fleet) } }) {
            Tool(G.Folder, t(R.string.folder_home), enabled = available) { page.browse() }
            Tool(G.Terminal, t(R.string.project_this_terminal), enabled = available) { page.browse(WorkspaceLocation(true)) }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.status?.let { t(it) }) { page.browse(source?.location ?: WorkspaceLocation()) }
        if (source != null) {
            val parent = source.location.parent
            Detail(visibleText(source.path), subtitle = if (source.project) t(R.string.project_folder) else null,
                icon = if (source.project) G.GitBranch else G.FolderOpen,
                end = {
                    Tool(G.ArrowUp, t(R.string.folder_up), enabled = available && parent != null) {
                        parent?.let(page::browse)
                    }
                })
            if (source.rows.size > 6) Field(query, t(R.string.search), Modifier.padding(horizontal = 12.dp), G.Search) {
                query = it
            }
            val rows = source.rows.filter { it.name.contains(query, true) }
            LazyColumn(Modifier.weight(1f).testTag("project-folders-list"), contentPadding = PaddingValues(horizontal = 8.dp, vertical = 14.dp)) {
                if (rows.isEmpty()) item {
                    CopyText(t(if (query.isEmpty()) R.string.project_no_folders else R.string.no_matches), Modifier.padding(12.dp))
                }
                items(rows, key = { it.name }) { row ->
                    Detail(visibleText(row.name), icon = if (row.project) G.GitBranch else G.Folder,
                        subtitle = if (row.project) t(R.string.project_folder) else null, enabled = available) {
                        page.browse(source.location.inside(row.name))
                    }
                    Rule()
                }
                if (source.limited) item { CopyText(t(R.string.project_first_folders), Modifier.padding(12.dp)) }
            }
            Action(t(R.string.project_open_terminal), Modifier.padding(14.dp).testTag("open-project-folder"),
                icon = G.Terminal, enabled = available && page.problem == null) { page.open(fleet) }
        }
    }
}

@Composable
private fun ProjectSwitch(fleet: Fleet, page: WorkspacePage) {
    Sheet(t(R.string.project_switch), { page.choosingHost = false }) {
        for (host in fleet.saved) {
            if (!host.profile.isBridge) continue
            val sessions = host.sidebar.ordered.mapNotNull(host.sessions::get).filter {
                !it.closing && !it.ended && it.facts.folder.startsWith('/')
            }
            Section(host.profile.name)
            Group {
                if (!host.interactive || sessions.isEmpty()) {
                    Detail(t(if (host.interactive) R.string.new_terminal else R.string.connect), icon = G.Terminal) {
                        page.choosingHost = false
                        fleet.connect(host)
                        if (host.interactive) host.newTerminal()
                    }
                } else sessions.forEachIndexed { index, target ->
                    if (index > 0) Rule()
                    Detail(target.facts.label, subtitle = visibleText(target.facts.folder), icon = target.facts.icon) {
                        page.choosingHost = false
                        fleet.show(host, target.id)
                        fleet.open(WorkspacePage(target))
                    }
                }
            }
        }
    }
}
