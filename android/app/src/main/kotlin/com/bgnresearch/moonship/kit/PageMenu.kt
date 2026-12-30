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
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.DropdownMenuPopupPositionProvider
import androidx.compose.material3.MenuAnchorPosition
import androidx.compose.material3.MenuDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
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
        MenuPopup(open, { open = false }, head = true, rows = rows)
    }
}

/** So many menus are open. Each stands at what it is about: nothing comes by itself that would move that meanwhile. */
internal var openMenus by mutableIntStateOf(0)
    private set

/** A menu at what it is about: put it into the same box as that control or row. A press on a row puts the menu away and then does
 * what the row says; the menu still holds the window's focus at that moment. It stands where it has room; the one of a page's [head]
 * stands under it whatever its length, and what has no room down to the system's bar or the keyboard scrolls. */
@Composable
internal fun MenuPopup(open: Boolean, dismiss: () -> Unit, modifier: Modifier = Modifier, head: Boolean = false, rows: MenuRows.() -> Unit) {
    if (open) DisposableEffect(Unit) {
        openMenus++
        onDispose { openMenus-- }
    }
    val whole = LocalWindowInfo.current
    val taken = WindowInsets.navigationBars.union(WindowInsets.ime)
    val edge = with(LocalDensity.current) { Measure.gap.roundToPx() }
    var under by remember { mutableIntStateOf(0) }
    if (head) Spacer(Modifier.onGloballyPositioned { under = it.parentLayoutCoordinates?.boundsInWindow()?.bottom?.toInt() ?: 0 })
    DropdownMenuPopup(open, dismiss, modifier, if (head) remember(whole, edge) { UnderHead({ whole.containerSize.width }, edge) }
        else MenuDefaults.rememberDropdownMenuPopupPositionProvider(MenuAnchorPosition.Below)) {
        val resources = LocalResources.current
        // Lives as long as the menu is up: the next one begins at its first rows again.
        var way by remember { mutableStateOf(emptyList<String>()) }
        val (opened, page) = MenuRows { key, values -> resources.getString(key, *values) }.apply(rows).at(way)
        val window = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.let { it.width.toDp() to it.height.toDp() } }
        val groups = page.groups
        val shown = groups.size + if (opened != null) 1 else 0
        // Wide enough for three words beside each other, and no wider than a phone's window at the largest text.
        val widest = (MENU * LocalDensity.current.fontScale.coerceIn(1f, 1.25f)).coerceAtMost(window.first - Measure.margin * 2)
        Column(Modifier.heightIn(max = window.second - Measure.target)
            .then(if (head) Modifier.noHigher { whole.containerSize.height - under - taken.getBottom(this) - edge } else Modifier)
            .widthIn(if (groups.any(MenuGroup::beside)) widest else 200.dp, widest)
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
                    if (group.heading != null) Row(Modifier.padding(horizontal = 12.dp).padding(top = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (group.sign != null) Glyph(group.sign, tint = ink.muted, size = 14.dp.grown())
                        NameText(group.heading, if (group.quiet) Modifier else Modifier.semantics { heading() },
                            color = ink.muted, style = if (group.quiet) Type.second else Type.second.copy(fontWeight = FontWeight.Bold))
                    }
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

/** Under what opened it, from its start or else up to its end, and never at the window's [edge]. The library counts a target's height as
 * taken at both ends of the window and puts a menu that is higher than the rest to the top: over its own button, so that a second tap
 * meets a row, and elsewhere again once a row was opened that has fewer. Beside a camera it also takes the window as narrower than it is. */
private class UnderHead(private val window: () -> Int, private val edge: Int) : DropdownMenuPopupPositionProvider {
    override var transformOrigin by mutableStateOf(TransformOrigin(0f, 0f))
        private set

    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val width = popupContentSize.width
        val last = (window() - edge - width).coerceAtLeast(edge)
        val sides = listOf(anchorBounds.left, anchorBounds.right - width).let { if (layoutDirection == LayoutDirection.Ltr) it else it.reversed() }
        val left = sides.firstOrNull { it in edge..last } ?: sides.last().coerceIn(edge, last)
        transformOrigin = TransformOrigin(if (left < anchorBounds.left) 1f else 0f, 0f)
        return IntOffset(left, anchorBounds.bottom)
    }
}

/** No higher than [most] says while it is measured, and never less than two rows. */
private fun Modifier.noHigher(most: Density.() -> Int) = layout { content, limits ->
    val high = minOf(limits.maxHeight, most().coerceAtLeast((Measure.target * 2).roundToPx()))
    val placed = content.measure(limits.copy(minHeight = minOf(limits.minHeight, high), maxHeight = high))
    layout(placed.width, placed.height) { placed.place(0, 0) }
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
    Column(modifier.heightIn(min = 60.dp).clip(MenuDefaults.standaloneItemShape).firstForKeys(row).clickable(row.enabled, role = Role.Button, onClick = press)
        .tagged(row.tag).alpha(if (row.enabled) 1f else .4f).padding(horizontal = 4.dp, vertical = 8.dp),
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
    Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).clip(shape).firstForKeys(row).then(pressed).tagged(row.tag)
        .alpha(if (row.enabled) 1f else .4f).padding(horizontal = 12.dp, vertical = 6.dp),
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

/** The [first] of a menu's rows has a keyboard's focus as it comes up. Under a finger none has, and none is drawn differently for it. */
@Composable
private fun Modifier.firstForKeys(row: MenuRow): Modifier {
    if (!row.first) return this
    val focus = remember { FocusRequester() }
    val input = LocalInputModeManager.current
    LaunchedEffect(focus) { if (input.inputMode == InputMode.Keyboard) focus.requestFocus() }
    return focusRequester(focus)
}
