package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.launch

/** The panel of a wide screen: Changes | Files of the workspace in front,
 * as the desktop's right panel. It can be put away. */
@Composable
internal fun SidePanel(fleet: Fleet, host: Computer, modifier: Modifier = Modifier) {
    val session = host.selectedSession ?: return
    val row = host.projects.active
    val files = row?.id?.let { host.ships.repositories(it)?.files ?: host.ships.answers[host.ships.stands(row)]?.files } ?: 0
    val ws = row?.takeIf { it.id.isNotEmpty() && host.board.able }
    val request = ws?.let { host.request(it) }
    // One that goes with it, once that was gone to from its page.
    var beside by remember(ws?.id, request?.of, request?.number) { mutableStateOf<Repositories.Request?>(null) }
    val number = beside?.number ?: request?.number
    val of = beside?.id ?: request?.of ?: ws?.let { host.ships.stands(it) }.orEmpty()
    val room = host.chatShown(session)
    // 0.31: Changes, the pull request and About in one column, each named at its head.
    val tabs = buildList {
        if (!session.raw) add("changes" to (t(R.string.changes) + (if (files > 0) " $files" else "")))
        if (ws != null) add("pull" to (if (number != null) t(R.string.tabs_pull_number, number) else t(R.string.pull_menu)))
        if (room != null) add("about" to t(R.string.panel_about))
        if (room?.reads != null) add("helper" to t(R.string.helpers_one))
        add("files" to t(R.string.files))
    }
    val shown = fleet.panelOf.takeIf { want -> tabs.any { it.first == want } } ?: tabs.firstOrNull()?.first ?: "files"
    Column(modifier.testTag("side-panel")) {
        androidx.compose.foundation.lazy.LazyRow(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            items(tabs, key = { it.first }) { (id, label) ->
                val on = shown == id
                Box(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(10.dp)).background(if (on) activeTab else Color.Transparent)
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
                    else if (host.canUseFiles || !host.profile.isBridge) CopyText(t(R.string.file_sftp_missing), Modifier.padding(14.dp))
                    else UpdateSentence(t(R.string.file_sftp_missing), Modifier.padding(start = 14.dp, top = 14.dp), style = Type.second) { fleet.openUpdates(host) }
                }
                "pull" -> if (ws != null) {
                    val page = remember(of, number) { fleet.take(PullPage(host, ws, number, of)) }
                    DisposableEffect(page) { onDispose { fleet.putAside(page) } }
                    androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { PullScreen(fleet, page) { beside = it } }
                }
                "about" -> if (room != null) AboutColumn(fleet, session, room)
                "helper" -> if (room != null) HelperColumn(fleet, session, room)
                else -> if (!session.raw) {
                    val page = remember(session) { fleet.take(ChangesPage(session)) }
                    DisposableEffect(page) { onDispose { fleet.putAside(page) } }
                    ChangesScreen(fleet, page, aside = true)
                }
            }
        }
    }
}

/** A row of the tree: a [file], the beginning of an open folder, which says how it goes there, or without a [browser] a repository of several, whose tree
 * begins under it. [top]: the repository it is in, where there are several. */
private class FileRow(val browser: FileBrowser?, val depth: Int, val file: RemoteFile? = null, val top: ProjectRepository? = null) {
    val key = listOfNotNull(top?.id, file?.path ?: browser?.let { "folder:${it.initial}" }).joinToString(" ")
}

/** Open directories own their read-only listing. The tree sits outside the
 * lazy list so scrolling or selecting a tab doesn't fetch those folders again. */
@Composable
private fun fileRows(
    host: Computer, inspector: WorkspaceInspector, path: String, depth: Int = 0, top: ProjectRepository? = null,
    /** Folders that stand at the top by themselves. */
    apart: Set<String> = emptySet(),
): List<FileRow> {
    val browser = remember(path) { FileBrowser(host, null, path) }
    DisposableEffect(browser) { onDispose { browser.close() } }
    val directory = browser.listing
    val files = remember(directory) {
        directory?.files.orEmpty().filterNot { it.name.startsWith('.') || it.path in apart }.sortedBy { !it.directory }
    }
    val open by remember(files) {
        derivedStateOf { files.filter { it.directory && it.path in inspector.expanded } }
    }
    val children = open.associate { file ->
        file.path to key(file.path) { fileRows(host, inspector, file.path, depth + 1, top, apart) }
    }
    return remember(browser, files, children) {
        buildList {
            add(FileRow(browser, depth, top = top))
            for (file in files) {
                add(FileRow(browser, depth, file, top))
                children[file.path]?.let { addAll(it) }
            }
        }
    }
}

/** The trees of [repositories], each under its name, and last what lies beside them where their folder has no Git of its own. */
@Composable
private fun repositoryRows(host: Computer, inspector: WorkspaceInspector, repositories: List<ProjectRepository>): List<FileRow> {
    val apart = remember(repositories) { repositories.mapTo(HashSet()) { it.folder } }
    return buildList {
        for (one in repositories) {
            add(FileRow(null, 0, top = one))
            if (inspector.isOpen(one)) addAll(key(one.id) { fileRows(host, inspector, one.folder, 1, one, apart) })
        }
        if (inspector.root !in apart) addAll(key("") { fileRows(host, inspector, inspector.root, apart = apart) })
    }
}

@Composable
internal fun PanelFiles(fleet: Fleet, terminal: Session, inspector: WorkspaceInspector) {
    val host = terminal.host
    val folder = inspector.root
    val workspace = host.projects.listing.workspace(terminal.id)
    val repositories = terminal.repositories
    val several = workspace?.let { host.ships.repositories(it.id) }
    val changed = workspace?.let(host.ships::looksOf).orEmpty()
    // The one Changes is about stands open at first.
    LaunchedEffect(several, repositories.isEmpty()) {
        several?.looked()
        (several?.chosen ?: repositories.firstOrNull()?.id)?.let(inspector::begin)
    }
    val rows = if (repositories.isEmpty()) fileRows(host, inspector, folder) else repositoryRows(host, inspector, repositories)
    val root = rows.first().browser
    fun begins(row: FileRow) = row.file == null && row.browser?.initial == (row.top?.folder ?: folder)
    if (rows.any { begins(it) && it.browser?.busy == true }) LinearProgressIndicator(Modifier.fillMaxWidth())
    val scroll = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // The project's name stands over its repositories, where the only one says its folder's.
    val above = if (repositories.isEmpty()) 0 else 1
    val selectedPath = terminal.document?.absolute
    val selectedIndex = remember(rows, selectedPath) {
        if (selectedPath == null) -1 else rows.indexOfFirst { it.file?.path == selectedPath }
    }
    LaunchedEffect(selectedPath, selectedIndex >= 0) {
        if (selectedIndex < 0) return@LaunchedEffect
        val layout = scroll.layoutInfo
        val item = layout.visibleItemsInfo.find { it.key == rows[selectedIndex].key }
        if (item == null || item.offset < 0 || item.offset + item.size > layout.viewportEndOffset)
            scroll.scrollToItem(selectedIndex + above)
    }
    LazyColumn(Modifier.fillMaxSize().testTag("context-tree"), state = scroll,
        contentPadding = PaddingValues(horizontal = 6.dp)) {
        if (above > 0) item("project") {
            ContextRow(G.FolderOpen, workspace?.project.orEmpty()) { if (terminal.active) fleet.open(FileBrowser(host, terminal)) }
        }
        items(rows, key = { it.key }) { row ->
            val browser = row.browser
            val file = row.file
            val top = row.top?.folder ?: folder
            if (browser == null) row.top?.let { one ->
                RepositoryFolder(one, inspector.isOpen(one), changed[one.id]?.changed == true) { inspector.toggle(one) }
            } else if (file == null) {
                if (browser === root) ContextRow(G.FolderOpen, folder.substringAfterLast('/').ifBlank { "/" }) {
                    root.forTerminal(terminal)?.let { fleet.open(it) }
                }
                when {
                    browser.problem != null -> ErrorNote(browser.problem?.let { t(it) }) { browser.visit(browser.initial) }
                    browser.busy && !begins(row) -> LinearProgressIndicator(Modifier.fillMaxWidth())
                    // Beside repositories there need not be anything.
                    browser.listing?.files?.none { !it.name.startsWith('.') } == true && !(begins(row) && above > 0 && row.top == null) ->
                        CopyText(t(R.string.folder_empty), Modifier.padding(12.dp))
                }
            } else {
                val editable = file.regular && file.icon != G.Image && terminal.canFindFiles &&
                    file.path.startsWith(top.trimEnd('/') + "/") && (file.size ?: Long.MAX_VALUE) <= ProjectDocuments.MAX_TEXT
                fun preview() {
                    browser.forTerminal(terminal)?.let { page ->
                        if (file.regular) page.open(file) else page.selected = file
                        fleet.open(page)
                    }
                }
                val inside = file.path.removePrefix(top.trimEnd('/') + "/")
                InspectorFile(file, row.depth, inspector, terminal.document?.absolute == file.path, editable, draft = browser.draft(file) != null,
                    path = listOfNotNull(row.top?.name, inside).joinToString("/"), preview = ::preview) {
                    if (terminal.active && browser.online && terminal.workspaceFolder == folder) {
                        if (file.directory) {
                            inspector.toggle(file, top)
                            val layout = scroll.layoutInfo
                            val item = layout.visibleItemsInfo.find { it.key == row.key }
                            if (item != null && file.path in inspector.expanded &&
                                item.offset + 2 * item.size > layout.viewportEndOffset
                            ) scope.launch { scroll.animateScrollToItem(item.index) }
                        } else if (editable) terminal.openFileTab(inside, repository = row.top)
                        else preview()
                    }
                }
            }
        }
    }
}

@Composable
private fun InspectorFile(
    file: RemoteFile, depth: Int, inspector: WorkspaceInspector, active: Boolean, editable: Boolean, draft: Boolean, path: String,
    preview: () -> Unit, open: () -> Unit,
) {
    val label = visibleText(file.name)
    val expanded = file.directory && file.path in inspector.expanded
    val status = if (file.directory) t(if (expanded) R.string.desktop_expanded else R.string.desktop_collapsed) else null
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
            if (draft) Text(t(R.string.file_draft), color = ink.muted, fontSize = 13.sp, lineHeight = 18.sp, maxLines = 1)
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

/** One of several repositories: a folder at the top of the tree, with a dot where it has changes. */
@Composable
private fun RepositoryFolder(one: ProjectRepository, open: Boolean, changed: Boolean, press: () -> Unit) {
    val state = t(if (open) R.string.desktop_expanded else R.string.desktop_collapsed)
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(7.dp)).clickable(role = Role.Button, onClick = press)
        .semantics { stateDescription = state }.testTag("context-repository-${one.name}").padding(start = 4.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Glyph(if (open) G.ChevronDown else G.ChevronRight, tint = ink.muted, size = 14.dp)
        Glyph(if (open) G.FolderOpen else G.Folder, tint = ink.muted, size = 16.dp)
        Text(visibleText(one.name), Modifier.weight(1f), fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium, maxLines = 2,
            overflow = TextOverflow.MiddleEllipsis)
        if (changed) ChangesDot()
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
