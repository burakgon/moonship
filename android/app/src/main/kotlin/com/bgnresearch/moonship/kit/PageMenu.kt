package com.bgnresearch.moonship.kit

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.MenuDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtMost
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** The "…" of a page: everything it can do besides its one main action, each thing by its name. No icon stands beside it for the
 * same thing. [opening] runs before it opens, to let the keyboard go for example. */
@Composable
internal fun PageMenu(tag: String, modifier: Modifier = Modifier, name: String = t(R.string.more), icon: G = G.Ellipsis, opening: () -> Unit = {},
    rows: MenuRows.() -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        HeadControl(icon, name, tag = tag) {
            opening()
            open = true
        }
        MenuPopup(open, { open = false }, rows = rows)
    }
}

/** A menu at what it is about: put it into the same box as that control or row. A press on a row puts the menu away and then does
 * what the row says; the menu still holds the window's focus at that moment. */
@Composable
internal fun MenuPopup(open: Boolean, dismiss: () -> Unit, modifier: Modifier = Modifier, rows: MenuRows.() -> Unit) {
    DropdownMenuPopup(open, dismiss, modifier) {
        val resources = LocalResources.current
        // Lives as long as the menu is up: the next one begins at its first rows again.
        var way by remember { mutableStateOf(emptyList<String>()) }
        val (opened, page) = MenuRows { key, values -> resources.getString(key, *values) }.apply(rows).at(way)
        val window = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.let { it.width.toDp() to it.height.toDp() } }
        val groups = page.groups
        val shown = groups.size + if (opened != null) 1 else 0
        // Wide enough for three words beside each other, and no wider than a phone's window at the largest text.
        val widest = (MENU * LocalDensity.current.fontScale.coerceIn(1f, 1.25f)).coerceAtMost(window.first - Measure.margin * 2)
        Column(Modifier.heightIn(max = window.second - Measure.target).widthIn(if (groups.any(MenuGroup::beside)) widest else 200.dp, widest)
            .width(IntrinsicSize.Max).scrolls(),
            verticalArrangement = Arrangement.spacedBy(MenuDefaults.GroupSpacing)) {
            if (opened != null) Plate(0, shown) {
                Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).clip(MenuDefaults.standaloneItemShape)
                    .clickable(onClickLabel = t(R.string.back), role = Role.Button) { way = way.dropLast(1) }.tagged("menu-back")
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Glyph(G.ChevronLeft, tint = ink.muted, size = 20.dp.grown())
                    NameText(opened.words, style = Type.heading)
                }
            }
            groups.forEachIndexed { index, group ->
                Plate(index + shown - groups.size, shown) {
                    if (group.heading != null) NameText(group.heading, Modifier.padding(horizontal = 12.dp).padding(top = 8.dp, bottom = 4.dp).semantics { heading() },
                        color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Bold))
                    fun press(row: MenuRow) {
                        // On its way out it is still seen for a moment, and takes no second press.
                        if (!open) return
                        if (row.opens != null) way = way + row.key
                        else {
                            dismiss()
                            row.run()
                        }
                    }
                    if (group.beside && fits(group.rows, widest)) Row(Modifier.fillMaxWidth()) {
                        for (row in group.rows) Beside(row, Modifier.weight(1f)) { press(row) }
                    } else {
                        // Where one row has a sign, the words of all of them stand behind that column.
                        val signs = group.rows.any { it.icon != null || it.mark != null || it.chosen != null }
                        group.rows.forEachIndexed { at, row -> Under(row, signs, MenuDefaults.itemShape(at, group.rows.size).shape) { press(row) } }
                    }
                }
            }
        }
    }
}

/** From one side of a menu to the other, where it holds a trio. */
private val MENU = 272.dp

@Composable
private fun Plate(index: Int, count: Int, content: @Composable ColumnScope.() -> Unit) =
    DropdownMenuGroup(MenuDefaults.groupShape(index, count), containerColor = ink.menu, tonalElevation = 0.dp,
        border = BorderStroke(1.dp, ink.text.copy(alpha = if (ink.dark) .14f else .08f)), contentPadding = PaddingValues(4.dp), content = content)

/** Whether the words of [rows] have room side by side, none of them broken inside. */
@Composable
private fun fits(rows: List<MenuRow>, width: Dp): Boolean {
    val measurer = rememberTextMeasurer()
    val room = with(LocalDensity.current) { ((width - 8.dp) / rows.size.coerceAtLeast(1) - 8.dp).toPx() }
    return rows.all { row -> row.words.split(' ').all { measurer.measure(it, Type.small).size.width <= room } }
}

@Composable
private fun Beside(row: MenuRow, modifier: Modifier, press: () -> Unit) {
    val tint = if (row.danger) ink.danger else ink.text
    Column(modifier.heightIn(min = 60.dp).clip(MenuDefaults.standaloneItemShape).clickable(row.enabled, role = Role.Button, onClick = press).tagged(row.tag)
        .alpha(if (row.enabled) 1f else .4f).padding(horizontal = 4.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (row.mark != null) row.mark.invoke() else if (row.icon != null) Glyph(row.icon, tint = tint, size = 20.dp)
        NameText(row.words, color = tint, style = Type.small.copy(fontWeight = FontWeight.Medium), align = TextAlign.Center)
        if (row.note != null) NameText(row.note, color = ink.muted, style = Type.small, align = TextAlign.Center)
    }
}

@Composable
private fun Under(row: MenuRow, signs: Boolean, shape: Shape, press: () -> Unit) {
    val tint = if (row.danger) ink.danger else ink.text
    val pressed = if (row.chosen == null) Modifier.clickable(row.enabled, role = Role.Button, onClick = press)
        else Modifier.selectable(row.chosen, row.enabled, Role.RadioButton, onClick = press)
    Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).clip(shape).then(pressed).tagged(row.tag).alpha(if (row.enabled) 1f else .4f)
        .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        val own = row.icon != null || row.mark != null
        if (signs) Box(Modifier.size(20.dp.grown()), contentAlignment = Alignment.Center) {
            when {
                row.mark != null -> row.mark.invoke()
                row.icon != null -> Glyph(row.icon, tint = if (row.danger) ink.danger else ink.muted, size = 20.dp.grown())
                row.chosen == true -> Glyph(G.Check, tint = Brand.word, size = 20.dp.grown())
            }
        }
        Column(Modifier.weight(1f)) {
            NameText(row.words, color = tint)
            if (row.note != null) NameText(row.note, color = ink.muted, style = Type.second)
        }
        if (own && row.chosen == true) Glyph(G.Check, tint = Brand.word, size = 20.dp.grown())
        if (row.opens != null) Glyph(G.ChevronRight, tint = ink.muted, size = 18.dp.grown())
    }
}
