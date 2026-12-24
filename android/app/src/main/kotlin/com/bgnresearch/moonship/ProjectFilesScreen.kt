package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun OpenProjectFile(
    fleet: Fleet,
    session: Session,
    dismiss: () -> Unit = {},
    compact: Boolean = false,
    available: Boolean = true,
    initial: ExactFile? = null,
) {
    val title = t(if (initial == null) R.string.nav_search_project else R.string.doc_open_working)
    val enabled = available && !session.raw && session.active && !session.ended && !session.closing &&
        session.facts.folder.startsWith('/') && (session.host.interactive || session.projectDrafts.isNotEmpty())
    val launch = {
        dismiss()
        if (session.host.sessions[session.id] === session && session.active)
            fleet.open(ProjectFilesPage(session, initial))
    }
    val tag = Modifier.testTag("open-project-file")
    if (!compact) {
        Detail(title, tag, subtitle = t(R.string.doc_open_detail), icon = G.TextSearch, enabled = enabled, onClick = launch)
    } else {
        Row(tag.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp)
            .clip(RoundedCornerShape(14.dp)).background(ink.tint.copy(alpha = .09f))
            .clickable(enabled, role = Role.Button, onClick = launch).heightIn(min = 48.dp)
            .padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            val tone = if (enabled) ink.tint else ink.quiet
            Glyph(if (initial == null) G.TextSearch else G.FileCode, tint = tone, size = 19.dp)
            Text(title, Modifier.weight(1f), color = tone, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
            Glyph(G.ChevronRight, tint = tone, size = 17.dp)
        }
    }
}

@Composable
internal fun ProjectFilesScreen(fleet: Fleet, page: ProjectFilesPage) {
    val current = page.editor
    val keyboard = LocalSoftwareKeyboardController.current
    val manager = LocalFocusManager.current
    var leaving by remember(current) { mutableStateOf(false) }

    fun back() {
        manager.clearFocus()
        keyboard?.hide()
        if (current != null && current.retain && !page.busy) leaving = true
        else page.cancelOrBack(fleet)
    }

    val looked = page.looked
    if (looked != null) {
        FilesScreen(fleet, looked)
        return
    }
    BackHandler { back() }
    if (page.alone != null) {
        // Its computer was away as it was asked for, or as it was to be opened.
        LaunchedEffect(page.online) { if (page.online && !page.searching && page.editor == null && page.looked == null) page.refresh() }
        if (current != null) ProjectEditorScreen(fleet, page, current, expanded = false, ::back)
        else FileWaits(page.alone.path.substringAfterLast('/'), page.host, page.busy || page.searching, page.message, page::refresh, ::back)
    } else TwoPanes(
        showDetail = current != null,
        master = { expanded -> ProjectPicker(fleet, page, expanded, ::back) },
        detail = { expanded ->
            if (current != null) ProjectEditorScreen(fleet, page, current, expanded, ::back)
            else EmptyProjectPanel(page)
        },
    )
    if (leaving && current != null) DocumentLeave(page, current, onLeave = { if (page.alone != null) fleet.back() }) { leaving = false }
}

/** One file that is on its way, or why it does not come: until it is there nothing else stands in its place. */
@Composable
internal fun FileWaits(name: String, host: Computer, busy: Boolean, problem: Int?, again: () -> Unit, back: () -> Unit) {
    Column(Modifier.fillMaxSize().testTag("file-waits")) {
        Top(visibleText(name), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("file-back"), onClick = back) })
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(problem?.let { t(it) }, if (busy || !host.interactive) null else again)
    }
}

@Composable
private fun EmptyProjectPanel(page: ProjectFilesPage) {
    Box(Modifier.fillMaxSize().padding(26.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Glyph(G.FileCode, size = 48.dp)
            Text(t(R.string.doc_title), fontSize = 21.sp, fontWeight = FontWeight.SemiBold)
            Text(t(R.string.doc_tip), color = ink.muted)
            // Of several repositories the picker beside says which: this is one's folder alone.
            if (page.among.size < 2) CopyText(visibleText(page.catalog?.root ?: page.folder))
        }
    }
}

@Composable
private fun ProjectPicker(fleet: Fleet, page: ProjectFilesPage, expanded: Boolean, back: () -> Unit) {
    val rows = page.hits
    val result = rows?.paths.orEmpty()
    val query = page.query
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val manager = LocalFocusManager.current
    val listing = page.catalog
    val open = page.editor
    val list = rememberLazyListState()
    val retained = page.retained
    val showDrafts = retained.isNotEmpty() && query.text.isBlank()
    val offset = if (showDrafts) retained.size else 0
    val choosing = open == null || expanded
    val loading = page.operation == DocumentJob.Catalog

    LaunchedEffect(rows) { if (rows != null) list.scrollToItem(0) }
    LaunchedEffect(page.choice, rows) {
        if (page.choice in 1 until result.size) {
            val index = page.choice + offset
            if (list.layoutInfo.visibleItemsInfo.none { it.index == index }) list.scrollToItem(index)
        } else if (page.choice == 0) list.scrollToItem(0)
    }
    LaunchedEffect(open) {
        if (open != null) {
            manager.clearFocus()
            keyboard?.hide()
        } else if (!expanded && page.online && retained.isEmpty()) focus.requestFocus()
    }

    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.doc_open), page.host.profile.name, {
            Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("project-back"), onClick = back)
        }) {
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("project-refresh"),
                enabled = open == null && page.canRequest, onClick = page::refresh)
        }
        val label = t(R.string.doc_quick)
        Row(Modifier.fillMaxWidth().padding(horizontal = 13.dp).clip(RoundedCornerShape(16.dp))
            .background(ink.layer).heightIn(min = 52.dp).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Glyph(G.Search, tint = ink.muted, size = 19.dp)
            BasicTextField(
                state = query,
                inputTransformation = InputTransformation { if (length > 4096) revertAllChanges() },
                modifier = Modifier.weight(1f).focusRequester(focus).testTag("project-query")
                    .semantics { contentDescription = label }.padding(horizontal = 10.dp, vertical = 14.dp)
                    .onPreviewKeyEvent { key ->
                        if (key.type != KeyEventType.KeyDown || query.composition != null) false
                        else when (key.key) {
                            Key.DirectionDown, Key.DirectionUp -> {
                                if (result.isNotEmpty() && page.canChoose) page.choice =
                                    Math.floorMod(page.choice + if (key.key == Key.DirectionDown) 1 else -1, result.size)
                                true
                            }
                            Key.Enter, Key.NumPadEnter -> { page.submit(); true }
                            Key.Escape -> { if (query.text.isEmpty()) back() else page.clearQuery(); true }
                            else -> false
                        }
                    },
                lineLimits = TextFieldLineLimits.SingleLine,
                textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 21.sp),
                cursorBrush = SolidColor(ink.tint),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None,
                    autoCorrectEnabled = false, imeAction = ImeAction.Search),
                onKeyboardAction = { page.submit() },
                decorator = { input ->
                    Box {
                        if (query.text.isEmpty()) Text(label, color = ink.quiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        input()
                    }
                },
            )
            if (query.text.isNotEmpty()) Tool(G.X, t(R.string.clear), Modifier.testTag("project-clear")) {
                page.clearQuery()
                focus.requestFocus()
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 17.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
            val description = t(if (listing?.git == true) R.string.doc_filtered else R.string.doc_flat)
            Glyph(if (listing?.git == true) G.GitBranch else G.Folder,
                Modifier.semantics { contentDescription = description }, tint = ink.muted, size = 16.dp)
            // Of several repositories it says which are looked through.
            Text(if (page.among.size > 1) said(RepositoryWords.together(page.among)) else visibleText(listing?.root ?: page.folder), Modifier.weight(1f).padding(start = 7.dp),
                color = ink.muted, fontSize = 13.sp, lineHeight = 17.sp, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            rows?.line?.let {
                val labelLine = t(R.string.doc_line_hint, it)
                Text("· $it", Modifier.padding(start = 6.dp).semantics { contentDescription = labelLine },
                    color = ink.tint, fontWeight = FontWeight.SemiBold,
                    fontSize = 14.sp)
            }
        }
        if (page.searching || open == null && page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (open == null) {
            ErrorNote(page.message?.let { t(it) }, if (page.canRequest) page::refresh else null)
            if (page.message == R.string.doc_update && page.host.canUseFiles && page.online) {
                Detail(t(R.string.doc_sftp), Modifier.testTag("project-sftp"), icon = G.Folders) {
                    fleet.open(FileBrowser(page.host, page.terminal))
                }
            }
        }
        LazyColumn(
            state = list, modifier = Modifier.weight(1f).fillMaxWidth().testTag("project-results"),
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 5.dp),
        ) {
            if (showDrafts) itemsIndexed(retained, key = { i, _ -> "draft-$i" }) { index, editor ->
                if (index == 0) Section(t(R.string.doc_drafts))
                Detail(page.shown(editor), Modifier.testTag("project-draft-$index"), icon = G.PencilLine, tone = ink.warning,
                    subtitle = when {
                        !page.holds(editor) -> visibleText(editor.source.root)
                        editor.needsCheck(page.host.connectionId) -> t(R.string.doc_check_needed)
                        else -> t(R.string.doc_return)
                    },
                    enabled = !page.busy) { page.resume(editor) }
            }
            if (result.isEmpty()) item {
                when {
                    loading || page.searching -> CopyText(t(R.string.doc_loading), Modifier.padding(16.dp))
                    page.message == null -> CopyText(t(R.string.doc_empty), Modifier.padding(16.dp))
                }
            }
            if (rows != null) itemsIndexed(result) { index, path ->
                val group = when {
                    index == 0 && rows.recentCount > 0 -> R.string.doc_recent
                    index == rows.recentCount -> R.string.doc_all
                    else -> null
                }
                if (group != null) Section(t(group))
                val current = if (open != null) page.shown(open) == path else index == page.choice
                val tone = if (current) ink.tint else ink.text
                val enabled = choosing && !page.busy && page.validListing && !page.searching && rows.query == query.text.toString()
                Row(
                    Modifier.fillMaxWidth().testTag("project-path-$index").clip(RoundedCornerShape(15.dp))
                        .background(if (current) ink.tint.copy(alpha = .12f) else ink.base)
                        .clickable(enabled, role = Role.Button) {
                            page.choice = index
                            page.choose(rows, path)
                        }
                        .heightIn(min = 60.dp).padding(horizontal = 11.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(11.dp),
                ) {
                    Glyph(G.FileCode, tint = if (current) ink.tint else ink.quiet, size = 21.dp)
                    Column(Modifier.weight(1f)) {
                        Text(path.substringAfterLast('/'), fontWeight = FontWeight.SemiBold, color = tone,
                            fontSize = 15.sp, lineHeight = 20.sp, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
                        val parent = path.substringBeforeLast('/', ".")
                        Text(parent, color = ink.muted, fontSize = 13.sp, lineHeight = 18.sp,
                            maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
                    }
                    Glyph(if (current && open != null) G.Check else G.ChevronRight, tint = if (current) ink.tint else ink.quiet,
                        size = 17.dp)
                }
            }
            if (page.missed.isNotEmpty() && query.text.isNotEmpty() && !page.searching) item {
                CopyText(said(RepositoryWords.notSearched(page.missed)), Modifier.testTag("project-missed").padding(14.dp))
            }
            // Not where the files of the repositories in that folder are among them.
            if (listing?.git == false && page.among.isEmpty()) item { CopyText(t(R.string.doc_flat_note), Modifier.padding(14.dp)) }
        }
    }
}
