package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.maxLengthReject
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.core.graphics.withScale
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp

private val MarkTool.nameAndIcon get() = when (this) {
    MarkTool.Pen -> R.string.markup_pen to G.Pencil
    MarkTool.Arrow -> R.string.markup_arrow to G.ArrowUpRight
    MarkTool.Box -> R.string.markup_box to G.Square
    MarkTool.Pin -> R.string.markup_pin to G.Pin
    MarkTool.Cover -> R.string.markup_cover to G.EyeOff
}

private val MarkColor.description get() = when (this) {
    MarkColor.Red -> R.string.markup_red
    MarkColor.Yellow -> R.string.markup_yellow
    MarkColor.Green -> R.string.markup_green
    MarkColor.Blue -> R.string.markup_blue
    MarkColor.White -> R.string.markup_white
}

@Composable
internal fun MarkupScreen(fleet: Fleet, page: MarkupPage) {
    val draft = page.draft
    val focus = remember { FocusRequester() }
    LaunchedEffect(page, page.editing) { if (!page.editing) focus.requestFocus() }
    BackHandler { page.back(fleet) }
    Column(Modifier.fillMaxSize().onPreviewKeyEvent {
        val key = it.nativeKeyEvent
        if (page.toolbar && (key.isCtrlPressed || key.isMetaPressed) && key.action == KeyEvent.ACTION_DOWN &&
            key.keyCode == KeyEvent.KEYCODE_Z
        ) {
            if (key.isShiftPressed) draft.redo() else draft.undo()
            true
        } else false
    }.focusRequester(focus).focusable(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
            Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("markup-back"), enabled = !page.busy) { page.back(fleet) }
            Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(1.dp)) {
                val history = remember(draft, draft.revision) { draft.marks.canUndo to draft.marks.canRedo }
                Tool(G.Undo2, t(R.string.undo), Modifier.testTag("markup-undo"),
                    enabled = page.toolbar && history.first, onClick = draft::undo)
                Tool(G.Redo2, t(R.string.redo), Modifier.testTag("markup-redo"),
                    enabled = page.toolbar && history.second, onClick = draft::redo)
                if (page.remember) Tool(G.Trash, t(R.string.remove), Modifier.testTag("markup-remove"),
                    enabled = page.toolbar, color = ink.warning) { page.deleting = true }
            }
            Tool(G.Share2, t(R.string.share), Modifier.testTag("markup-share"), enabled = page.toolbar) { page.prepare(false) }
            Tool(G.Upload, t(R.string.file_upload), Modifier.testTag("markup-upload"),
                enabled = page.toolbar && page.destination.upload) { page.prepare(true) }
        }
        if (page.busy && page.review == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (page.idle) page.problem?.let { message -> ErrorNote(t(message)) }
        BoxWithConstraints(Modifier.fillMaxWidth().weight(1f)) {
            val landscape = maxWidth > maxHeight * 1.25f && maxWidth >= 520.dp
            if (landscape) {
                Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                    Picture(page, Modifier.weight(1f).fillMaxHeight())
                    Column(Modifier.width(120.dp).verticalScroll(rememberScrollState()).padding(6.dp),
                        horizontalAlignment = Alignment.CenterHorizontally) {
                        Row { Tools(page, true); Colors(page, true) }
                        Row { PrecisionButton(page); NoteButton(page) }
                    }
                }
            } else {
                Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                    Picture(page, Modifier.weight(1f).fillMaxWidth())
                    Tools(page, false)
                    Row(Modifier.fillMaxWidth().widthIn(max = 600.dp).padding(horizontal = 9.dp, vertical = 3.dp),
                        horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { Colors(page, false) }
                        PrecisionButton(page)
                        NoteButton(page)
                    }
                }
            }
        }
    }
    if (page.coordinates) Coordinates(page)
    if (page.editing) Sheet(t(R.string.markup_note), { page.editing = false }) {
        OutlinedTextField(draft.note, Modifier.fillMaxWidth().testTag("markup-note-field"),
            inputTransformation = InputTransformation.maxLengthReject(2048),
            lineLimits = TextFieldLineLimits.MultiLine(minHeightInLines = 3, maxHeightInLines = 8))
        Action(t(R.string.done), Modifier.testTag("markup-note-done"), G.Check) { page.editing = false }
    }
    if (page.deleting) Confirm(t(R.string.markup_discard), t(R.string.markup_discard_hint), t(R.string.remove),
        { page.deleting = false }, danger = true) { page.delete(fleet) }
    if (draft.checkCover) AlertDialog(onDismissRequest = {},
        confirmButton = { TextButton(onClick = { draft.checkCover = false }, modifier = Modifier.testTag("markup-check")) {
            Text(t(R.string.ok))
        } },
        title = { Text(t(R.string.markup_check)) }, text = { Text(t(R.string.markup_interrupted)) })
    PreviewDialogs(fleet, page)
}

@Composable
private fun PrecisionButton(page: MarkupPage) {
    Tool(G.Crosshair, t(R.string.markup_precision), Modifier.testTag("markup-coordinates"),
        enabled = page.toolbar && !page.draft.marks.full) { page.coordinates = true }
}

@Composable
private fun Coordinates(page: MarkupPage) {
    val draft = page.draft
    val size = draft.size
    val line = draft.tool != MarkTool.Pin
    var x by rememberSaveable { mutableStateOf((size.width / 2).toString()) }
    var y by rememberSaveable { mutableStateOf((size.height / 2).toString()) }
    var endX by rememberSaveable { mutableStateOf((size.width * 3 / 4).toString()) }
    var endY by rememberSaveable { mutableStateOf((size.height * 3 / 4).toString()) }

    fun position(value: String, extent: Int) = value.toIntOrNull()
        ?.takeIf { it in 0 until extent }?.let { it.toFloat() / extent }

    @Composable fun RowScope.Input(tag: String, value: String, limit: Int, change: (String) -> Unit) {
        Field(value, tag.last().uppercase(), Modifier.weight(1f).testTag("coordinate-$tag"),
            keyboard = KeyboardType.Number, invalid = value.isNotBlank() && position(value, limit) == null) {
            if (it.length <= 5 && it.all(Char::isDigit)) change(it)
        }
    }
    Sheet(t(R.string.markup_precision), { page.coordinates = false }) {
        val left = position(x, size.width)
        val top = position(y, size.height)
        val right = position(endX, size.width)
        val bottom = position(endY, size.height)
        CopyText(t(R.string.markup_origin, size.width - 1, size.height - 1))
        Section(if (line) t(R.string.markup_point) else t(R.string.markup_pin))
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Input("x", x, size.width) { x = it }
            Input("y", y, size.height) { y = it }
        }
        if (line) {
            Section(t(R.string.markup_destination))
            Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                Input("end-x", endX, size.width) { endX = it }
                Input("end-y", endY, size.height) { endY = it }
            }
        }
        val valid = left != null && top != null && (!line || right != null && bottom != null)
        Action(t(R.string.markup_draw), Modifier.testTag("markup-place"), draft.tool.nameAndIcon.second,
            enabled = valid && !draft.marks.full) {
            if (left != null && top != null) {
                draft.begin(left, top)
                if (line && right != null && bottom != null) draft.move(right, bottom)
                draft.finish()
            }
            page.coordinates = false
        }
    }
}

@Composable
private fun NoteButton(page: MarkupPage) {
    val present = page.draft.note.text.isNotBlank()
    Tool(G.SquarePen, t(if (present) R.string.markup_edit else R.string.markup_note), Modifier.testTag("markup-note"),
        active = present, enabled = page.toolbar) { page.editing = true }
}

@Composable
private fun Picture(page: MarkupPage, modifier: Modifier) {
    val draft = page.draft
    val source = draft.size
    val painter = remember(draft) { MarkPainter(draft.image) }
    val label = t(R.string.markup_image)
    val selected = t(draft.tool.nameAndIcon.first)
    val full = remember(draft, draft.revision) { draft.marks.full }
    val enabled = page.enabled && !full
    Column(modifier.background(ink.raised), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.fillMaxWidth().weight(1f).padding(7.dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.aspectRatio(source.ratio).testTag("markup-image")
                .semantics { contentDescription = label; role = Role.Image; stateDescription = selected }
                .onSizeChanged { draft.finish(interrupted = true) }
                .pointerInput(draft, enabled) {
                    if (!enabled) return@pointerInput
                    try {
                        awaitEachGesture {
                            val down = awaitFirstDown()
                            if (size.width <= 0 || size.height <= 0) return@awaitEachGesture
                            down.consume()
                            draft.begin(down.position.x / size.width, down.position.y / size.height)
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.singleOrNull { it.id == down.id }
                                if (change == null || change.isConsumed || event.changes.size != 1) {
                                    draft.finish(interrupted = true)
                                    break
                                }
                                draft.move(change.position.x / size.width, change.position.y / size.height)
                                change.consume()
                                if (!change.pressed) { draft.finish(); break }
                            }
                        }
                    } finally {
                        draft.finish(interrupted = true)
                    }
                }) {
                @Suppress("UNUSED_EXPRESSION")
                draft.strokes
                @Suppress("UNUSED_EXPRESSION")
                draft.revision
                drawIntoCanvas { target ->
                    val native = target.nativeCanvas
                    native.withScale(size.width / source.width, size.height / source.height) {
                        clipRect(0, 0, source.width, source.height)
                        painter.draw(native, draft.marks.committed, draft.marks.preview)
                    }
                }
            }
        }
        if (full) CopyText(t(R.string.markup_full), Modifier.padding(8.dp), color = ink.warning)
        else if (draft.tool == MarkTool.Cover) CopyText(t(R.string.markup_hidden), Modifier.padding(8.dp))
    }
}

@Composable
private fun Tools(page: MarkupPage, vertical: Boolean) {
    val draft = page.draft
    val items: @Composable () -> Unit = {
        for (tool in MarkTool.entries) {
            val (name, icon) = tool.nameAndIcon
            val label = t(name)
            val chosen = draft.tool == tool
            Column(Modifier.clip(RoundedCornerShape(14.dp)).background(if (chosen) ink.tint.copy(alpha = .16f) else Color.Transparent)
                .selectable(chosen, page.toolbar, Role.RadioButton) { draft.tool = tool }
                .testTag("markup-${tool.name.lowercase()}").semantics { contentDescription = label }
                .sizeIn(minWidth = 48.dp, minHeight = 48.dp).padding(9.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Glyph(icon, tint = if (chosen) ink.tint else ink.muted)
            }
        }
    }
    if (vertical) Column(Modifier.selectableGroup(), content = { items() })
    else Row(Modifier.selectableGroup().padding(top = 5.dp).horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp)) { items() }
}

@Composable
private fun Colors(page: MarkupPage, vertical: Boolean) {
    val draft = page.draft
    val label = t(R.string.markup_color)
    val items: @Composable () -> Unit = {
        for (color in MarkColor.entries) {
            val name = t(color.description)
            val selected = draft.color == color
            Box(Modifier.size(48.dp).clip(CircleShape).testTag("markup-${color.name.lowercase()}")
                .selectable(selected, page.toolbar && draft.tool != MarkTool.Cover, Role.RadioButton) { draft.color = color }
                .semantics { contentDescription = "$label, $name" }, contentAlignment = Alignment.Center) {
                val ring = if (selected) Modifier.border(2.dp, ink.tint, CircleShape) else Modifier
                val fill = Color(color.argb).copy(alpha = if (draft.tool == MarkTool.Cover) .4f else 1f)
                Box(ring.padding(5.dp).size(25.dp).clip(CircleShape).background(fill).border(1.dp, ink.hairline, CircleShape))
            }
        }
    }
    if (vertical) Column(Modifier.selectableGroup(), content = { items() })
    else Row(Modifier.selectableGroup().horizontalScroll(rememberScrollState())) { items() }
}
