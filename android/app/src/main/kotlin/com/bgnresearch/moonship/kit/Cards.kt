package com.bgnresearch.moonship.kit

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.group
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.prefs
import com.bgnresearch.moonship.rule
import com.bgnresearch.moonship.t

/** What a card holds, row by row. */
internal class CardRows {
    internal class Held(val key: String, val inset: Dp, val content: @Composable () -> Unit)
    internal val all = mutableListOf<Held>()

    /** A row that is drawn by itself. [inset]: where its words begin, and with them the line under it. */
    fun row(key: String, inset: Dp = Measure.inset, content: @Composable () -> Unit) {
        all += Held(key, inset, content)
    }

    /** What something is called, and what it is. */
    fun fact(key: String, @StringRes name: Int, value: String) = row(key) { Fact(t(name), value) }
    fun fact(key: String, @StringRes name: Int, @StringRes value: Int) = row(key) { Fact(t(name), t(value)) }
}

/** A card of a page that scrolls: its [title] over it, its rows on one plane with a line between each two, and [under] it what is said of all of them. Each row is one
 * of the list's own, so of a long card only as much is drawn as is seen. Without a title the card keeps [apart] from what is over it. [moves]: its rows change places
 * while they are seen, and go there. */
internal fun LazyListScope.card(key: String, @StringRes title: Int? = null, apart: Dp = 16.dp, under: (@Composable ColumnScope.() -> Unit)? = null, moves: Boolean = false,
    rows: CardRows.() -> Unit) {
    val held = CardRows().apply(rows).all
    if (held.isEmpty()) return
    item("$key/over", "card-over") {
        if (title == null) Spacer(Modifier.height(apart))
        else SectionTitle(t(title), Modifier.inPage().padding(top = 8.dp, bottom = 2.dp).padding(horizontal = Measure.inset))
    }
    held.forEachIndexed { at, row ->
        item("$key/${row.key}", "card-row") {
            Box(if (moves && !prefs.reduceMotion) Modifier.animateItem() else Modifier) { Piece(row, first = at == 0, last = at == held.lastIndex) }
        }
    }
    if (under != null) item("$key/under", "card-under") { Under(under) }
}

/** A card of a form in a sheet. All of it is there at once, for what is typed in it keeps the keyboard also where it is scrolled out of sight. A sheet has a ground of
 * its own, and the card is a step above that instead of the plane of a page. In a sheet that keeps its [side]s free itself it takes none of them. */
@Composable
internal fun SheetCard(@StringRes title: Int? = null, apart: Dp = 16.dp, side: Dp = Measure.margin, under: (@Composable ColumnScope.() -> Unit)? = null, rows: CardRows.() -> Unit) {
    val held = CardRows().apply(rows).all
    Column {
        if (title == null) Spacer(Modifier.height(apart))
        else SectionTitle(t(title), Modifier.inPage().padding(top = 8.dp, bottom = 2.dp).padding(horizontal = Measure.inset))
        held.forEachIndexed { at, row -> key(row.key) { Piece(row, first = at == 0, last = at == held.lastIndex, ink.group, ink.rule, side) } }
        if (under != null) Under(under, side)
    }
}

@Composable
private fun Under(notes: @Composable ColumnScope.() -> Unit, side: Dp = Measure.margin) =
    Column(Modifier.inPage().padding(horizontal = side + Measure.inset).padding(top = Measure.gap), Arrangement.spacedBy(6.dp), content = notes)

@Composable
private fun Piece(row: CardRows.Held, first: Boolean, last: Boolean, ground: Color = Plane.raised, line: Color = Plane.line, side: Dp = Measure.margin) {
    val over = if (first) Measure.corner else 0.dp
    val below = if (last) Measure.corner else 0.dp
    Box(Modifier.inPage().padding(horizontal = side).clip(RoundedCornerShape(over, over, below, below)).background(ground)
        .then(if (last) Modifier else Modifier.drawWithContent {
            drawContent()
            val thick = .75.dp.toPx()
            val y = size.height - thick / 2
            drawLine(line, Offset(row.inset.toPx(), y), Offset(size.width - Measure.inset.toPx(), y), thick)
        })
        .heightIn(min = Measure.target), contentAlignment = Alignment.CenterStart) { row.content() }
}

/** As wide as a page of rows is at most, in the middle of a wider one. */
internal fun Modifier.inPage(): Modifier = fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).widthIn(max = Measure.page).fillMaxWidth()

/** What something is called and what it is, side by side, or under each other where they have no room so. What it is can be selected and copied: it is drawn as
 * it is, with none of the places to break a [NameText] has in it, for those would go along. */
@Composable
internal fun Fact(name: String, value: String, modifier: Modifier = Modifier) =
    WordsAndEnd(Type.body, modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(horizontal = Measure.inset, vertical = 12.dp), gap = 16.dp,
        end = { SelectionContainer { Text(value, color = ink.muted, style = Type.body) } }) { NameText(name, style = Type.body) }

/** A row that is on or off. The whole of it takes the press. */
@Composable
internal fun SwitchRow(name: String, on: Boolean, modifier: Modifier = Modifier, tag: String = "", enabled: Boolean = true, change: (Boolean) -> Unit) =
    WordsAndEnd(Type.body, modifier.fillMaxWidth().toggleable(on, enabled, Role.Switch, onValueChange = change).tagged(tag).padding(horizontal = Measure.inset, vertical = 8.dp),
        gap = 16.dp, end = { OnOff(on, enabled = enabled) }) { NameText(name, style = Type.body) }

/** A switch, green while it is on. One that takes the press itself has a [name], which TalkBack says; without a [change] it only shows how the row round it stands. */
@Composable
internal fun OnOff(on: Boolean, modifier: Modifier = Modifier, name: String = "", tag: String = "", enabled: Boolean = true, change: ((Boolean) -> Unit)? = null) {
    val green = ink.good
    val off = Plane.line
    val thumb = Color.White
    val none = Color.Transparent
    Switch(on, change, modifier.tagged(tag).then(if (name.isEmpty()) Modifier else Modifier.semantics { contentDescription = name }), enabled = enabled,
        colors = SwitchDefaults.colors(checkedThumbColor = thumb, checkedTrackColor = green, checkedBorderColor = none,
            uncheckedThumbColor = thumb, uncheckedTrackColor = off, uncheckedBorderColor = none,
            // How it stands is to be read also where it cannot be pressed.
            disabledCheckedThumbColor = thumb.copy(alpha = .8f), disabledCheckedTrackColor = green.copy(alpha = .5f), disabledCheckedBorderColor = none,
            disabledUncheckedThumbColor = thumb.copy(alpha = .6f), disabledUncheckedTrackColor = off.copy(alpha = .7f), disabledUncheckedBorderColor = none))
}

/** What a card offers besides its rows, as its last one: "Show All". */
@Composable
internal fun CardPress(words: String, tag: String = "", tint: Color = Brand.word, onClick: () -> Unit) =
    Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).clickable(role = Role.Button, onClick = onClick).tagged(tag).padding(horizontal = Measure.inset, vertical = 12.dp),
        contentAlignment = Alignment.CenterStart) { NameText(words, color = tint, style = Type.body) }

/** A row whose value is one of several, which a press opens in a menu at its end. */
@Composable
internal fun ChoiceRow(name: String, value: String, tag: String = "", enabled: Boolean = true, choices: MenuGroup.() -> Unit) =
    ChoicesRow(name, value, tag, enabled) { group(rows = choices) }

/** The same where what can be chosen stands in groups. */
@Composable
internal fun ChoicesRow(name: String, value: String, tag: String = "", enabled: Boolean = true, choices: MenuRows.() -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        PressRow(name, tag, enabled, Role.DropdownList, { open = true }) { Value(value, G.ChevronsUpDown, enabled) }
        Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
            Box(Modifier.fillMaxHeight().padding(end = Measure.inset)) { MenuPopup(open, { open = false }, rows = choices) }
        }
    }
}

/** A row whose value is chosen on a page of its own. */
@Composable
internal fun PageRow(name: String, value: String, tag: String = "", enabled: Boolean = true, open: () -> Unit) =
    PressRow(name, tag, enabled, Role.Button, open) { Value(value, G.ChevronRight, enabled) }

/** A row whose value is set in a question of its own: a day, a time of day. */
@Composable
internal fun AskRow(name: String, value: String, tag: String = "", enabled: Boolean = true, ask: () -> Unit) = PressRow(name, tag, enabled, Role.Button, ask, 6.dp) {
    Text(value, Modifier.clip(CircleShape).background(ink.group).padding(horizontal = 12.dp, vertical = 6.dp), color = if (enabled) ink.text else ink.muted, style = Type.body)
}

@Composable
private fun PressRow(name: String, tag: String, enabled: Boolean, role: Role, press: () -> Unit, around: Dp = 12.dp, end: @Composable () -> Unit) {
    val focus = LocalFocusManager.current
    // The keyboard goes, and stays away once what was opened is put away again.
    val whole = Modifier.fillMaxWidth().clickable(enabled, role = role) {
        focus.clearFocus()
        press()
    }
    WordsAndEnd(Type.body, whole.tagged(tag).padding(horizontal = Measure.inset, vertical = around), gap = 16.dp, end = end) { NameText(name, style = Type.body) }
}

@Composable
private fun Value(words: String, sign: G, enabled: Boolean) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    NameText(words, Modifier.weight(1f, fill = false), if (enabled) ink.text else ink.muted, Type.body)
    Glyph(sign, tint = ink.quiet, size = 16.dp.grown())
}

/** A row that is typed in: what it is called, and at the end of its line what is written, which goes under the name and over the whole width once it has no room there. It is
 * one line of text wherever it breaks. The [hint] is what holds where nothing is written. */
@Composable
internal fun FieldRow(name: String, field: TextFieldState, hint: String, tag: String = "", enabled: Boolean = true, code: Boolean = false, keyboard: KeyboardType = KeyboardType.Unspecified) {
    val focus = remember { FocusRequester() }
    val measurer = rememberTextMeasurer()
    val style = if (code && field.text.isNotEmpty()) Type.code else Type.body
    // A press beside what is written is meant for it too.
    val beside = Modifier.pointerInput(Unit) { detectTapGestures { focus.requestFocus() } }
    Layout({
        NameText(name, Modifier.clearAndSetSemantics {}, style = Type.body)
        BasicTextField(field, Modifier.keepsFocus(field, asks = false, focus).semantics { contentDescription = name }.tagged(tag), readOnly = !enabled,
            inputTransformation = ONE_LINE, textStyle = style.copy(color = if (enabled) ink.text else ink.muted), cursorBrush = SolidColor(Brand.blue),
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = keyboard, imeAction = ImeAction.Done),
            lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = 5), decorator = { written ->
                Box {
                    if (field.text.isEmpty()) Hint(hint)
                    written()
                }
            })
    }, beside.fillMaxWidth().padding(horizontal = Measure.inset, vertical = 12.dp)) { (label, value), space ->
        val loose = space.copy(minWidth = 0, minHeight = 0)
        val called = label.measure(loose)
        // In one line, with room for the caret behind it.
        val long = measurer.measure(field.text.toString().ifEmpty { hint }, style, softWrap = false, maxLines = 1).size.width + 4.dp.roundToPx()
        if (called.width + 16.dp.roundToPx() + long <= space.maxWidth) {
            // A field takes a width of its own for a few letters, unless it is told otherwise.
            val written = value.measure(loose.copy(maxWidth = long))
            val high = maxOf(called.height, written.height)
            layout(space.maxWidth, high) {
                called.placeRelative(0, (high - called.height) / 2)
                written.placeRelative(space.maxWidth - written.width, (high - written.height) / 2)
            }
        } else {
            val written = value.measure(loose)
            layout(space.maxWidth, called.height + written.height) {
                called.placeRelative(0, 0)
                written.placeRelative(0, called.height)
            }
        }
    }
}

/** A row that is all field, and has no name besides its [hint]: what a thing is called, what is said to somebody. It grows with what is written, within
 * [lines]. Without [breaks] it is one line of text wherever it breaks, and the keyboard's key goes to what is [next]. */
@Composable
internal fun WordsRow(field: TextFieldState, hint: String, tag: String = "", enabled: Boolean = true, lines: IntRange = 1..3, breaks: Boolean = false,
    focus: FocusRequester = remember { FocusRequester() }, next: (() -> Unit)? = null) =
    BasicTextField(field, Modifier.fillMaxWidth().keepsFocus(field, asks = false, focus).semantics { contentDescription = hint }.tagged(tag), readOnly = !enabled,
        inputTransformation = if (breaks) null else ONE_LINE, textStyle = Type.body.copy(color = if (enabled) ink.text else ink.muted), cursorBrush = SolidColor(Brand.blue),
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = if (next == null) ImeAction.Default else ImeAction.Next),
        onKeyboardAction = next?.let { go -> KeyboardActionHandler { go() } }, lineLimits = TextFieldLineLimits.MultiLine(lines.first, lines.last), decorator = { written ->
            Box(Modifier.padding(horizontal = Measure.inset, vertical = 12.dp)) {
                if (field.text.isEmpty()) Hint(hint)
                written()
            }
        })

/** What is pasted with breaks in it is one line all the same, and the return key writes none. */
internal val ONE_LINE = InputTransformation {
    if (asCharSequence().none { it == '\n' || it == '\r' }) return@InputTransformation
    if (length == originalText.length + 1) revertAllChanges()
    else for (at in length - 1 downTo 0) if (charAt(at) == '\n' || charAt(at) == '\r') replace(at, at + 1, " ")
}

/** What is said under a card, or in one. */
@Composable
internal fun CardNote(words: String, modifier: Modifier = Modifier, tint: Color = ink.muted) = NameText(words, modifier, tint, Type.second)
