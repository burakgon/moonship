package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.Image
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.RemoteRevision
import com.bgnresearch.moonship.bridge.Shell

@Composable
internal fun PreviewScreen(page: FileBrowser, preview: FilePreview, expanded: Boolean, back: () -> Unit) {
    val context = LocalContext.current
    val file = preview.entry
    val body = preview.lines
    val bitmap = preview.image
    fun open(share: Boolean) {
        try { preview.document.present(context, share) } catch (_: Exception) {
            page.host.notice = R.string.file_unsupported_open
        }
    }

    Column(Modifier.fillMaxSize()) {
        Top(file.name, byteSize(file.size), {
            Tool(if (expanded) G.X else G.ArrowLeft, t(R.string.close), enabled = !page.busy, onClick = back)
        }) {
            if ((file.size ?: Long.MAX_VALUE) <= RemoteRevision.LIMIT) {
                Tool(G.Pencil, t(R.string.file_edit), Modifier.testTag("preview-edit"), enabled = page.online && !page.busy) {
                    page.edit(file)
                }
            }
            Tool(G.Download, t(R.string.file_download), enabled = !page.busy) { page.prepareExport(preview.document) }
            Tool(G.Share2, t(R.string.share), enabled = !page.busy) { open(true) }
        }
        if (!expanded) {
            ErrorNote(page.problem?.let { t(it) })
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        }
        when {
            body != null -> SelectionContainer(Modifier.weight(1f)) {
                LazyColumn(Modifier.fillMaxSize().background(ink.layer), contentPadding = PaddingValues(14.dp)) {
                    items(body.size) { index ->
                        Text(body[index].ifEmpty { " " }, fontFamily = FontFamily.Monospace,
                            lineHeight = 20.sp, fontSize = 14.sp)
                    }
                }
            }
            bitmap != null -> Box(Modifier.weight(1f).fillMaxWidth().clipToBounds()) {
                var scale by remember(preview) { mutableFloatStateOf(1f) }
                var pan by remember(preview) { mutableStateOf(Offset.Zero) }
                Image(
                    bitmap.asImageBitmap(), file.name, Modifier.fillMaxSize()
                        .pointerInput(preview) {
                            detectTapGestures(onDoubleTap = {
                                scale = if (scale > 1f) 1f else 2f
                                pan = Offset.Zero
                            })
                        }
                        .pointerInput(preview) {
                            detectTransformGestures { center, move, zoom, _ ->
                                val next = (scale * zoom).coerceIn(1f, 8f)
                                val relative = center - Offset(size.width / 2f, size.height / 2f)
                                val transform = relative + (pan - relative) * (next / scale) + move
                                scale = next
                                val x = size.width * (next - 1f) / 2
                                val y = size.height * (next - 1f) / 2
                                pan = Offset(transform.x.coerceIn(-x, x), transform.y.coerceIn(-y, y))
                            }
                        }
                        .graphicsLayer {
                            scaleX = scale
                            scaleY = scale
                            translationX = pan.x
                            translationY = pan.y
                        },
                )
            }
            else -> Column(Modifier.weight(1f).fillMaxWidth().padding(28.dp),
                verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                Glyph(G.File, size = 42.dp)
                Spacer(Modifier.height(14.dp))
                CopyText(t(R.string.file_no_preview))
            }
        }
        TextButton(onClick = { open(false) }, modifier = Modifier.align(Alignment.CenterHorizontally)) {
            Glyph(G.ExternalLink, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text(t(R.string.file_external))
        }
    }
}

private enum class EditorOption { Menu, Save, Copy, Discard, Reload }

@Composable
internal fun FileEditor(page: FileBrowser, value: DocumentDraft, back: () -> Unit) {
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = remember(value) { FocusRequester() }
    val file = value.original?.file
    val title = file?.name ?: t(R.string.file_new)
    val label = value.name.ifBlank { title }
    val active = !page.busy
    val canSave = active && page.online && value.savable
    var option by remember(value) { mutableStateOf<EditorOption?>(null) }
    var finding by remember(value) { mutableStateOf(false) }
    val cancel = { option = null }
    fun save() {
        if (canSave) {
            keyboard?.hide()
            if (file == null) page.save() else option = EditorOption.Save
        }
    }

    Column(Modifier.fillMaxSize().onPreviewKeyEvent { key ->
        if ((!key.isCtrlPressed && !key.isMetaPressed) || key.type != KeyEventType.KeyDown || !active) false
        else when (key.key) {
            Key.S -> { save(); true }
            Key.Z -> { value.undo(key.isShiftPressed); true }
            Key.Y -> { value.undo(true); true }
            Key.F -> { finding = !finding; true }
            else -> false
        }
    }) {
        Top(title, if (value.changed) t(R.string.file_draft) else value.folder, {
            Tool(G.ArrowLeft, t(R.string.back), enabled = active, onClick = back)
        }) {
            Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("editor-options"), enabled = active) {
                option = EditorOption.Menu
            }
            TextButton(onClick = ::save, enabled = canSave, modifier = Modifier.testTag("save-file")) {
                Text(t(R.string.save), fontWeight = FontWeight.SemiBold)
            }
        }
        if (file == null && !finding) {
            val valid = value.name.isEmpty() || Shell.validName(value.name)
            Field(value.name, t(R.string.file_name), Modifier.padding(horizontal = 12.dp, vertical = 4.dp)
                .testTag("file-name"), enabled = active, invalid = !valid) { value.name = it }
            if (!valid) ErrorNote(t(R.string.file_invalid_name))
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.problem?.let { t(it) } ?: if (!page.online) t(R.string.failure_offline) else null)
        if (finding) EditorSearch(value, active) { finding = false; focus.requestFocus() }

        BasicTextField(
            state = value.value,
            inputTransformation = InputTransformation {
                if (length > RemoteRevision.LIMIT) {
                    revertAllChanges()
                    page.problem = R.string.file_too_large
                } else if (page.problem == R.string.file_too_large) page.problem = null
            },
            modifier = Modifier.fillMaxWidth().weight(1f).background(ink.layer).testTag("file-content")
                .semantics { contentDescription = title }.focusRequester(focus).padding(14.dp),
            enabled = active,
            textStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = prefs.fontSize.coerceAtLeast(14f).sp,
                color = ink.text, lineHeight = (prefs.fontSize.coerceAtLeast(14f) * prefs.lineSpacing).sp),
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Text,
            ),
            cursorBrush = SolidColor(ink.tint),
        )
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Tool(G.Undo2, t(R.string.undo), enabled = active && value.canUndo) { value.undo(false) }
            Tool(G.Redo2, t(R.string.redo), enabled = active && value.canRedo) { value.undo(true) }
            Tool(G.MoveRight, t(R.string.file_indent), enabled = active) { value.insert("    "); focus.requestFocus() }
            Tool(G.Search, t(R.string.file_find), enabled = active, active = finding) { finding = !finding }
            val (line, column) = value.position
            Text(t(R.string.file_position, line, column), fontSize = 12.sp, color = ink.muted,
                modifier = Modifier.padding(horizontal = 7.dp))
            Tool(G.KeyboardOff, t(R.string.terminal_keyboard_hide)) { keyboard?.hide() }
        }
    }

    when (option) {
        EditorOption.Menu -> Sheet(t(R.string.options), cancel) {
            Group {
                Detail(t(R.string.file_save_copy), icon = G.Copy, enabled = page.online,
                    modifier = Modifier.testTag("save-copy")) { option = EditorOption.Copy }
                if (file != null) {
                    Rule()
                    Detail(t(R.string.file_reload), icon = G.RefreshCw, enabled = page.online) { option = EditorOption.Reload }
                }
                Rule()
                Detail(t(R.string.file_discard), icon = G.Trash, danger = true) { option = EditorOption.Discard }
            }
        }
        EditorOption.Save -> Confirm(t(R.string.file_save_title),
            t(R.string.file_save_body, label, page.host.profile.name), t(R.string.save), cancel) {
            cancel()
            page.save()
        }
        EditorOption.Copy -> FilenameSheet(t(R.string.file_save_copy), value.name, t(R.string.save), cancel) {
            cancel()
            page.save(it)
        }
        EditorOption.Discard -> Confirm(t(R.string.file_discard), t(R.string.file_discard_body, label),
            t(R.string.file_discard), cancel, danger = true) { cancel(); page.discard() }
        EditorOption.Reload -> if (file != null) Confirm(t(R.string.file_reload),
            t(R.string.file_reload_body, page.host.profile.name), t(R.string.file_reload), cancel, danger = true) {
            cancel()
            page.edit(file, reload = true)
        }
        null -> Unit
    }
}

@Composable
private fun EditorSearch(value: DocumentDraft, enabled: Boolean, dismiss: () -> Unit) {
    var query by remember { mutableStateOf("") }
    var sensitive by remember { mutableStateOf(false) }
    var replacing by remember { mutableStateOf(false) }
    var replacement by remember { mutableStateOf("") }
    var missing by remember { mutableStateOf(false) }
    fun find(back: Boolean) { missing = !value.find(query, back, sensitive) }
    Row(Modifier.padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Field(query, t(if (missing) R.string.no_matches else R.string.file_find), Modifier.weight(1f), focus = true,
            invalid = missing, enabled = enabled, submit = { find(false) }) { query = it; missing = false }
        Tool(G.ChevronUp, t(R.string.previous), enabled = enabled && query.isNotEmpty()) { find(true) }
        Tool(G.ChevronDown, t(R.string.next), enabled = enabled && query.isNotEmpty()) { find(false) }
        Tool(G.X, t(R.string.close), onClick = dismiss)
    }
    Row(Modifier.padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Tool(G.CaseSensitive, t(R.string.file_case), active = sensitive) { sensitive = !sensitive; missing = false }
        Tool(G.TextCursorInput, t(R.string.file_replace), active = replacing) { replacing = !replacing }
        if (replacing) {
            Field(replacement, t(R.string.file_replace), Modifier.weight(1f), enabled = enabled) { replacement = it }
            Tool(G.Check, t(R.string.file_replace), enabled = enabled && value.selected(query, sensitive) &&
                value.value.text.length - query.length + replacement.length <= RemoteRevision.LIMIT) {
                value.insert(replacement)
                find(false)
            }
        }
    }
}
