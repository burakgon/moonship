package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
import com.bgnresearch.moonship.bridge.ProjectDocuments
import com.bgnresearch.moonship.bridge.RemoteFile
import kotlinx.coroutines.launch

/** The panel of a wide screen: Changes | Files of the workspace in front,
 * as the desktop's right panel. It can be put away. */
@Composable
internal fun SidePanel(fleet: Fleet, host: Computer, modifier: Modifier = Modifier) {
    val session = host.selectedSession ?: return
    val row = host.projects.active
    val ship = row?.id?.let { host.ships.answers[it] }
    val ws = row?.takeIf { it.id.isNotEmpty() && host.board.able }
    val pull = ws?.let { host.board.pulls[it.id] }
    val number = (pull?.opt("number") as? Number)?.toLong()
    val room = host.chat(session.id)?.takeIf { it.state?.form != "terminal" }
    // 0.31: Changes, the pull request and About (the chat's panels) in one column, each named at its head.
    val tabs = buildList {
        if (!session.raw) add("changes" to (t(R.string.changes) + (ship?.files?.takeIf { it > 0 }?.let { " $it" } ?: "")))
        if (ws != null) add("pull" to (if (number != null) t(R.string.tabs_pull_number, number) else t(R.string.pull_menu)))
        if (room != null && room.state?.can.orEmpty().any { it in setOf("status", "context", "todos", "mcp") }) add("about" to t(R.string.panel_about))
        add("files" to t(R.string.files))
    }
    val shown = fleet.panelOf.takeIf { want -> tabs.any { it.first == want } } ?: tabs.firstOrNull()?.first ?: "files"
    Column(modifier.testTag("side-panel")) {
        androidx.compose.foundation.lazy.LazyRow(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            items(tabs, key = { it.first }) { (id, label) ->
                val on = shown == id
                Box(Modifier.height(36.dp).clip(RoundedCornerShape(10.dp)).background(if (on) activeTab else Color.Transparent)
                    .clickable(role = Role.Tab) { fleet.panelOf = id }.semantics { selected = on }
                    .testTag("panel-$id").padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                    Text(label, fontSize = 14.5.sp, color = if (on) ink.text else ink.muted, maxLines = 1)
                }
            }
        }
        key(session.id, shown) {
            when (shown) {
                "files" -> {
                    val folder = session.workspaceFolder
                    if (folder.startsWith('/') && host.canUseFiles) PanelFiles(fleet, session, host.projects.inspector(row?.folder ?: folder))
                    else CopyText(t(R.string.file_sftp_missing), Modifier.padding(14.dp))
                }
                "pull" -> if (ws != null) {
                    val page = remember(ws.id, number) { fleet.take(PullPage(host, ws, number)) }
                    DisposableEffect(page) { onDispose { fleet.putAside(page) } }
                    androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { PullScreen(fleet, page) }
                }
                "about" -> if (room != null) AboutColumn(room)
                else -> if (!session.raw) {
                    val page = remember(session) { fleet.take(ReviewPage(session)) }
                    DisposableEffect(page) { onDispose { fleet.putAside(page) } }
                    ChangesList(fleet, page, panel = true)
                }
            }
        }
    }
}

/** About: the chat's panels one under the other's choice, Status first, as the window's About. */
@Composable
private fun AboutColumn(room: ChatRoom) {
    val can = room.state?.can.orEmpty()
    val panels = listOf("status" to R.string.panel_status_menu, "context" to R.string.panel_context, "todos" to R.string.panel_todos,
        "mcp" to R.string.panel_mcp).filter { it.first in can }
    var at by remember(room) { mutableStateOf(panels.firstOrNull()?.first) }
    LaunchedEffect(room, at) { at?.takeIf { it != "todos" }?.let { room.look(it) } }
    Column(Modifier.fillMaxSize().verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(horizontal = 14.dp)) {
        androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((id, words) in panels) {
                val on = at == id
                Box(Modifier.heightIn(min = 34.dp).clip(RoundedCornerShape(9.dp)).background(if (on) activeTab else ink.text.copy(alpha = .06f))
                    .clickable(role = Role.Tab) { at = id }.semantics { selected = on }.testTag("about-$id").padding(horizontal = 11.dp),
                    contentAlignment = Alignment.Center) {
                    Text(t(words), fontSize = 14.sp, color = if (on) ink.text else ink.muted, maxLines = 1)
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        at?.let { PanelBody(room, it) }
    }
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
internal fun PanelFiles(fleet: Fleet, terminal: Session, inspector: WorkspaceInspector) {
    val folder = inspector.root
    var reload by remember { mutableIntStateOf(0) }
    val rows = key(reload) { fileRows(terminal.host, inspector, folder) }
    val root = rows.first().browser
    val selected = remember(rows, inspector.folder) { rows.find { it.browser.initial == inspector.folder }?.browser ?: root }
    if (root.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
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
            Glyph(if (expanded) G.FolderOpen else file.icon, tint = ink.muted, size = 16.dp)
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
