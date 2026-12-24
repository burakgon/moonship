package com.bgnresearch.moonship

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.foot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private enum class SourceDialog { Options, Range, Compare, ConfirmDisk, Discard }

private fun ProjectFilesPage.copyText(context: Context, value: String) {
    try {
        context.copy(value)
        host.notice = R.string.copied
    } catch (_: Exception) {
        problem = R.string.doc_copy_failed
    }
}

@Composable
internal fun DocumentLeave(page: ProjectFilesPage, editor: ProjectEditor, onLeave: () -> Unit = {}, dismiss: () -> Unit) {
    val context = LocalContext.current
    var discard by remember { mutableStateOf(false) }
    if (discard) {
        Confirm(t(R.string.file_discard), t(R.string.file_discard_body, editor.path), t(R.string.file_discard),
            { discard = false }, danger = true) { dismiss(); page.returnToList(discard = true); onLeave() }
        return
    }
    Sheet(t(R.string.doc_leave), dismiss) {
        CopyText(editor.path)
        CopyText(t(R.string.doc_leave_detail))
        if (page.host.sessions[page.terminal.id] === page.terminal)
            Action(t(R.string.doc_keep_draft), Modifier.testTag("project-keep"), icon = G.Pencil) {
                dismiss()
                page.returnToList()
                onLeave()
            }
        Action(t(R.string.doc_copy_all), icon = G.Copy, secondary = true) {
            page.copyText(context, editor.draft.body)
        }
        Action(t(R.string.file_discard), Modifier.testTag("project-discard"), icon = G.Trash, secondary = true,
            danger = true) { discard = true }
        Action(t(R.string.cancel), secondary = true, onClick = dismiss)
    }
}

@Composable
internal fun ProjectEditorScreen(
    fleet: Fleet,
    page: ProjectFilesPage,
    editor: ProjectEditor,
    expanded: Boolean,
    back: () -> Unit,
) {
    val context = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = LocalFocusManager.current
    val buffer = editor.current
    val source = editor.source
    var dialog by remember(editor) { mutableStateOf<SourceDialog?>(null) }
    var finding by remember(buffer) { mutableStateOf(false) }
    var proposal by remember(editor) { mutableStateOf<FileSave?>(null) }
    var question by remember(editor) { mutableStateOf<FileQuestion?>(null) }
    val close = { dialog = null }
    val quoteLabel = t(if (editor.dirty) R.string.doc_quote_draft else R.string.doc_quote_source)
    fun unfocus() {
        focus.clearFocus()
        keyboard?.hide()
    }
    fun save() {
        unfocus()
        if (page.canSave) proposal = FileSave(Target(page.terminal), editor)
    }
    fun ask() {
        unfocus()
        question = page.question(quoteLabel)
    }
    fun select() {
        unfocus()
        dialog = SourceDialog.Range
    }
    fun closeSearch() {
        unfocus()
        finding = false
    }

    BackHandler(finding, onBack = ::closeSearch)
    Column(Modifier.fillMaxSize().onPreviewKeyEvent { key ->
        if (key.type != KeyEventType.KeyDown) false
        else if (key.key == Key.Escape) {
            if (finding) closeSearch() else back()
            true
        } else if (!(key.isCtrlPressed || key.isMetaPressed)) false
        else when (key.key) {
            Key.S -> { save(); true }
            Key.Z, Key.Y -> {
                if (finding || !editor.editable) false
                else { buffer.undo(key.key == Key.Y || key.isShiftPressed); true }
            }
            Key.F -> { finding = true; true }
            Key.L -> { select(); true }
            Key.P -> { back(); true }
            else -> false
        }
    }) {
        val tools: @Composable RowScope.() -> Unit = {
            Tool(G.Bot, t(R.string.doc_quote), Modifier.testTag("project-ask"), enabled = page.canAsk, onClick = ::ask)
            Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("project-options")) {
                unfocus()
                dialog = SourceDialog.Options
            }
            val check = page.needsCheck
            val label = t(if (check) R.string.doc_check else R.string.save)
            val action = if (check) "project-check" else "project-save"
            TextButton(
                modifier = Modifier.testTag(action).heightIn(min = 48.dp).semantics { contentDescription = label },
                enabled = if (check) page.canRequest else page.canSave,
                contentPadding = PaddingValues(horizontal = 7.dp, vertical = 4.dp),
                onClick = { if (check) page.check() else save() },
            ) {
                Text(t(if (check) R.string.doc_verify else R.string.save), fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (page.tab == null) {
            val machine = page.host.profile.name
            val subtitle = if (editor.dirty) t(R.string.file_draft) + " · " + machine else machine
            Top(editor.path.substringAfterLast('/'), subtitle, {
                Tool(if (expanded) G.X else G.ArrowLeft, t(R.string.back), Modifier.testTag("project-editor-back"), onClick = back)
            }, tools)
        } else {
            Row(Modifier.fillMaxWidth().padding(end = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).heightIn(min = 48.dp).testTag("editor-location")
                    .clickable(page.terminal.canFindFiles && !page.busy, onClickLabel = t(R.string.nav_search_project)) {
                        unfocus()
                        fleet.open(ProjectFilesPage(page.terminal, workspace = fleet))
                    }.padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(7.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Glyph(G.FolderOpen, tint = ink.muted, size = 16.dp)
                    Text(visibleText(page.shown(editor)), fontSize = 13.sp, lineHeight = 18.sp,
                        color = ink.muted, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
                }
                tools()
            }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (editor.comparing) {
            CompareControls(editor, page.canRequest) { unfocus(); dialog = SourceDialog.Compare }
        } else if (!source.editable) CopyText(t(R.string.doc_read_only), Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
        // That its computer is away is said by the session over a file that is a tab of it, with the way back.
        val message = page.message?.takeUnless { it == R.string.project_offline && page.tab != null }
        if (message != null && (!editor.comparing || page.problem != null || !page.online)) {
            Box(Modifier.fillMaxWidth().heightIn(max = if (largeText) 142.dp else 98.dp)
                .verticalScroll(rememberScrollState())) {
                ErrorNote(t(message))
            }
        }
        if (finding) SourceFind(buffer, editor.editable, ::closeSearch)
        SourceEditor(page, editor, Modifier.fillMaxWidth().weight(1f))
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val panelWidth = maxWidth
            val line = buffer.span
            val at = buffer.selection.min
            val column = Character.codePointCount(buffer.body, buffer.lines.start(line.first), at) + 1
            val display = if (line.first == line.last) "${line.first}:$column" else "${line.first}–${line.last}"
            val position = if (line.first == line.last) t(R.string.file_position, line.first, column)
                else t(R.string.doc_lines, line.first, line.last)
            Row(Modifier.foot().fillMaxWidth().padding(horizontal = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                Tool(G.Search, t(R.string.doc_find), Modifier.testTag("project-find"), active = finding) {
                    if (finding) closeSearch() else finding = true
                }
                if (editor.editable) {
                    Tool(G.Undo2, t(R.string.undo), Modifier.testTag("project-undo"), enabled = buffer.canUndo) { buffer.undo() }
                    Tool(G.Redo2, t(R.string.redo), Modifier.testTag("project-redo"), enabled = buffer.canRedo) { buffer.undo(true) }
                }
                if (panelWidth >= 430.dp && editor.editable) Tool(G.MoveRight, t(R.string.file_indent)) { buffer.replace("    ") }
                if (panelWidth >= 490.dp) Tool(G.Copy, t(R.string.doc_copy_text)) {
                    page.copyText(context, buffer.excerpt(editor.path).content)
                }
                val rangeLabel = t(R.string.doc_range)
                TextButton(onClick = ::select, modifier = Modifier.testTag("project-lines").weight(1f)
                    .heightIn(min = 48.dp).semantics { contentDescription = "$rangeLabel. $position" },
                    contentPadding = PaddingValues(horizontal = 3.dp)) {
                    Glyph(G.ListOrdered, size = 19.dp)
                    Spacer(Modifier.width(6.dp))
                    Text(display, Modifier.testTag("project-position"), color = ink.muted, fontSize = 13.sp,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Tool(G.KeyboardOff, t(R.string.terminal_keyboard_hide), Modifier.testTag("project-hide"), onClick = ::unfocus)
            }
        }
    }

    when (dialog) {
        SourceDialog.Options -> Sheet(t(R.string.options), close) {
            DocumentAddress(page, editor)
            CopyText(t(R.string.doc_format, buffer.lines.count, if (source.crlf) "CRLF" else "LF"))
            Group {
                Detail(t(R.string.doc_range), icon = G.ListOrdered, onClick = ::select)
                Rule()
                Detail(t(R.string.doc_check), Modifier.testTag("project-refresh-disk"), icon = G.RefreshCw,
                    enabled = page.canRequest) { close(); page.check() }
                Rule()
                if (editor.editable) {
                    Detail(t(R.string.file_indent), icon = G.MoveRight) { buffer.replace("    "); close() }
                    Rule()
                }
                Detail(t(R.string.doc_copy_text), icon = G.Copy) {
                    page.copyText(context, buffer.excerpt(editor.path).content)
                    close()
                }
                Rule()
                Detail(t(R.string.doc_copy_location), icon = G.Link) {
                    page.copyText(context, buffer.excerpt(page.named(editor.path)).reference)
                    close()
                }
                Rule()
                Detail(t(R.string.doc_copy_all), icon = G.Copy) { page.copyText(context, buffer.body); close() }
                if (editor.previous != null && !editor.comparing) {
                    Rule()
                    Detail(t(R.string.doc_restore), Modifier.testTag("project-restore"), icon = G.Undo2,
                        enabled = !page.busy) { close(); editor.restore() }
                }
                if (editor.retain) {
                    Rule()
                    Detail(t(R.string.file_discard), Modifier.testTag("project-discard"), icon = G.Trash,
                        enabled = !page.busy, danger = true) { dialog = SourceDialog.Discard }
                }
            }
            CopyText(t(R.string.doc_editor_hint))
        }
        SourceDialog.Range -> SourceRange(buffer, close)
        SourceDialog.Compare -> editor.disk?.let { disk ->
            Sheet(t(R.string.doc_compare), close) {
                DocumentAddress(page, editor)
                CopyText(t(R.string.doc_conflict))
                Group {
                    Detail(t(R.string.doc_keep), Modifier.testTag("project-keep-edits"), t(R.string.doc_keep_hint),
                        icon = G.Pencil, enabled = page.canRequest && disk.editable) {
                        close()
                        page.chooseDisk(disk, useDisk = false)
                    }
                    Rule()
                    Detail(t(R.string.doc_use_disk), Modifier.testTag("project-use-disk"), t(R.string.doc_disk_hint),
                        icon = G.Laptop, enabled = page.canRequest, danger = true) { dialog = SourceDialog.ConfirmDisk }
                }
                Action(t(R.string.cancel), secondary = true, onClick = close)
            }
        }
        SourceDialog.ConfirmDisk -> editor.disk?.let { disk ->
            Confirm(t(R.string.doc_use_disk), t(R.string.doc_disk_hint), t(R.string.doc_use_disk), close, danger = true) {
                close()
                page.chooseDisk(disk, useDisk = true)
            }
        }
        SourceDialog.Discard -> Confirm(t(R.string.file_discard), t(R.string.file_discard_body, editor.path),
            t(R.string.file_discard), close, danger = true) {
            close()
            page.returnToList(discard = true)
            if (page.alone != null) fleet.back()
        }
        null -> Unit
    }

    proposal?.let { save ->
        Sheet(t(R.string.doc_save, page.host.profile.name), { proposal = null }) {
            DocumentAddress(page, editor)
            CopyText(t(R.string.doc_save_note))
            Action(t(R.string.save), Modifier.testTag("project-confirm-save"), G.Save,
                enabled = page.canSave && save.target.selected && save.text == editor.draft.body) {
                proposal = null
                page.save(save)
            }
            Action(t(R.string.cancel), secondary = true) { proposal = null }
        }
    }
    question?.let { value ->
        Sheet(t(R.string.doc_quote), { question = null }) {
            DocumentAddress(page, editor)
            Text(value.excerpt.reference, color = ink.tint, fontWeight = FontWeight.SemiBold)
            SelectionContainer {
                Text(value.excerpt.content, fontFamily = FontFamily.Monospace, color = ink.text, fontSize = 14.sp,
                    modifier = Modifier.fillMaxWidth().heightIn(max = 200.dp).verticalScroll(rememberScrollState())
                        .background(ink.layer).padding(12.dp))
            }
            CopyText(t(if (value.previous.isEmpty()) R.string.doc_quote_new else R.string.doc_quote_append))
            Action(t(R.string.doc_quote_open), Modifier.testTag("project-confirm-ask"), G.MessageSquarePlus,
                enabled = page.canAsk && value.target.selected) {
                question = null
                page.attach(fleet, value)
            }
            Action(t(R.string.cancel), secondary = true) { question = null }
        }
    }
}

@Composable
private fun DocumentAddress(page: ProjectFilesPage, editor: ProjectEditor) {
    Group {
        Detail(page.host.profile.name, subtitle = visibleText(page.terminal.facts.label), icon = G.Laptop)
        Rule()
        Detail(visibleText(editor.path), subtitle = visibleText(editor.source.root), icon = G.FileCode)
    }
}

@Composable
private fun CompareControls(editor: ProjectEditor, enabled: Boolean, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().background(ink.warning.copy(alpha = .09f)).padding(horizontal = 7.dp),
        verticalAlignment = Alignment.CenterVertically) {
        for (disk in listOf(false, true)) {
            val selected = editor.showingDisk == disk
            val option = t(if (disk) R.string.doc_disk else R.string.doc_draft)
            TextButton(onClick = { editor.showingDisk = disk },
                modifier = Modifier.weight(if (disk) 1.2f else 1f).heightIn(min = 48.dp)
                    .testTag(if (disk) "project-disk" else "project-mine"),
                contentPadding = PaddingValues(horizontal = 2.dp, vertical = 5.dp)) {
                if (!largeText) {
                    Glyph(if (selected) G.CircleCheck else G.Circle, size = 16.dp)
                    Spacer(Modifier.width(5.dp))
                }
                Text(option, fontSize = 14.sp, lineHeight = 18.sp, fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                    color = if (selected) ink.tint else ink.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        val label = t(R.string.doc_compare)
        FilledTonalButton(onClick = choose, enabled = enabled, modifier = Modifier.testTag("project-compare")
            .heightIn(min = 48.dp).semantics { contentDescription = label },
            contentPadding = PaddingValues(horizontal = 13.dp, vertical = 5.dp)) {
            Text(t(R.string.doc_decide), fontSize = 14.sp)
        }
    }
}

@Composable
private fun SourceRange(buffer: ProjectBuffer, close: () -> Unit) {
    val selected = buffer.span
    var first by remember(buffer) { mutableStateOf(selected.first.toString()) }
    var last by remember(buffer) { mutableStateOf(if (selected.first == selected.last) "" else selected.last.toString()) }
    val a = first.toIntOrNull()?.takeIf { it in 1..buffer.lines.count }
    val b = if (last.isEmpty()) a else last.toIntOrNull()?.takeIf { it in 1..buffer.lines.count && it >= (a ?: 1) }
    Sheet(t(R.string.doc_range), close) {
        CopyText(t(R.string.doc_range_hint, buffer.lines.count))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Field(first, t(R.string.doc_first), Modifier.weight(1f).testTag("project-first"),
                keyboard = KeyboardType.Number, invalid = a == null) { first = it }
            Field(last, t(R.string.doc_last), Modifier.weight(1f).testTag("project-last"),
                keyboard = KeyboardType.Number, invalid = b == null && last.isNotEmpty()) { last = it }
        }
        Action(t(R.string.doc_range_set), Modifier.testTag("project-select"), icon = G.ListOrdered,
            enabled = a != null && b != null) {
            if (a != null && b != null) buffer.selectLines(a, b)
            close()
        }
        Action(t(R.string.doc_goto), Modifier.testTag("project-goto"), enabled = a != null, secondary = true) {
            if (a != null) buffer.goto(a)
            close()
        }
    }
}

@Composable
private fun SourceFind(buffer: ProjectBuffer, editable: Boolean, close: () -> Unit) {
    var query by remember { mutableStateOf("") }
    var replacement by remember { mutableStateOf("") }
    var replacing by remember { mutableStateOf(false) }
    var sensitive by remember { mutableStateOf(false) }
    var hits by remember { mutableStateOf<CodeMatches?>(null) }
    var match by remember { mutableIntStateOf(0) }
    val ready = hits?.let { it.query == query && it.count > 0 } == true

    fun select(back: Boolean) {
        val found = hits ?: return
        if (found.query != query) return
        match = found.next(buffer.selection, back) ?: return
        buffer.select(found[match])
    }

    LaunchedEffect(query, buffer.body, sensitive) {
        hits = null
        match = 0
        if (query.isNotEmpty()) {
            delay(75)
            val text = buffer.body
            val input = query
            val matchCase = sensitive
            val found = withContext(Dispatchers.Default) { CodeMatches.find(text, input, matchCase) }
            if (text != buffer.body || query != input || sensitive != matchCase) return@LaunchedEffect
            hits = found
            if (found.count > 0) buffer.select(found[0])
        }
    }
    Row(Modifier.fillMaxWidth().padding(start = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        Field(query, t(R.string.doc_find), Modifier.weight(1f).testTag("project-find-query"), focus = true,
            invalid = hits?.count == 0, submit = { select(false) }) { if (it.length <= 1024) query = it }
        Tool(G.ChevronUp, t(R.string.previous), enabled = ready) { select(true) }
        Tool(G.ChevronDown, t(R.string.next), Modifier.testTag("project-next"), enabled = ready) { select(false) }
        Tool(G.X, t(R.string.close), Modifier.testTag("project-find-close"), onClick = close)
    }
    Row(Modifier.fillMaxWidth().padding(start = 5.dp), verticalAlignment = Alignment.CenterVertically) {
        Tool(G.CaseSensitive, t(R.string.file_case), active = sensitive) { sensitive = !sensitive }
        if (editable) Tool(G.TextCursorInput, t(R.string.file_replace), active = replacing) { replacing = !replacing }
        if (replacing && editable) {
            Field(replacement, t(R.string.file_replace), Modifier.weight(1f).testTag("project-replacement")) {
                if (it.length <= 4096) replacement = it
            }
            Tool(G.Check, t(R.string.file_replace), enabled = ready && hits?.get(match) == buffer.selection) {
                buffer.replace(replacement)
            }
        } else hits?.let {
            Text(if (it.count > 0) t(R.string.doc_match, match + 1, it.count) else t(R.string.doc_no_match),
                color = ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 13.sp)
        }
    }
}
