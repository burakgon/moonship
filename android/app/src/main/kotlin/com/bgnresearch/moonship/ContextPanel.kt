package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.bridge.ProjectDocuments
import kotlinx.coroutines.launch

internal enum class ContextTool(val label: Int, val icon: G, val tag: String) {
    Files(R.string.files, G.File, "context-files"),
    Changes(R.string.changes, G.GitBranch, "workspace-changes"),
    Servers(R.string.web_apps, G.Server, "context-servers"),
    Ports(R.string.web_forwarding, G.Cable, "context-ports"),
}

/** Keep the open folders. File actions bind to the currently selected terminal. */
internal class WorkspaceInspector(val root: String) {
    var tool by mutableStateOf(ContextTool.Files)
    val expanded = mutableStateSetOf<String>()
    var folder by mutableStateOf(root)
        private set

    fun reveal(relative: String) {
        // A name from the desktop can be very deep. Bound automatic
        // directory requests while leaving manual disclosure available.
        val parents = relative.split('/').dropLast(1)
        if (parents.size > 24 || parents.any { it.isEmpty() || it == "." || it == ".." }) return
        var parent = root
        for (name in parents) {
            parent = parent.trimEnd('/') + "/" + name
            expanded.add(parent)
        }
        folder = parent
    }

    fun toggle(file: RemoteFile) {
        if (!file.directory || !file.path.startsWith(root.trimEnd('/') + "/")) return
        folder = if (expanded.remove(file.path)) file.parent else {
            expanded.add(file.path)
            file.path
        }
    }
}

@Composable
internal fun ContextToggle(open: Boolean, click: () -> Unit) {
    Tool(G.PanelRight, t(if (open) R.string.project_hide_tools else R.string.project_show_tools),
        Modifier.testTag("context-toggle"), color = ink.muted, onClick = click)
}

@Composable
internal fun ContextPanel(fleet: Fleet, host: Computer, hide: () -> Unit) {
    val session = host.selectedSession
    val workspace = host.projects.active
    val folder = workspace?.folder.orEmpty()
    val inspector = remember(host.bridge, folder) { host.projects.inspector(folder) }
    val tool = inspector.tool
    Column(Modifier.fillMaxSize().testTag("context-panel")) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            for (item in ContextTool.entries) RailAction(item.icon, t(item.label), item.tag, item == tool) {
                inspector.tool = item
            }
            Spacer(Modifier.weight(1f))
            ContextToggle(true, hide)
        }
        HorizontalDivider(color = ink.hairline)
        // A checkout can change under the same shell. Reload only the
        // directory or review, keeping the visited folder and editor drafts.
        val branch = if (tool == ContextTool.Files || tool == ContextTool.Changes) workspace?.branch else null
        key(host.bridge, folder, tool, branch) {
            when {
                !host.interactive -> CopyText(host.status(), Modifier.padding(12.dp))
                tool == ContextTool.Servers -> ContextServers(fleet, host)
                tool == ContextTool.Ports -> ContextPorts(fleet, host)
                session == null || folder.isEmpty() -> CopyText(t(R.string.project_choose), Modifier.padding(12.dp))
                tool == ContextTool.Files -> if (host.canUseFiles) ContextFiles(fleet, session, inspector)
                    else OpenProjectFile(fleet, session, compact = true)
                else -> key(session, session.facts.folder) { ContextChanges(fleet, session, folder) }
            }
        }
    }
}

@Composable
private fun ContextServers(fleet: Fleet, host: Computer) {
    val page = remember { ServicesPage(host) }
    DisposableEffect(page) { onDispose { page.close() } }
    fun refresh() {
        page.run {
            page.reports.clear()
            page.reports[host.id] = host.inventory()
        }
    }
    LaunchedEffect(page) { refresh() }
    ContextTitle(R.string.web_apps, "context-open-servers", page.busy, ::refresh) { fleet.open(ServicesPage(host)) }
    ErrorNote(page.problem?.let { t(it) }, ::refresh)
    val report = page.reports[host.id]?.takeIf { it.valid } ?: return
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 7.dp)) {
        if (report.values.isEmpty()) item { CopyText(t(R.string.web_none), Modifier.padding(8.dp)) }
        else item { Toggle(t(R.string.web_secure), page.tls) { page.tls = it } }
        items(report.values, key = { it.port }) { service ->
            ContextRow(G.Globe, service.runtime, Modifier.testTag("context-server-${service.port}"),
                trailing = service.address) {
                if (report.valid && fleet.selected === host) page.choice = ServerChoice(report, service, page.tls)
            }
        }
    }
    ServerReview(fleet, page)
}

@Composable
private fun ContextPorts(fleet: Fleet, host: Computer) {
    ContextTitle(R.string.web_forwarding, "context-manage-ports", false, null) { fleet.open(PortsPage(host)) }
    val ports = host.browser.ports
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 7.dp)) {
        if (ports.isEmpty()) item { CopyText(t(R.string.web_ports_empty), Modifier.padding(8.dp)) }
        items(ports, key = { it.link.id }) { port ->
            ContextRow(if (port.preview) G.Globe else G.Cable, "${port.local} → ${port.label}") {
                fleet.open(PortsPage(host).apply { query = port.remote.toString() })
            }
        }
    }
}

@Composable
private fun ContextChanges(fleet: Fleet, terminal: Session, folder: String) {
    val page = remember { ReviewPage(terminal) }
    DisposableEffect(page) { onDispose { if (fleet.panel !== page) page.close() } }
    val repo = page.repo
    if (repo != null && repo.root != folder && !folder.startsWith(repo.root + "/")) {
        CopyText(t(R.string.project_folder_changed), Modifier.padding(12.dp))
        return
    }
    ContextTitle(R.string.changes, "changes-open", page.busy, { page.refresh() }) { fleet.open(page) }
    ErrorNote(page.status?.let { t(it) }) { page.refresh() }
    if (repo == null) return
    val changes = repo.changes
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 7.dp)) {
        item {
            CopyText(visibleText(repo.branch), Modifier.padding(horizontal = 6.dp, vertical = 5.dp))
            if (changes.isEmpty()) CopyText(t(R.string.review_clean), Modifier.padding(6.dp))
        }
        itemsIndexed(changes, key = { _, file -> file.key }) { index, file ->
            if (index == 0 || changes[index - 1].staged != file.staged) {
                Section(t(if (file.staged) R.string.review_staged else R.string.review_unstaged))
            }
            ContextRow(G.Diff, file.path, Modifier.testTag("context-change-$index"), enabled = page.ready,
                trailing = file.status.toString()) {
                if (page.ready && page.repo === repo && terminal.active) {
                    page.preview(file)
                    fleet.open(page)
                }
            }
        }
    }
}

@Composable
private fun ContextTitle(
    title: Int, tag: String, busy: Boolean, refresh: (() -> Unit)?, search: (() -> Unit)? = null, expand: () -> Unit,
) {
    Row(Modifier.fillMaxWidth().padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(t(title), Modifier.weight(1f), fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
        if (search != null) Tool(G.Search, t(R.string.nav_search_project), Modifier.testTag("context-quick-open"),
            color = ink.muted, onClick = search)
        if (refresh != null) Tool(G.RefreshCw, t(R.string.refresh), color = ink.muted, enabled = !busy, onClick = refresh)
        Tool(G.Expand, t(title), Modifier.testTag(tag), color = ink.muted, onClick = expand)
    }
    if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
}

private class FileRow(val browser: FileBrowser, val depth: Int, val file: RemoteFile? = null)

/** Open directories own their read-only listing. The tree sits outside the
 * lazy list so scrolling or selecting a tab doesn't fetch those folders again. */
@Composable
private fun fileRows(host: Computer, inspector: WorkspaceInspector, path: String, depth: Int = 0): List<FileRow> {
    val browser = remember(path) { FileBrowser(host, null, path) }
    DisposableEffect(browser) { onDispose { browser.close() } }
    val directory = browser.listing
    val files = remember(directory) {
        directory?.files.orEmpty().filterNot { it.name.startsWith('.') }.sortedBy { !it.directory }
    }
    val open by remember(files) {
        derivedStateOf { files.filter { it.directory && it.path in inspector.expanded } }
    }
    val children = open.associate { file ->
        file.path to key(file.path) { fileRows(host, inspector, file.path, depth + 1) }
    }
    return remember(browser, files, children) {
        buildList {
            add(FileRow(browser, depth))
            for (file in files) {
                add(FileRow(browser, depth, file))
                children[file.path]?.let { addAll(it) }
            }
        }
    }
}

@Composable
private fun ContextFiles(fleet: Fleet, terminal: Session, inspector: WorkspaceInspector) {
    val folder = inspector.root
    var reload by remember { mutableIntStateOf(0) }
    val rows = key(reload) { fileRows(terminal.host, inspector, folder) }
    val root = rows.first().browser
    val selected = remember(rows, inspector.folder) { rows.find { it.browser.initial == inspector.folder }?.browser ?: root }
    val search = if (terminal.canFindFiles) ({ fleet.open(ProjectFilesPage(terminal, workspace = fleet)) }) else null
    ContextTitle(R.string.files, "workspace-files", root.busy, { reload++ }, search) {
        selected.forTerminal(terminal)?.let { fleet.open(it) }
    }
    val scroll = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val selectedPath = terminal.document?.absolute
    val selectedIndex = remember(rows, selectedPath) {
        if (selectedPath == null) -1 else rows.indexOfFirst { it.file?.path == selectedPath }
    }
    LaunchedEffect(selectedPath, selectedIndex >= 0) {
        if (selectedIndex < 0) return@LaunchedEffect
        val layout = scroll.layoutInfo
        val item = layout.visibleItemsInfo.find { it.key == selectedPath }
        if (item == null || item.offset < 0 || item.offset + item.size > layout.viewportEndOffset)
            scroll.scrollToItem(selectedIndex)
    }
    LazyColumn(Modifier.fillMaxSize().testTag("context-tree"), state = scroll,
        contentPadding = PaddingValues(horizontal = 6.dp)) {
        items(rows, key = { it.file?.path ?: "folder:${it.browser.initial}" }) { row ->
            val browser = row.browser
            val file = row.file
            if (file == null) {
                if (browser === root) ContextRow(G.FolderOpen, folder.substringAfterLast('/').ifBlank { "/" }) {
                    root.forTerminal(terminal)?.let { fleet.open(it) }
                }
                when {
                    browser.problem != null -> ErrorNote(browser.problem?.let { t(it) }) { browser.visit(browser.initial) }
                    browser.busy && browser !== root -> LinearProgressIndicator(Modifier.fillMaxWidth())
                    browser.listing?.files?.none { !it.name.startsWith('.') } == true ->
                        CopyText(t(R.string.folder_empty), Modifier.padding(12.dp))
                }
            } else {
                val editable = file.regular && file.icon != G.Image && terminal.canFindFiles &&
                    file.path.startsWith(folder.trimEnd('/') + "/") && (file.size ?: Long.MAX_VALUE) <= ProjectDocuments.MAX_TEXT
                fun preview() {
                    browser.forTerminal(terminal)?.let { page ->
                        if (file.regular) page.open(file) else page.selected = file
                        fleet.open(page)
                    }
                }
                InspectorFile(file, row.depth, inspector, terminal.document?.absolute == file.path, editable,
                    preview = ::preview) {
                    if (terminal.active && browser.online && terminal.workspaceFolder == folder) {
                        if (file.directory) {
                            inspector.toggle(file)
                            val layout = scroll.layoutInfo
                            val item = layout.visibleItemsInfo.find { it.key == file.path }
                            if (item != null && file.path in inspector.expanded &&
                                item.offset + 2 * item.size > layout.viewportEndOffset
                            ) scope.launch { scroll.animateScrollToItem(item.index) }
                        } else if (editable) terminal.openFileTab(file.path.removePrefix(folder.trimEnd('/') + "/"))
                        else preview()
                    }
                }
            }
        }
    }
}

@Composable
private fun InspectorFile(
    file: RemoteFile, depth: Int, inspector: WorkspaceInspector, active: Boolean, editable: Boolean,
    preview: () -> Unit, open: () -> Unit,
) {
    val label = visibleText(file.name)
    val expanded = file.directory && file.path in inspector.expanded
    val status = if (file.directory) t(if (expanded) R.string.desktop_expanded else R.string.desktop_collapsed) else null
    val path = file.path.removePrefix(inspector.root.trimEnd('/') + "/")
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(7.dp)).background(if (active) ink.raised else Color.Transparent),
        verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).heightIn(min = 48.dp).semantics {
            if (status != null) stateDescription = status else selected = active
        }.clickable(role = Role.Button, onClick = open).padding(start = (4 + depth.coerceAtMost(5) * 14).dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            if (file.directory) Glyph(if (expanded) G.ChevronDown else G.ChevronRight, tint = ink.muted, size = 14.dp)
            else Spacer(Modifier.width(14.dp))
            Glyph(if (expanded) G.FolderOpen else file.icon, tint = if (active) ink.tint else ink.muted, size = 16.dp)
            Text(label, Modifier.weight(1f), fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (editable) {
            val hint = t(R.string.file_preview) + " · " + label
            Box(Modifier.size(48.dp).testTag("context-preview-$path").semantics { contentDescription = hint }
                .clickable(role = Role.Button, onClick = preview), contentAlignment = Alignment.Center) {
                Glyph(G.Eye, tint = ink.quiet, size = 16.dp)
            }
        }
    }
}

@Composable
private fun ContextRow(
    icon: G, title: String, modifier: Modifier = Modifier, enabled: Boolean = true, trailing: String? = null,
    open: () -> Unit,
) {
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(7.dp))
        .clickable(enabled, role = Role.Button, onClick = open).padding(horizontal = 9.dp, vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
        Glyph(icon, tint = ink.muted, size = 16.dp)
        Text(visibleText(title), Modifier.weight(1f), color = ink.text, fontSize = 13.sp, lineHeight = 18.sp,
            maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (trailing != null) Text(trailing, color = ink.muted, fontSize = 12.sp)
    }
}
