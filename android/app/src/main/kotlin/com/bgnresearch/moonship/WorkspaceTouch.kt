package com.bgnresearch.moonship

import android.view.MotionEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import kotlin.math.max
import kotlin.math.min

/** A terminal handles gestures entirely within one view. An overview pinch
 * can also begin in two different panes or on opposite sides of a divider.
 * Cancel the previously dispatched touch before taking that gesture. */
internal class WorkspaceTouch(private val state: WorkspaceState) {
    private val host get() = state.host
    val panes = mutableMapOf<Int, Rect>()
    val cards = mutableMapOf<Int, Rect>()
    private var start = 0f
    private var scale = 1f
    private var chosen: Session? = null
    private var opening = false
    private var captured = false
    private var finished = false

    fun intercept(event: MotionEvent, cancel: (MotionEvent) -> Unit): Boolean {
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_DOWN) {
            reset()
            return false
        }
        if (captured) {
            if (action == MotionEvent.ACTION_CANCEL || event.pointerCount > 2) {
                finished = true
            } else if (!finished && event.pointerCount == 2) {
                scale = span(event) / start
                if (action == MotionEvent.ACTION_POINTER_UP) {
                    finished = true
                    val target = chosen
                    if (opening && !host.overview && scale < 0.84f) host.overview(true)
                    else if (!opening && host.overview && scale > 1.15f && target != null &&
                        host.sessions[target.id] === target
                    ) {
                        if (state.selectPreview) host.float(target.id) else host.select(target.id)
                        state.selectPreview = false
                        host.overview(false)
                    }
                }
            }
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) reset()
            return true
        }
        if (action != MotionEvent.ACTION_POINTER_DOWN || event.pointerCount != 2) return false
        val boxes = if (host.overview) cards else panes
        if (boxes.isEmpty()) return false
        val a = Offset(event.getX(0), event.getY(0))
        val b = Offset(event.getX(1), event.getY(1))
        if (!host.overview && boxes.values.any { it.contains(a) && it.contains(b) }) return false
        val middle = (a + b) / 2f
        val closest = boxes.minByOrNull { (_, frame) ->
            val dx = max(0f, max(frame.left - middle.x, middle.x - frame.right))
            val dy = max(0f, max(frame.top - middle.y, middle.y - frame.bottom))
            dx * dx + dy * dy
        } ?: return false
        val aggregate = boxes.values.reduce { f, v ->
            Rect(min(f.left, v.left), min(f.top, v.top), max(f.right, v.right), max(f.bottom, v.bottom))
        }
        if (!aggregate.contains(middle)) return false
        start = span(event).coerceAtLeast(1f)
        chosen = host.sessions[closest.key]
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
        captured = false
        finished = false
        scale = 1f
    }
}
