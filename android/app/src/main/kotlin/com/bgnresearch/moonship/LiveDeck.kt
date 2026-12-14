package com.bgnresearch.moonship

/** All dimensions are in dp, relative to the safe drawing area. The
 * image and the controls never overlap the hinge in either orientation. */
internal data class LiveRegion(val x: Float, val y: Float, val width: Float, val height: Float)

internal class LiveDeck(
    width: Float, height: Float, fold: Fold?, control: Boolean, preferPad: Boolean?, typing: Boolean, minimal: Boolean,
) {
    val picture: LiveRegion
    val tools: LiveRegion?
    val trackpad: Boolean

    init {
        val full = LiveRegion(0f, 0f, width, height)
        val bounds = fold?.takeIf { gap ->
            val end = if (gap.vertical) width else height
            gap.end >= gap.start && gap.end > 0 && gap.start < end
        }
        val split = control && !minimal && (typing || preferPad == true)
        when {
            bounds != null -> {
                val vertical = bounds.vertical
                val first = bounds.start.coerceAtLeast(0f)
                val after = if (vertical) width else height
                val second = (after - bounds.end).coerceAtLeast(0f)
                val a = if (vertical) full.copy(width = first) else full.copy(height = first)
                val b = if (vertical) full.copy(x = bounds.end, width = second)
                    else full.copy(y = bounds.end, height = second)
                val both = !minimal && minOf(first, second) >= (if (vertical) 230f else 150f)
                picture = if (both || first >= second) a else b
                tools = if (both) b else null
            }
            split && width >= 528 && width > height * 1.32f -> {
                val side = (width * if (typing) .41f else .38f).coerceIn(264f, 420f)
                picture = full.copy(width = width - side)
                tools = full.copy(x = width - side, width = side)
            }
            split && !typing && height >= 325 -> {
                val lower = (height * .42f).coerceIn(158f, 340f)
                picture = full.copy(height = height - lower)
                tools = full.copy(y = height - lower, height = lower)
            }
            else -> {
                picture = full
                tools = null
            }
        }
        trackpad = tools != null && control && !typing && preferPad != false
    }
}
