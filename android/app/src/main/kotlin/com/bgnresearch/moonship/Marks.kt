package com.bgnresearch.moonship

import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

internal enum class MarkTool { Pen, Box, Arrow, Pin, Cover }
internal enum class MarkColor(val argb: Int) {
    Red(0xffed3648.toInt()), Yellow(0xffffcc1c.toInt()), Green(0xff07b87f.toInt()),
    Blue(0xff2376f8.toInt()), White(0xffffffff.toInt()),
}

internal data class Dimensions(val width: Int, val height: Int) {
    init { require(width > 0 && height > 0) }
    val shorter get() = min(width, height)
    val pixels get() = width.toLong() * height
    val ratio get() = width.toFloat() / height

    /** Preserve the visible viewport. A user-selected desktop viewport
     * can be several times larger than an Android display. */
    fun fit(limit: Long, edge: Int): Dimensions {
        require(limit > 0 && edge > 0)
        val scale = minOf(1.0, edge.toDouble() / max(width, height), kotlin.math.sqrt(limit.toDouble() / pixels))
        return Dimensions((width * scale).toInt().coerceAtLeast(1), (height * scale).toInt().coerceAtLeast(1))
    }
}

internal data class SitePoint(val x: Float, val y: Float) {
    init { require(x in 0f..1f && y in 0f..1f) }
    fun at(size: Dimensions): String {
        val left = (x * size.width).roundToInt().coerceIn(0, size.width - 1)
        val top = (y * size.height).roundToInt().coerceIn(0, size.height - 1)
        return "($left, $top)"
    }
}

internal data class Cover(val left: Int, val top: Int, val right: Int, val bottom: Int)
internal data class Mark(val tool: MarkTool, val color: MarkColor, val points: List<SitePoint>) {
    init { require(points.isNotEmpty()) }

    /** Shared integer extents for the preview, flattened PNG and draft.
     * Edge clicks still cover actual pixels. Center tiny drags around
     * the requested spot, then shift the whole rectangle inside. */
    fun cover(size: Dimensions): Cover {
        val minimum = max(4, (size.shorter * .025).roundToInt())
        fun span(a: Float, b: Float, limit: Int): Pair<Int, Int> {
            val lo = floor(min(a, b) * limit).toInt()
            val hi = ceil(max(a, b) * limit).toInt()
            val length = max(min(minimum, limit), hi - lo).coerceAtMost(limit)
            val start = Math.floorDiv(lo + hi - length, 2).coerceIn(0, limit - length)
            return start to start + length
        }
        val (left, right) = span(points.first().x, points.last().x, size.width)
        val (top, bottom) = span(points.first().y, points.last().y, size.height)
        return Cover(left, top, right, bottom)
    }

    fun summary(size: Dimensions, number: Int) = when (tool) {
        MarkTool.Cover -> with(cover(size)) { "cover ($left, $top) → ($right, $bottom)" }
        MarkTool.Pin -> "#$number " + points.first().at(size)
        else -> tool.name.lowercase() + " " + points.first().at(size) + " → " + points.last().at(size)
    }
}

internal class MarkGesture(private val tool: MarkTool, private val color: MarkColor) {
    private val points = ArrayList<SitePoint>()

    fun move(x: Float, y: Float) {
        if (!x.isFinite() || !y.isFinite()) return
        val point = SitePoint(x.coerceIn(0f, 1f), y.coerceIn(0f, 1f))
        if (points.lastOrNull() == point) return
        when {
            tool == MarkTool.Pin -> { points.clear(); points.add(point) }
            tool != MarkTool.Pen && points.size > 1 -> points[1] = point
            points.size < 4096 -> points.add(point)
        }
    }

    val preview get() = if (points.isEmpty()) null else Mark(tool, color, points)

    fun finish(interrupted: Boolean): Mark? {
        if (interrupted && tool != MarkTool.Cover) return null
        if (tool == MarkTool.Box || tool == MarkTool.Arrow) {
            if (points.size < 2 || points.first() == points.last()) return null
        }
        return if (points.isEmpty()) null else Mark(tool, color, points.toList())
    }
}

internal class Marks {
    private val history = mutableListOf<Mark>()
    private val undone = mutableListOf<Mark>()
    private var pending: MarkGesture? = null
    val committed: List<Mark> get() = history
    val preview get() = pending?.preview
    val drawing get() = pending != null
    val canUndo get() = !drawing && history.isNotEmpty()
    val canRedo get() = !drawing && undone.isNotEmpty()
    val full get() = history.size >= 512 || history.sumOf { it.points.size } >= 131072

    fun begin(tool: MarkTool, color: MarkColor, x: Float, y: Float) {
        if (!drawing && !full) pending = MarkGesture(tool, color).apply { move(x, y) }
    }
    fun move(x: Float, y: Float) { pending?.move(x, y) }

    /** Returns true when an interrupted opaque cover requires review. */
    fun finish(interrupted: Boolean = false): Boolean {
        val mark = pending?.finish(interrupted)
        pending = null
        if (mark == null) return false
        history.add(mark)
        undone.clear()
        return interrupted && mark.tool == MarkTool.Cover
    }

    fun undo() { if (canUndo) undone.add(history.removeAt(history.lastIndex)) }
    fun redo() { if (canRedo) history.add(undone.removeAt(undone.lastIndex)) }

    fun snapshot(size: Dimensions, note: String): MarkSnapshot {
        check(!drawing)
        return MarkSnapshot(size, note, history.toList())
    }
}

internal data class MarkSnapshot(val size: Dimensions, val note: String, val marks: List<Mark>) {
    val summary get() = buildString {
        if (note.isNotBlank()) appendLine(note)
        append("${size.width} × ${size.height} px • origin (0, 0) top left")
        var number = 0
        for (mark in marks) {
            if (mark.tool == MarkTool.Pin) number++
            append('\n').append(mark.summary(size, number))
        }
    }
}
