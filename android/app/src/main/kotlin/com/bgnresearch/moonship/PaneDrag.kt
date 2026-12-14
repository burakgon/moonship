package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Side

internal enum class PaneArea { Title, Pane, Row, Computer }

internal class MoveArea(val kind: PaneArea, val host: Computer, val session: Session?) {
    var frame = Rect.Zero
    val handle get() = kind == PaneArea.Title || kind == PaneArea.Row
}

internal data class PaneHint(val area: MoveArea, val side: Side?)

/** Window-local hit testing keeps terminal and connection identities private.
 * The parent owns the gesture so a long list may recycle the source row. */
internal class PaneDrag(private val fleet: Fleet, private val owner: Panel?) {
    private val areas = mutableSetOf<MoveArea>()
    var move by mutableStateOf<PaneMove?>(null)
        private set
    var hint by mutableStateOf<PaneHint?>(null)
        private set
    var viewport by mutableStateOf(Rect.Zero)
    var point by mutableStateOf(Offset.Zero)
        private set

    fun register(area: MoveArea) { areas.add(area) }
    fun release(area: MoveArea) {
        areas.remove(area)
        if (hint?.area === area) hint = null
    }

    fun source(point: Offset): Session? = areas.firstOrNull { it.handle && it.frame.contains(point) }
        ?.session?.takeIf { it.host.profile.isBridge && it.host.sessions.size > 1 &&
            !it.host.overview && it.host.interactive && !it.closing }

    fun begin(session: Session, start: Offset): Boolean {
        if (source(start) !== session) return false
        val drag = PaneMove(session)
        if (!drag.allowed(fleet, owner)) return false
        move = drag
        update(start)
        return true
    }

    fun update(at: Offset = point) {
        val drag = move ?: return
        point = at
        val area = areas.firstOrNull {
            it.host === drag.host && it.kind != PaneArea.Title && it.frame.contains(at)
        }
        hint = when {
            area == null || !drag.allowed(fleet, owner) -> null
            area.kind == PaneArea.Computer -> if (drag.detachable) PaneHint(area, null) else null
            area.session == null || !drag.accepts(area.session) -> null
            area.kind == PaneArea.Row -> PaneHint(area, Side.Right)
            else -> area.frame.paneSide(at)?.let { PaneHint(area, it) }
        }
    }

    fun drop(at: Offset) {
        val drag = move ?: return
        val shown = hint
        update(at)
        val here = hint
        cancel()
        // A last-moment list reflow cannot redirect a reviewed drop.
        if (here != null && here == shown &&
            !drag.perform(fleet, owner, here.area.session, here.side)
        ) fleet.notice = R.string.pane_lost
    }

    fun cancel() {
        hint = null
        move = null
    }
}

@Composable
internal fun Modifier.paneArea(
    drag: PaneDrag, kind: PaneArea, computer: Computer, terminal: Session? = null,
): Modifier {
    val area = remember(drag, kind, computer, terminal) { MoveArea(kind, computer, terminal) }
    DisposableEffect(area) {
        drag.register(area)
        onDispose { drag.release(area) }
    }
    val color = ink.tint
    return onGloballyPositioned {
        area.frame = it.boundsInWindow()
        if (drag.move != null) drag.update()
    }.drawWithContent {
        drawContent()
        val hint = drag.hint
        if (hint?.area === area) {
            val frame = Rect(Offset.Zero, size)
            val strip = if (kind == PaneArea.Pane && hint.side != null) frame.paneHalf(hint.side) else frame
            if (strip.minDimension > 8.dp.toPx()) {
                val box = strip.deflate(3.dp.toPx())
                val curve = CornerRadius(12.dp.toPx())
                drawRoundRect(color.copy(alpha = .19f), box.topLeft, box.size, curve)
                drawRoundRect(color, box.topLeft, box.size, curve, style = Stroke(2.dp.toPx()))
            }
        }
    }
}

@Composable
internal fun Modifier.paneDrags(drag: PaneDrag): Modifier {
    val haptic = LocalHapticFeedback.current
    val container = remember(drag) { mutableStateOf<LayoutCoordinates?>(null) }
    return onGloballyPositioned { container.value = it }.pointerInput(drag, haptic) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val frame = container.value?.takeIf { it.isAttached } ?: return@awaitEachGesture
            val start = frame.localToWindow(down.position)
            val source = drag.source(start) ?: return@awaitEachGesture
            val hold = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
            if (hold.id != down.id || !frame.isAttached || !drag.begin(source, start)) return@awaitEachGesture
            try {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                while (frame.isAttached) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    val change = event.changes.singleOrNull() ?: break
                    if (change.id != down.id || change.isConsumed || !frame.isAttached) break
                    val point = frame.localToWindow(change.position)
                    change.consume()
                    if (!change.pressed) {
                        drag.drop(point)
                        break
                    }
                    drag.update(point)
                }
            } finally { drag.cancel() }
        }
    }
}

@Composable
internal fun BoxScope.PaneDragStatus(drag: PaneDrag, scroll: LazyListState? = null) {
    val moving = drag.move ?: return
    val density = LocalDensity.current
    val velocity by remember(drag, density) {
        val edge = with(density) { 42.dp.toPx() }
        derivedStateOf {
            val pointer = drag.point
            val bounds = drag.viewport
            if (!bounds.contains(pointer)) 0f else {
                val fromTop = pointer.y - bounds.top
                val fromBottom = bounds.bottom - pointer.y
                (edge - fromBottom).coerceAtLeast(0f) - (edge - fromTop).coerceAtLeast(0f)
            }
        }
    }
    if (scroll != null && velocity != 0f) LaunchedEffect(drag, moving, scroll) {
        var previous = withFrameNanos { it }
        while (moving === drag.move && velocity != 0f) {
            val now = withFrameNanos { it }
            val dt = ((now - previous) / 1_000_000_000f).coerceIn(0f, .04f)
            previous = now
            if (dt > 0 && scroll.scrollBy(velocity * dt * 14f) == 0f) break
        }
    }
    val hint = drag.hint
    val neighbor = hint?.area?.session
    val label = when {
        hint == null -> t(R.string.pane_drag_active, moving.origin.session.paneLabel)
        hint.side != null && neighbor != null -> t(R.string.pane_drag_target, t(hint.side.paneName), neighbor.paneLabel)
        else -> t(R.string.detach_pane)
    }
    Row(
        Modifier.align(Alignment.BottomCenter).padding(12.dp).widthIn(max = 360.dp)
            .testTag("pane-drag-hint").background(ink.tint, RoundedCornerShape(19.dp))
            .padding(horizontal = 14.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        Glyph(hint?.side?.paneIcon ?: if (hint == null) G.Move else G.PanelsTopLeft, tint = ink.base, size = 20.dp)
        Text(label, color = ink.base, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}
