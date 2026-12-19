package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.window.layout.FoldingFeature

/** Whether a wide screen has room for the panel beside the card. */
internal val LocalPanelRoom = androidx.compose.runtime.compositionLocalOf { false }

/** Width from which the list stays at the left of the workspace: width decides, not the device (a folding phone held
 * wide, a tablet); one column below, and one where the window is too low for a list (a phone on its side). */
internal val WIDE = 700.dp

/** Room beside the list from which a third column stands at the right of the work (0.31): the inner screen of a folding phone. */
internal val PANEL_ROOM = 600.dp

/** Whether a window of [width] by [height] has the list at the left of the workspace, [height] taken without the
 * keyboard: its coming up never changes the columns. A change there would let the Terminal that holds the focus go
 * while the window is measured, and Android hands the focus on with Compose searching for it in that pass, which
 * throws and leaves a tree that can no longer be let go (an open folding phone, its keyboard up over a Terminal). */
internal fun twoColumns(width: Dp, height: Dp): Boolean = width >= WIDE && height >= 500.dp

/** A window lower than this gives its height to the work: one line at the top, a thinner key bar, a composer of one
 * row (a folding phone's cover, a phone on its side). The keyboard does not change it. */
@Composable
internal fun shortWindow(): Boolean = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 720

/** The keyboard up in a window that leaves under 300 dp above it (a phone on its side): the conversation and the field have
 * what little room there is, and what stands over the field (the strip, the plan's line, the waiting messages) waits under
 * the keyboard until it goes down. An approval or a question stays. */
@Composable
internal fun crowdedWhileWriting(): Boolean {
    val density = androidx.compose.ui.platform.LocalDensity.current
    val ime = androidx.compose.foundation.layout.WindowInsets.ime.getBottom(density)
    if (ime <= 0) return false
    val height = androidx.compose.ui.platform.LocalWindowInfo.current.containerSize.height
    return with(density) { (height - ime).toDp() } < 300.dp
}

/** The phone's list, or a wide screen: the list at the left, the tabs and
 * terminal in one card, and Changes | Files at the right, which can be put
 * away. An open foldable in book posture keeps its halves apart at the hinge. */
@Composable
internal fun Window(fleet: Fleet, host: Computer?) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // A phone held sideways stays a phone: too low for the list beside a terminal. The height is the window's
        // without the keyboard, which the safe area around this takes away while it is up.
        val density = LocalDensity.current
        val keyboard = with(density) {
            (WindowInsets.safeDrawing.getBottom(this) - WindowInsets.systemBars.union(WindowInsets.displayCutout).getBottom(this))
                .coerceAtLeast(0).toDp()
        }
        if (!twoColumns(maxWidth, maxHeight + keyboard) || fleet.saved.isEmpty()) {
            SideEffect { fleet.besideRoom = false }
            key(host) { if (host == null) Home(fleet) else Workspace(fleet, host) }
            return@BoxWithConstraints
        }
        val hinge = LocalFold.current?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL && it.isSeparating }?.bounds
        val list = hinge?.let { with(density) { it.left.toDp() } } ?: if (maxWidth >= 1100.dp) 320.dp else 296.dp
        val gap = hinge?.let { with(density) { it.width().toDp() } } ?: 0.dp
        val room = maxWidth - list - gap
        // 0.31: no card in the middle. New Workspace and a task's form stand beside the work, in the third column; with no
        // workspace open, in the work's place.
        val form = fleet.panel?.takeIf { it is TaskForm || it is StartForm }
        val beside = host == null || room >= PANEL_ROOM
        SideEffect { fleet.besideRoom = beside }
        Row(Modifier.fillMaxSize().background(ink.base).testTag("wide")) {
            Box(Modifier.width(list).fillMaxHeight()) { Home(fleet, compact = true) }
            Spacer(Modifier.width(gap))
            val card = Modifier.fillMaxSize().clip(RoundedCornerShape(12.dp))
                .background(Color(ink.terminal.background or 0xff000000.toInt())).border(1.dp, ink.hairline, RoundedCornerShape(12.dp))
            Box(Modifier.weight(1f).fillMaxHeight().padding(top = 8.dp, bottom = 8.dp, end = 8.dp, start = if (hinge != null) 8.dp else 0.dp)) {
                if (host == null && form != null && beside) Box(card.background(ink.sheet)) { FormBeside(fleet, form) }
                else if (host != null) Box(card) {
                    androidx.compose.runtime.CompositionLocalProvider(LocalPanelRoom provides (room >= PANEL_ROOM)) {
                        key(host) { Workspace(fleet, host, back = false) }
                    }
                }
                else Box(card, contentAlignment = Alignment.Center) {
                    Text(t(R.string.wide_choose), color = ink.quiet, fontSize = 15.sp)
                }
            }
            // 0.31: the third column (Changes, the pull request, About) from an open folding phone's inner screen on; the work
            // keeps what is left, the column a third of it at most.
            val column = Modifier.width(if (room >= 900.dp) 380.dp else 300.dp).fillMaxHeight()
            if (host != null && form != null && room >= PANEL_ROOM) Box(column.padding(top = 8.dp, bottom = 8.dp, end = 8.dp).clip(RoundedCornerShape(12.dp))
                .background(ink.sheet).border(1.dp, ink.hairline, RoundedCornerShape(12.dp))) { FormBeside(fleet, form) }
            else if (host != null && fleet.panelOpen && room >= PANEL_ROOM) SidePanel(fleet, host, column)
        }
    }
}

/** New Workspace or a task's form beside the work, as a column of its own (0.31). */
@Composable
private fun FormBeside(fleet: Fleet, form: Panel) {
    when (form) {
        is TaskForm -> TaskColumn(fleet, form)
        is StartForm -> StartColumn(fleet, form)
        else -> Unit
    }
}
