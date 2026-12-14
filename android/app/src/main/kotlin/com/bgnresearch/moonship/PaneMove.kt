package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.Sidebar
import kotlin.math.min

/** Compare distances as fractions of the pane, including for very wide
 * terminals. Dropping in the exact center matches dropping on a list row. */
internal fun Rect.paneSide(point: Offset): Side? {
    if (isEmpty || !contains(point) || !width.isFinite() || !height.isFinite()) return null
    val x = (point.x - left) / width
    val y = (point.y - top) / height
    return if (min(x, 1f - x) <= min(y, 1f - y)) {
        if (x < .5f) Side.Left else Side.Right
    } else if (y < .5f) Side.Up else Side.Down
}

internal fun Rect.paneHalf(side: Side): Rect = when (side) {
    Side.Left -> copy(right = center.x)
    Side.Right -> copy(left = center.x)
    Side.Up -> copy(bottom = center.y)
    Side.Down -> copy(top = center.y)
}

/** Layout positions on the wire count from one. Zero has a different
 * meaning on Tab — insert immediately after the original split. */
internal fun movePosition(row: Int, direction: Int, rows: Int): Int? {
    if (row !in 0 until rows || direction !in listOf(-1, 1)) return null
    return (row + direction).takeIf { it in 0 until rows }?.plus(1)
}

/** Pinning any child pins its root row in the visible order. The host
 * never moves a row past the boundary between pinned and ordinary rows. */
internal fun Sidebar.adjacentPosition(row: Int, direction: Int): Int? {
    val destination = movePosition(row, direction, rows.size) ?: return null
    if (pins.isEmpty()) return destination
    val pinnedRoots = pins.mapTo(mutableSetOf()) { id ->
        var root = id
        var steps = parents.size
        while (steps-- > 0) root = parents[root] ?: break
        root
    }
    fun pinned(index: Int) = rows[index].ids.any { it in pinnedRoots }
    return destination.takeIf { pinned(row) == pinned(destination - 1) }
}

/** Each move belongs to one reviewed layout and one live connection.
 * Neither a refreshed list nor a reused terminal number can retarget it. */
internal class PaneMove(source: Session) {
    val origin = Target(source)
    val host = source.host
    private val client = host.bridge
    private val layout = host.sidebar
    private val terminals = host.sessions.toMap()
    val others = layout.ordered.filter { it != source.id }.mapNotNull(terminals::get)
    val detachable = source.id in layout.parents ||
        layout.rows.any { source.id in it.ids && it.ids.size > 1 }
    val valid get() = origin.valid && client != null && host.bridge === client &&
        !host.overview && host.pendingClose == null && host.sidebar.rows == layout.rows &&
        host.sidebar.parents == layout.parents && host.sidebar.pins == layout.pins

    fun accepts(destination: Session): Boolean = valid && destination !== origin.session &&
        destination.host === host && terminals[destination.id] === destination &&
        host.sessions[destination.id] === destination && !destination.closing

    fun allowed(fleet: Fleet, owner: Panel?): Boolean =
        !fleet.locked && fleet.panel === owner && fleet.lookup(host.id) === host &&
            (owner != null || fleet.selected === host) && valid

    fun perform(fleet: Fleet, owner: Panel?, destination: Session? = null, side: Side? = null): Boolean {
        if (!allowed(fleet, owner)) return false
        val request = when {
            destination == null && side == null && detachable -> Request.tab(origin.id, 0)
            destination != null && side != null && accepts(destination) ->
                Request.join(origin.id, destination.id, side)
            else -> return false
        }
        host.perform(request)
        return true
    }
}

internal class MovePanel(source: Session) : Panel {
    val move = PaneMove(source)
    var filter by mutableStateOf("")
    var destination by mutableStateOf<Session?>(null)
}
