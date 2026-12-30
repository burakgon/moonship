package com.bgnresearch.moonship.kit

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.MakerMark
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.prefs
import com.bgnresearch.moonship.t

/** A tab as its chip shows it, whatever stands behind it: a Terminal, a chat, a file, a page.
 *
 * [id] is a number or a word, as a list's keys are. [icon] is a sign of its own, as a file has. [branch]: it is on a branch of its own,
 * whose sign stands before the name. [value] is what goes on there or what else is to be known ("Not saved"), which TalkBack says after
 * the name. */
internal data class TabChip<T : Any>(
    val id: T, val title: String, val status: Status = Status.Idle, val agent: AgentProgram? = null, val shell: Boolean = false,
    val icon: G? = null, val unsaved: Boolean = false, val value: String = "", val tag: String = "", val branch: Boolean = false,
)

/** What stands before a tab's name. */
internal enum class TabMark { Icon, Shell, State, Agent, None }

/** Its own sign first, then a Terminal's; how it goes comes before whose it is, which is told where there is nothing to tell. */
internal fun tabMark(tab: TabChip<*>): TabMark = when {
    tab.icon != null -> TabMark.Icon
    tab.shell -> TabMark.Shell
    tab.status != Status.Idle -> TabMark.State
    tab.agent != null -> TabMark.Agent
    else -> TabMark.None
}

/** A tab's sign, the same in the strip and at the head of its pane. The words beside it say what it means. */
@Composable
internal fun TabSign(tab: TabChip<*>, tint: Color = ink.muted, size: Dp = 14.dp) = when (tabMark(tab)) {
    TabMark.Icon -> Glyph(tab.icon!!, tint = tint, size = size)
    TabMark.Shell -> Glyph(G.SquareTerminal, tint = tint, size = size)
    TabMark.State -> StatusGlyph(tab.status, size = size, silent = true)
    TabMark.Agent -> MakerMark(tab.agent, size, tint)
    TabMark.None -> Unit
}

/** How far a strip has to move until the piece from [start], [size] wide, stands in the middle of what is seen of it. */
internal fun toMiddle(start: Int, size: Int, from: Int, to: Int): Float = start + size / 2f - (from + to) / 2f

/** How wide one of [names] may be in a line that has [room] for them: as wide as it is, where all of them fit. Where they do not, the longest
 * give way first, and no more than it takes for every tab to stay in sight. Only a line that would scroll even so holds each to [least]. */
internal fun nameRoom(names: List<Int>, room: Int, least: Int): Int {
    var left = room
    for ((at, name) in names.sorted().withIndex()) {
        val each = left / (names.size - at)
        if (name > each) return maxOf(each, least)
        left -= name
    }
    return Constraints.Infinity
}

/** The tabs in one slim line: each its sign and its name, the open one on a plane of its own and brought to the middle. The line
 * scrolls, and fades out at an end that has more. A long press offers what the tab's own menu has, on every tab and not only on
 * the open one. [edge] is free before the first and after the last, for a line that goes from one side of the window to the other. */
@Composable
internal fun <T : Any> TabChips(tabs: List<TabChip<T>>, open: T?, choose: (T) -> Unit, modifier: Modifier = Modifier, tag: String = "", edge: Dp = 0.dp,
    menu: (MenuRows.(T) -> Unit)? = null) = BoxWithConstraints(modifier.fillMaxWidth()) {
    val width = constraints.maxWidth
    val state = rememberLazyListState()
    val still = prefs.reduceMotion
    var stood by remember { mutableStateOf<Any?>(null) }
    LaunchedEffect(open, width, tabs.map { it.id }) {
        val at = tabs.indexOfFirst { it.id == open }
        if (at < 0) return@LaunchedEffect
        // It glides only from one tab to another; a strip that comes, or gets another width, has the open tab in its middle at once.
        state.bringToMiddle(at, still || stood == null || stood == open)
        stood = open
        // While it is open its name can change, or it gets the dot of what is not saved: grown, it would stand half under the edge. One
        // that a finger has moved out of sight stays there.
        var size = state.placed(at)?.size
        snapshotFlow { state.placed(at)?.size }.collect { now ->
            if (now == null || now == size) return@collect
            size = now
            state.bringToMiddle(at, still)
        }
    }
    val before by animateFloatAsState(if (state.canScrollBackward) 0f else 1f, if (still) snap() else tween(150), label = "before")
    val after by animateFloatAsState(if (state.canScrollForward) 0f else 1f, if (still) snap() else tween(150), label = "after")
    // Each as wide as it is while its tab is open: a name is not cut because another tab was chosen.
    val measurer = rememberTextMeasurer()
    val names = remember(measurer, tabs.map { it.title }) { tabs.map { measurer.measure(it.title, NAME, softWrap = false, maxLines = 1).size.width } }
    val sign = SIGN.grown()
    val fork = FORK.grown()
    val most = with(LocalDensity.current) {
        val room = width - edge.roundToPx() * 2 - BETWEEN.roundToPx() * (tabs.size - 1) - tabs.sumOf { besideName(it, sign, fork) }
        // In a line that scrolls the open tab leaves the beginning of the next in sight, with the sign of how that one goes: on a narrow screen
        // it would look like the only one.
        val least = minOf(160.dp * fontScale.coerceIn(1f, 1.5f), (width.toDp() - edge * 2 - NEXT - CHIP * 2 - APART - sign).coerceAtLeast(48.dp))
        nameRoom(names, room, least.roundToPx()).let { if (it == Constraints.Infinity) Dp.Infinity else it.toDp() }
    }
    LazyRow(Modifier.fillMaxWidth().tagged(tag).selectableGroup().fades(20.dp, vertical = false, { before }, { after }),
        state, PaddingValues(horizontal = edge), horizontalArrangement = Arrangement.spacedBy(BETWEEN), verticalAlignment = Alignment.CenterVertically) {
        items(tabs, key = { it.id }) { tab -> Chip(tab, tab.id == open, most, menu?.let { rows -> { rows(tab.id) } }) { choose(tab.id) } }
    }
}

/** The name of the open tab. */
private val NAME = Type.second.copy(fontWeight = FontWeight.SemiBold)
/** On both sides of a chip's words. */
private val CHIP = 12.dp
private val SIGN = 14.dp
/** A branch's. */
private val FORK = 12.dp
/** Unsaved words. */
private val DOT = 7.dp
/** Between a chip's sign, its name and its dot. */
private val APART = 6.dp
/** Between two chips. */
private val BETWEEN = 2.dp
/** What the open tab leaves of a line that scrolls to those on both sides of it. */
private val NEXT = 72.dp

/** What [tab]'s chip is wide without its name. */
private fun Density.besideName(tab: TabChip<*>, sign: Dp, fork: Dp): Int = CHIP.roundToPx() * 2 +
    (if (tabMark(tab) == TabMark.None) 0 else sign.roundToPx() + APART.roundToPx()) + (if (tab.branch) fork.roundToPx() + APART.roundToPx() else 0) +
    (if (tab.unsaved) DOT.roundToPx() + APART.roundToPx() else 0)

private fun LazyListState.placed(at: Int) = layoutInfo.visibleItemsInfo.firstOrNull { it.index == at }

private suspend fun LazyListState.bringToMiddle(at: Int, still: Boolean) {
    if (placed(at) == null) if (still) scrollToItem(at) else animateScrollToItem(at)
    val chip = placed(at) ?: return
    val by = toMiddle(chip.offset, chip.size, layoutInfo.viewportStartOffset, layoutInfo.viewportEndOffset)
    if (still) scrollBy(by) else animateScrollBy(by, tween(260))
}

@Composable
private fun Chip(tab: TabChip<*>, on: Boolean, most: Dp, menu: (MenuRows.() -> Unit)?, choose: () -> Unit) {
    var asked by remember { mutableStateOf(false) }
    val press = remember { MutableInteractionSource() }
    val tint = if (on) ink.text else ink.muted
    val state = if (tabMark(tab) == TabMark.State) t(tab.status.words) else ""
    Box(Modifier.heightIn(min = Measure.target).combinedClickable(press, indication = null,
        onLongClickLabel = if (menu == null) null else t(R.string.kit_tab_menu), onLongClick = if (menu == null) null else ({ asked = true }), onClick = choose)
        .semantics {
            role = Role.Tab
            selected = on
        }.tagged(tab.tag), contentAlignment = Alignment.Center) {
        Row(Modifier.heightIn(min = Measure.line).clip(CircleShape).background(if (on) Plane.field else Color.Transparent)
            .indication(press, LocalIndication.current).padding(horizontal = CHIP),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(APART)) {
            TabSign(tab, tint, SIGN.grown())
            if (tab.branch) Glyph(G.GitBranch, tint = ink.muted, size = FORK.grown())
            Text(tab.title, Modifier.widthIn(max = most).semantics {
                contentDescription = listOf(tab.title, state, tab.value).filter(String::isNotEmpty).joinToString(", ")
            }, color = tint, style = if (on) NAME else NAME.copy(fontWeight = FontWeight.Medium), maxLines = 1,
                // A name that is cut keeps both its ends.
                overflow = TextOverflow.MiddleEllipsis)
            if (tab.unsaved) Spacer(Modifier.size(DOT).background(tint, CircleShape))
        }
        if (menu != null) MenuPopup(asked, { asked = false }, rows = menu)
    }
}
