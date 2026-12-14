package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/** Sizes and coordinates are in dp relative to the workspace. Keep a resting control
 * entirely to one side of the hinge and preserve the chosen corner as the IME moves. */
internal class FloatingFrame(
    width: Float, height: Float, fold: Fold?, right: Boolean, lower: Boolean, preview: Boolean,
) {
    val corner: Rect
    val compact: Boolean
    val pivot: Offset

    init {
        val bounds = Rect(0f, 0f, width.coerceAtLeast(1f), height.coerceAtLeast(1f))
        val gap = fold?.takeIf {
            it.start > 0f && it.end >= it.start && it.end < if (it.vertical) bounds.width else bounds.height
        }
        val area = when {
            gap == null -> bounds
            gap.vertical -> if (right) bounds.copy(left = gap.end) else bounds.copy(right = gap.start)
            lower -> bounds.copy(top = gap.end)
            else -> bounds.copy(bottom = gap.start)
        }
        val middle = gap?.let { (it.start + it.end) / 2 }
        pivot = when {
            gap == null || middle == null -> bounds.center
            gap.vertical -> Offset(middle, bounds.center.y)
            else -> Offset(bounds.center.x, middle)
        }
        val inner = area.deflate(minOf(8f, area.minDimension * .04f))
        compact = inner.width < 221f || inner.height < 201f
        val w = minOf(inner.width, when {
            !preview -> 48f
            compact -> 200f
            else -> (inner.width * .68f).coerceIn(245f, 388f)
        })
        val h = minOf(inner.height, when {
            !preview -> 48f
            compact -> 54f
            else -> maxOf(150f, minOf(w * .64f, inner.height * .56f))
        })
        corner = Rect(Offset(if (right) inner.right - w else inner.left, if (lower) inner.bottom - h else inner.top), Size(w, h))
    }
}
