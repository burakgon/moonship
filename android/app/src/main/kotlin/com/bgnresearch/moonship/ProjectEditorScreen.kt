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
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.foot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private enum class SourceDialog { Options, Range, Copy, Discard }

private fun ProjectFilesPage.copyText(context: Context, value: String) {
    try {
        context.copy(value)
        host.notice = R.string.copied
    } catch (_: Exception) {
        problem = R.string.doc_copy_failed
    }
}

@Composable
internal fun ProjectEditorScreen(
    fleet: Fleet,
    page: ProjectFilesPage,
    editor: ProjectEditor,
    expanded: Boolean,
    /** Its page goes: a draft of a file that is nowhere else was discarded. */
    gone: () -> Unit,
    back: () -> Unit,
) {
    val context = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = LocalFocusManager.current
    val buffer = editor.current
    val source = editor.file
    val typing = keyboardUp()
    var dialog by remember(editor) { mutableStateOf<SourceDialog?>(null) }
    var finding by remember(buffer) { mutableStateOf(false) }
    /** What Save writes, once it was said where. */
    var proposal by remember(editor) { mutableStateOf<String?>(null) }
    var question by remember(editor) { mutableStateOf<FileQuestion?>(null) }
    val close = { dialog = null }
    val discarded = t(R.string.doc_discarded)
    val undo = t(R.string.undo)
    val quoteLabel = t(if (editor.changed) R.string.doc_quote_draft else R.string.doc_quote_source)
    fun unfocus() {
        focus.clearFocus()
        keyboard?.hide()
    }
    fun save() {
        unfocus()
        // One that is not there yet replaces nothing.
        if (page.canSave) if (editor.file.isNew) page.save() else proposal = editor.text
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
    fun discard() {
        unfocus()
        if (editor.gone || editor.file.isNew) {
            fleet.discard(editor, discarded, undo)
            gone()
        } else editor.discard()
    }

    Looks(editor, page.desk)
    Told(fleet, editor)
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
            val label = t(R.string.save)
            TextButton(
                modifier = Modifier.testTag("project-save").heightIn(min = 48.dp).semantics { contentDescription = label },
                enabled = page.canSave,
                contentPadding = PaddingValues(horizontal = 7.dp, vertical = 4.dp),
                onClick = ::save,
            ) {
                Text(label, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        // What is in sight, where that is not simply the file as it is on the computer.
        val state = when {
            editor.showingThere -> t(R.string.doc_on_computer)
            !source.editable -> t(R.string.doc_read_only)
            editor.changed -> t(R.string.file_draft)
            else -> null
        }
        if (page.tab == null) {
            Top(visibleText(editor.name), listOfNotNull(state, visibleText(page.host.profile.name)).joinToString(" · "), {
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
                    Text(listOfNotNull(visibleText(page.shown(editor)), state).joinToString(" · "), fontSize = 13.sp, lineHeight = 18.sp,
                        color = ink.muted, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
                }
                tools()
            }
        }
        if (page.busy || editor.saving || editor.checking) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (finding) SourceFind(buffer, editor.editable, ::closeSearch)
        SourceEditor(page, editor, Modifier.fillMaxWidth().weight(1f))
        Standing(fleet, page, editor, typing, ::unfocus, copy = { dialog = SourceDialog.Copy }) { dialog = SourceDialog.Discard }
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
                if (editor.comparing) {
                    Detail(t(if (editor.showingThere) R.string.doc_show_draft else R.string.doc_show_there), Modifier.testTag("project-compare"),
                        icon = if (editor.showingThere) G.Pencil else G.Laptop) { close(); editor.showingThere = !editor.showingThere }
                    Rule()
                }
                Detail(t(R.string.doc_range), icon = G.ListOrdered, onClick = ::select)
                Rule()
                Detail(t(R.string.doc_check), Modifier.testTag("project-refresh-disk"), icon = G.RefreshCw,
                    enabled = page.desk.open && !editor.saving) { close(); editor.check(page.desk) }
                Rule()
                if (editor.root.isEmpty() || !source.editable || editor.copyHelps) {
                    Detail(t(R.string.file_save_copy), Modifier.testTag("project-copy"), icon = G.Save, enabled = page.desk.open) { dialog = SourceDialog.Copy }
                    Rule()
                }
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
                if (editor.previous != null) {
                    Rule()
                    Detail(t(R.string.doc_restore), Modifier.testTag("project-restore"), icon = G.Undo2,
                        enabled = !editor.saving) { close(); editor.restore() }
                }
                if (editor.changed) {
                    Rule()
                    Detail(t(R.string.file_discard), Modifier.testTag("project-discard"), icon = G.Trash,
                        enabled = !editor.saving, danger = true) { dialog = SourceDialog.Discard }
                }
            }
            CopyText(t(R.string.doc_editor_hint))
        }
        SourceDialog.Range -> SourceRange(buffer, close)
        SourceDialog.Copy -> SaveCopy(page, editor, close)
        SourceDialog.Discard -> AskBeside(t(R.string.doc_discard_ask, visibleText(editor.name)),
            listOf(Answer(t(R.string.file_discard), "project-discard-confirm", run = ::discard)), close, tag = "project-discard-ask")
        null -> Unit
    }

    proposal?.let { text ->
        Sheet(t(R.string.doc_save, page.host.profile.name), { proposal = null }) {
            DocumentAddress(page, editor)
            CopyText(t(R.string.doc_save_note))
            Action(t(R.string.save), Modifier.testTag("project-confirm-save"), G.Save,
                enabled = page.canSave && text == editor.text) {
                proposal = null
                page.save()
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
        Detail(visibleText(editor.path), subtitle = visibleText(editor.root), icon = G.FileCode)
    }
}

/** Asks the computer what it holds as the file comes into sight, the app comes back or the computer is reached anew: it may have changed since it was read. */
@Composable
private fun Looks(editor: ProjectEditor, desk: SourceDesk) {
    val open = desk.open
    val inSight = LocalLifecycleOwner.current.lifecycle.currentStateFlow.collectAsState().value.isAtLeast(Lifecycle.State.RESUMED)
    LaunchedEffect(editor, open, inSight) {
        if (open && inSight && editor.seen.let { it == null || System.currentTimeMillis() - it !in 0..JUST_READ }) editor.check(desk, quiet = true)
    }
}

/** How long a file counts as just read, in ms. */
private const val JUST_READ = 3_000L

/** Discards a draft whose own page is not in sight, or goes with it. Undo puts it back among those on this phone. */
internal fun Fleet.discard(draft: ProjectEditor, words: String, undo: String) {
    draft.discard()
    draft.notice = null
    notices.say(Notice(words, undo, tag = "project-told", actionTag = "project-restore-notice") { draft.restore() })
}

/** What was just done, in the app's own place for that. */
@Composable
private fun Told(fleet: Fleet, editor: ProjectEditor) {
    val notice = editor.notice ?: return
    val words = when (notice) {
        ProjectEditor.Notice.Saved -> t(R.string.doc_saved)
        ProjectEditor.Notice.SavedButNewer -> t(R.string.doc_saved_newer)
        ProjectEditor.Notice.Checked -> t(R.string.doc_checked)
        ProjectEditor.Notice.Loaded -> t(R.string.doc_loaded)
        ProjectEditor.Notice.Discarded -> t(R.string.doc_discarded)
        is ProjectEditor.Notice.Copied -> t(R.string.doc_copied_as, visibleText(notice.name))
    }
    val undo = if (notice == ProjectEditor.Notice.Loaded || notice == ProjectEditor.Notice.Discarded) t(R.string.undo) else null
    LaunchedEffect(editor, notice) {
        editor.notice = null
        // The draft can be taken back until something else was written over the file.
        val taken = editor.previous
        fleet.notices.say(Notice(words, undo, tag = "project-told", actionTag = "project-restore-notice", still = { undo == null || editor.previous === taken }) {
            if (editor.previous === taken) editor.restore()
        })
    }
}

/** The one plane over the text's foot: what is to be chosen, else what keeps the file from being written. */
@Composable
private fun Standing(fleet: Fleet, page: ProjectFilesPage, editor: ProjectEditor, typing: Boolean, unfocus: () -> Unit, copy: () -> Unit, discard: () -> Unit) {
    val beside = Modifier.padding(horizontal = Measure.margin, vertical = 6.dp)
    val keep = t(R.string.doc_keep)
    val host = page.host
    val said = page.problem ?: editor.message
    when {
        editor.gone && editor.changed -> AskPlane(Status.Failed, t(R.string.doc_there_gone), beside, "project-gone", folded = typing, unfold = unfocus, answers = {
            AnswerPair(t(R.string.file_discard), keep, discard, { editor.resolve(load = false) }, plainTag = "project-use-disk", mainTag = "project-keep")
        })
        editor.gone -> NetLine(Net.Failed, t(R.string.doc_there_gone), beside, "project-gone", t(R.string.doc_keep_file)) { editor.resolve(load = false) }
        editor.comparing -> AskPlane(Status.Failed, t(R.string.doc_there_changed), beside, "project-changed", folded = typing, unfold = unfocus, answers = {
            AnswerPair(t(R.string.doc_use_there), keep, { editor.resolve(load = true) }, { editor.resolve(load = false) },
                plainTag = "project-use-disk", mainTag = "project-keep")
        })
        // Over a file that is a tab of its session, that one says so.
        !page.desk.open && page.tab == null -> ComputerNet(host, away = true, "project", waysBack(fleet)) {}
        said == null -> if (editor.changed && host.shelf.unsafe) NetLine(Net.Failed, t(R.string.doc_unsafe), beside, "project-unsafe")
        said == editor.message && editor.copyHelps -> NetLine(Net.Failed, t(said), beside, "project-message", t(R.string.file_save_copy), onAction = copy)
        said == editor.message && editor.needsCheck -> NetLine(Net.Failed, t(said), beside, "project-message", t(R.string.doc_verify)) { editor.check(page.desk) }
        else -> NetLine(Net.Failed, t(said), beside, "project-message")
    }
}

/** Asks for the name of a copy beside the file. */
@Composable
private fun SaveCopy(page: ProjectFilesPage, editor: ProjectEditor, close: () -> Unit) {
    val wrong = t(R.string.file_invalid_name)
    val offered = remember(editor) { editor.copyName }
    NameAlert(t(R.string.file_save_copy), "", offered, { editor.saveCopy(it.ifEmpty { offered }, page.desk) }, close, "project-copy-name", start = offered) {
        if (it.isEmpty() || Shell.validName(it)) null else wrong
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
