package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Rect
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Side
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

internal fun Pane.groupFor(id: Int): Pane {
    if (ids.size <= 12) return this
    val count = (ids.size + 11) / 12
    val position = ids.indexOf(id).coerceAtLeast(0)
    val part = (0 until count).first { position < ids.size * (it + 1) / count }
    val wanted = ids.subList(ids.size * part / count, ids.size * (part + 1) / count).toSet()
    fun Pane.keep(): Pane? = when (this) {
        is Pane.Terminal -> takeIf { this.id in wanted }
        is Pane.Split -> {
            val pairs = children.mapIndexedNotNull { i, child -> child.keep()?.let { it to weights[i] } }
            if (pairs.size <= 1) pairs.firstOrNull()?.first
            else Pane.Split(horizontal, pairs.map { it.first }, pairs.map { it.second })
        }
    }
    return keep() ?: Pane.Terminal(id)
}

/** All dimensions are in dp relative to the terminal area. Horizontal splits
 * run from left to right. A hinge is excluded entirely from pane bounds. */
internal data class Fold(val vertical: Boolean, val start: Float, val end: Float)

internal data class Handle(
    val id: Int, val across: Boolean, val at: Float, val low: Float, val high: Float, val span: Rect,
) {
    val side get() = if (across) Side.Right else Side.Down
    fun millionths(offset: Float) =
        (((at + offset - low) / (high - low)).coerceIn(0.05f, 0.95f) * 1_000_000).toInt()
}

internal class PanePlan(
    tree: Pane, width: Float, height: Float, fold: Fold? = null, font: Float = 13f,
) {
    val cells = linkedMapOf<Int, Rect>()
    val handles = mutableListOf<Handle>()
    val contentHeight: Float

    init {
        val bounds = Rect(0f, 0f, max(width, 1f), max(height, 1f))
        val hinge = fold?.takeIf {
            it.start > 0 && it.end >= it.start && it.end < (if (it.vertical) width else height)
        }
        if (tree is Pane.Split && hinge != null) {
            val across = hinge.vertical
            val first = if (across) bounds.copy(right = hinge.start) else bounds.copy(bottom = hinge.start)
            val second = if (across) bounds.copy(left = hinge.end) else bounds.copy(top = hinge.end)
            val target = if (across) first.width / (first.width + second.width)
                else first.height / (first.height + second.height)
            val weights = tree.weights.map { it.toDouble() }
            val wanted = target * weights.sum()
            var sum = 0.0
            var nearest = Double.MAX_VALUE
            var cut = 1
            for (i in 1 until weights.size) {
                sum += weights[i - 1]
                if (abs(sum - wanted) < nearest) {
                    nearest = abs(sum - wanted)
                    cut = i
                }
            }
            fun stack(part: List<Pane>, shares: List<Long>, rect: Rect) {
                val count = handles.size
                val sub = if (part.size == 1) part.first() else Pane.Split(!across, part, shares)
                place(sub, rect, font)
                // Visual rearrangement at a hinge does not change the desktop's axes.
                while (handles.size > count) handles.removeAt(handles.lastIndex)
                compact(sub.ids, rect)
            }
            stack(tree.children.take(cut), tree.weights.take(cut), first)
            stack(tree.children.drop(cut), tree.weights.drop(cut), second)
        } else {
            place(tree, bounds, font)
            compact(tree.ids, bounds)
        }
        contentHeight = max(bounds.height, cells.values.maxOfOrNull { it.bottom } ?: 0f)
    }

    private fun place(node: Pane, box: Rect, font: Float) {
        when (node) {
            is Pane.Terminal -> cells[node.id] = box
            is Pane.Split -> {
                val across = node.horizontal
                val space = if (across) box.width else box.height
                val count = node.children.size
                val gap = min(5f, space / count / 2f)
                val available = space - gap * (count - 1)
                val minimum = if (across) max(145f, min(0.9f * available / count, 18f * font + 16)) else 116f
                val floor = min(minimum, available / count)
                val parts = FloatArray(count)
                var rest = available
                // Sum the remaining weights afresh. A lone small Long weight
                // can otherwise be rounded to zero beside Long.MAX_VALUE.
                val order = node.weights.indices.sortedBy { node.weights[it] }
                order.forEachIndexed { number, index ->
                    val total = order.drop(number).sumOf { node.weights[it].toDouble() }
                    parts[index] = max(floor, (rest * node.weights[index].toDouble() / total).toFloat())
                    rest -= parts[index]
                }
                var a = if (across) box.left else box.top
                node.children.forEachIndexed { index, child ->
                    val b = a + parts[index]
                    val rect = if (across) box.copy(left = a, right = b) else box.copy(top = a, bottom = b)
                    place(child, rect, font)
                    if (index < count - 1) {
                        handles.add(Handle(child.ids.last(), across, b + gap / 2, a, b + gap + parts[index + 1], box))
                    }
                    a = b + gap
                }
            }
        }
    }

    private fun compact(ids: List<Int>, box: Rect) {
        if (ids.size <= 2 || ids.all { cells.getValue(it).let { it.width >= 125f && it.height >= 96f } }) return
        handles.removeAll { it.id in ids }
        val columns = min(ids.size, max(1, ((box.width + 5f) / 150f).toInt()))
        val rows = (ids.size + columns - 1) / columns
        val height = max(116f, (box.height - (rows - 1) * 5f) / rows)
        ids.forEachIndexed { index, id ->
            val row = index / columns
            val count = min(columns, ids.size - row * columns)
            val width = (box.width - (count - 1) * 5f) / count
            val x = box.left + (index % columns) * (width + 5f)
            val y = box.top + row * (height + 5f)
            cells[id] = Rect(x, y, x + width, y + height)
        }
    }

    fun neighbor(id: Int, side: Side): Int? {
        val from = cells[id] ?: return null
        val across = side == Side.Left || side == Side.Right
        data class Candidate(val id: Int, val gap: Float, val overlap: Float, val distance: Float)
        return cells.mapNotNull { (next, box) ->
            val gap = when (side) {
                Side.Left -> from.left - box.right
                Side.Right -> box.left - from.right
                Side.Up -> from.top - box.bottom
                Side.Down -> box.top - from.bottom
            }
            if (gap < -0.001f || next == id) return@mapNotNull null
            val shared = if (across) min(from.bottom, box.bottom) - max(from.top, box.top)
                else min(from.right, box.right) - max(from.left, box.left)
            if (shared <= 0.001f) return@mapNotNull null
            val delta = if (across) from.center.y - box.center.y else from.center.x - box.center.x
            Candidate(next, max(0f, gap), shared, abs(delta))
        }.minWithOrNull(compareBy<Candidate> { it.gap }.thenByDescending { it.overlap }.thenBy { it.distance })?.id
    }
}
