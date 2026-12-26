package com.bgnresearch.moonship.kit

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.util.lerp
import com.bgnresearch.moonship.prefs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** What stands over something at the foot of a page: it comes up from below in 180 ms, and goes down in 120 as another takes its place, or none ([which] is null). What it stands
 * over the words of a page moves them softly with it. What goes is only a picture of itself: it takes no press, and nobody reads it. Where the person wants less motion it is there, or
 * gone, at once. [there] is how it is laid out while there is something. */
@Composable
internal fun Softly(which: Any?, there: Modifier, content: @Composable () -> Unit) {
    val one = rememberGraphicsLayer()
    val other = rememberGraphicsLayer()
    val scope = rememberCoroutineScope()
    val turns = remember(one, other) { Turns(one, other, scope) }
    val still = prefs.reduceMotion
    SideEffect { turns.to(which, still) }
    Layout({
        if (which != null) Box(Modifier.graphicsLayer { alpha = turns.share }.drawWithContent {
            turns.now.record { this@drawWithContent.drawContent() }
            drawLayer(turns.now)
        }, propagateMinConstraints = true) { content() }
    }, (if (which != null || turns.moves) there else Modifier).drawWithContent {
        if (!turns.moves) drawContent() else clipRect {
            this@drawWithContent.drawContent()
            turns.before.alpha = turns.left
            drawLayer(turns.before)
        }
    }) { all, constraints ->
        val placed = all.map { it.measure(constraints) }
        val high = placed.maxOfOrNull { it.height } ?: 0
        turns.high = if (turns.moves) lerp(turns.from, high, turns.share) else high
        layout(placed.maxOfOrNull { it.width } ?: constraints.minWidth, turns.high) { for (one in placed) one.place(0, 0) }
    }
}

/** How one thing takes the place of another. */
private class Turns(var now: GraphicsLayer, var before: GraphicsLayer, private val scope: CoroutineScope) {
    /** It is on its way. */
    var moves by mutableStateOf(false)
        private set
    /** How much of the way is done, and what is still seen of what goes. */
    var share by mutableFloatStateOf(1f)
        private set
    var left by mutableFloatStateOf(0f)
        private set
    /** How high it stands, and stood as this began. */
    var high = 0
    var from = 0
        private set
    private var which: Any? = NEVER
    private var way: Job? = null

    fun to(next: Any?, still: Boolean) {
        val last = which
        if (next == last) return
        which = next
        if (last === NEVER) return
        way?.cancel()
        now = before.also { before = now }
        if (still) return done()
        from = high
        share = 0f
        left = 1f
        moves = true
        way = scope.launch {
            launch { animate(1f, 0f, animationSpec = tween(OUT)) { value, _ -> left = value } }
            animate(0f, 1f, animationSpec = tween(if (next == null) OUT else IN, easing = FastOutSlowInEasing)) { value, _ -> share = value }
            done()
        }
    }

    private fun done() {
        share = 1f
        left = 0f
        moves = false
    }

    private companion object {
        val NEVER = Any()
        const val IN = 180
        const val OUT = 120
    }
}
