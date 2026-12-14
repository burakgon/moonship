package com.bgnresearch.moonship

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.unit.IntSize
import kotlin.math.abs
import kotlin.math.roundToInt

/** Preserve the last intentional position while text reflows. In particular
 * a temporarily short form on the unfolded display must not overwrite the
 * position the user chose before opening the hinge. */
internal class ReadingPosition(initial: Float = 0f) {
    var fraction = initial.coerceIn(0f, 1f)
        private set
    private var maximum: Int? = null
    private var applied: Int? = null

    fun update(value: Int, limit: Int, interacting: Boolean): Int? {
        if (limit == Int.MAX_VALUE || limit < 0) return null
        val previous = maximum
        maximum = limit
        if (limit == 0) {
            applied = 0
            return null
        }
        if (previous != limit && !interacting) {
            val goal = (fraction * limit).roundToInt().coerceIn(0, limit)
            applied = goal
            return goal.takeIf { abs(it - value) > 1 }
        }
        if (interacting || applied?.let { abs(value - it) > 1 } != false) {
            applied = value
            fraction = (value.toFloat() / limit).coerceIn(0f, 1f)
        }
        return null
    }
}

@Composable
internal fun rememberReadingScroll(): ScrollState {
    val state = rememberScrollState()
    var saved by rememberSaveable { mutableFloatStateOf(0f) }
    val position = remember { ReadingPosition(saved) }
    LaunchedEffect(state) {
        snapshotFlow { Triple(state.value, state.maxValue, state.isScrollInProgress) }
            .collect { (offset, limit, moving) ->
                val target = position.update(offset, limit, moving)
                saved = position.fraction
                if (target != null) state.scrollTo(target)
            }
    }
    return state
}

/** Preserve the last deliberate choice when changing posture moves it
 * outside the viewport. A subsequent manual scroll chooses a new position. */
internal class ReadingFocus : NestedScrollConnection {
    var chosen: String? = null
    private val rows = mutableMapOf<String, LayoutCoordinates>()
    private var parent: LayoutCoordinates? = null
    var viewport by mutableStateOf(IntSize.Zero)
        private set

    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        if (source == NestedScrollSource.UserInput && available.y != 0f) chosen = null
        return Offset.Zero
    }

    fun viewport(coordinates: LayoutCoordinates) {
        parent = coordinates
        viewport = coordinates.size
    }

    fun row(name: String, coordinates: LayoutCoordinates) { rows[name] = coordinates }

    suspend fun reveal(state: ScrollState) {
        val expected = chosen ?: return
        // The scroll range is measured before the relocated rows are
        // placed. Apply the proportional restoration first.
        withFrameNanos { }
        if (chosen != expected) return
        val view = parent?.takeIf { it.isAttached } ?: return
        val row = rows[expected]?.takeIf { it.isAttached } ?: return
        val bounds = view.localBoundingBoxOf(row, clipBounds = false)
        val height = view.size.height
        if (bounds.top >= 0 && bounds.bottom <= height) return
        val at = ((height - bounds.height) / 2).coerceAtLeast(0f)
        state.scrollTo((state.value + bounds.top - at).roundToInt().coerceIn(0, state.maxValue))
    }
}
