package com.bgnresearch.moonship

import android.view.MotionEvent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.bgnresearch.moonship.bridge.Pane
import kotlin.math.max

internal data class PaneHit(val id: Int, val divider: Boolean)

/** Hit testing uses the initial midpoint. When it lands in the gap
 * between siblings, prefer the current selection within that split. */
internal fun paneHit(
    point: Offset, boxes: Map<Int, Rect>, rows: List<Pane>, selected: Int?, gap: Float,
): PaneHit? {
    if (!point.x.isFinite() || !point.y.isFinite() || !gap.isFinite() || gap < 0f) return null
    boxes.entries.firstOrNull { !it.value.isEmpty && it.value.contains(point) }?.let {
        return PaneHit(it.key, false)
    }
    val nearby = boxes.mapNotNull { (id, frame) ->
        if (frame.isEmpty) return@mapNotNull null
        val dx = max(0f, max(frame.left - point.x, point.x - frame.right))
        val dy = max(0f, max(frame.top - point.y, point.y - frame.bottom))
        val distance = dx * dx + dy * dy
        if (!distance.isFinite() || distance > gap * gap) null else id to distance
    }.sortedBy { it.second }.map { it.first }
    val nearest = nearby.firstOrNull() ?: return null
    val row = rows.firstOrNull { nearest in it.ids }
    val siblings = nearby.filter { row != null && it in row.ids }
    return if (siblings.size > 1) PaneHit(selected?.takeIf { it in siblings } ?: nearest, true)
    else PaneHit(nearest, false)
}

/** A terminal handles gestures entirely within one view. A workspace
 * pinch may also span two panes. Cancel the original destination before
 * taking over and never select a different terminal on a late release. */
internal class WorkspaceTouch(private val state: WorkspaceState) {
    private val host get() = state.host
    val panes = mutableMapOf<Int, Rect>()
    val cards = mutableMapOf<Int, Rect>()
    val splits = mutableMapOf<Int, Rect>()
    var gap = 24f
    var scale by mutableFloatStateOf(1f)
        private set
    private var start = 0f
    private var chosen: Session? = null
    private var selection: Session? = null
    private var rows = emptyList<Pane>()
    private var connection = 0L
    private var divider = false
    private var opening = false
    private var captured = false
    private var finished = false

    private val visible get() = state.fleet.panel == null && !state.fleet.locked &&
        state.fleet.selected === host && !host.background && host.visible

    fun choose(terminal: Session, split: Boolean) {
        if (!visible || !host.overview || host.sessions[terminal.id] !== terminal || terminal.closing) return
        if (state.selectPreview) {
            if (terminal.active) return
            host.float(terminal)
            host.overview(false)
        } else host.presentPane(terminal, split)
        state.selectPreview = false
    }

    fun intercept(event: MotionEvent, cancel: (MotionEvent) -> Unit): Boolean {
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_DOWN) {
            reset()
            return false
        }
        if (captured) {
            if (action == MotionEvent.ACTION_CANCEL || event.pointerCount > 2 || !visible ||
                connection != host.connectionId || rows != host.sidebar.rows || selection !== host.selectedSession ||
                host.overview == opening
            ) {
                finished = true
                scale = 1f
            } else if (!finished && event.pointerCount == 2) {
                val factor = span(event) / start
                if (!factor.isFinite()) {
                    finished = true
                    scale = 1f
                    return true
                }
                scale = factor.coerceIn(if (opening) .62f else .95f, if (opening) 1.08f else 1.16f)
                if (action == MotionEvent.ACTION_POINTER_UP) {
                    finished = true
                    scale = 1f
                    val target = chosen
                    if (target == null || host.sessions[target.id] !== target || target.closing) return true
                    when {
                        opening && factor < .84f -> host.overview(true)
                        opening && factor > 1.16f && (host.group?.ids?.size ?: 0) > 1 ->
                            host.presentPane(target, split = false)
                        !opening && factor > 1.15f -> choose(target, divider)
                    }
                }
            }
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) reset()
            return true
        }
        if (action != MotionEvent.ACTION_POINTER_DOWN || event.pointerCount != 2 || !visible ||
            !host.overview && !state.keyBarAvailable) return false
        val boxes = if (host.overview) cards else panes
        if (boxes.isEmpty()) return false
        val a = Offset(event.getX(0), event.getY(0))
        val b = Offset(event.getX(1), event.getY(1))
        if (!host.overview && boxes.values.any { it.contains(a) && it.contains(b) }) return false
        if (boxes.values.none { it.inflate(gap).contains(a) } ||
            boxes.values.none { it.inflate(gap).contains(b) }) return false
        val middle = (a + b) / 2f
        val hit = paneHit(middle, boxes, host.sidebar.rows, host.selected, gap) ?: return false
        val target = host.sessions[hit.id] ?: return false
        val span = span(event)
        if (!span.isFinite() || span < 1f) return false
        start = span
        chosen = target
        connection = host.connectionId
        selection = host.selectedSession
        rows = host.sidebar.rows
        divider = hit.divider || splits[target.id]?.contains(middle) == true
        opening = !host.overview
        captured = true
        val stop = MotionEvent.obtain(event)
        try {
            stop.action = MotionEvent.ACTION_CANCEL
            cancel(stop)
        } finally { stop.recycle() }
        return true
    }

    private fun span(event: MotionEvent): Float = Offset(
        event.getX(0) - event.getX(1), event.getY(0) - event.getY(1),
    ).getDistance()

    private fun reset() {
        chosen = null
        selection = null
        rows = emptyList()
        captured = false
        finished = false
        scale = 1f
    }
}
