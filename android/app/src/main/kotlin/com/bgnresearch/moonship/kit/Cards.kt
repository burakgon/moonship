package com.bgnresearch.moonship.kit

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink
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
 * of the list's own, so of a long card only as much is drawn as is seen. Without a title the card keeps [apart] from what is over it. */
internal fun LazyListScope.card(key: String, @StringRes title: Int? = null, apart: Dp = 16.dp, under: (@Composable ColumnScope.() -> Unit)? = null, rows: CardRows.() -> Unit) {
    val held = CardRows().apply(rows).all
    if (held.isEmpty()) return
    item("$key/over", "card-over") {
        if (title == null) Spacer(Modifier.height(apart))
        else SectionTitle(t(title), Modifier.inPage().padding(top = 8.dp, bottom = 2.dp).padding(horizontal = Measure.inset))
    }
    held.forEachIndexed { at, row -> item("$key/${row.key}", "card-row") { Piece(row, first = at == 0, last = at == held.lastIndex) } }
    if (under != null) item("$key/under", "card-under") {
        Column(Modifier.inPage().padding(horizontal = Measure.margin + Measure.inset).padding(top = Measure.gap), Arrangement.spacedBy(6.dp), content = under)
    }
}

@Composable
private fun Piece(row: CardRows.Held, first: Boolean, last: Boolean) {
    val over = if (first) Measure.corner else 0.dp
    val below = if (last) Measure.corner else 0.dp
    val line = Plane.line
    Box(Modifier.inPage().padding(horizontal = Measure.margin).clip(RoundedCornerShape(over, over, below, below)).background(Plane.raised)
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
internal fun CardPress(words: String, tag: String = "", onClick: () -> Unit) =
    Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).clickable(role = Role.Button, onClick = onClick).tagged(tag).padding(horizontal = Measure.inset, vertical = 12.dp),
        contentAlignment = Alignment.CenterStart) { NameText(words, color = Brand.word, style = Type.body) }

/** What is said under a card, or in one. */
@Composable
internal fun CardNote(words: String, modifier: Modifier = Modifier, tint: Color = ink.muted) = NameText(words, modifier, tint, Type.second)
