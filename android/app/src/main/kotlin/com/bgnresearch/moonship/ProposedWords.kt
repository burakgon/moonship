package com.bgnresearch.moonship

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Hint
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.abs

// What the agent proposes to say next stands in the empty field as its hint does (0.49). The arrow behind it puts it there, and so do the two things nobody means otherwise in a field
// without words: a space, and a swipe to the right over it.

/** A space written into the empty field takes what is [proposed] there, also the wide one of a Japanese keyboard. Beside other words, or with nothing proposed, it is a space. */
internal fun TextFieldBuffer.spaceTakes(proposed: String?) {
    if (proposed == null || originalText.isNotEmpty() || length != 1 || charAt(0) !in " \u3000") return
    replace(0, length, proposed)
    selection = TextRange(length)
}

/** How far a finger goes to take it, in dp. */
internal object TakingSwipe {
    /** It is one once the finger went so far to the right, and none where it went [OTHER] to the left, up or down before. */
    const val BEGINS = 12f
    const val OTHER = 10f
    /** From here on it takes the words when it is let go, and says so. */
    const val TAKES = 40f

    /** Whether one that went [way] to the right takes them, let go at [speed] in a second: a flick need not go as far. */
    fun takes(way: Float, speed: Float) = way >= TAKES || speed >= 450f && way >= 16f
    /** So far the words go with it. */
    fun follows(way: Float) = (way * .45f).coerceIn(0f, 22f)
}

/** Such a swipe as it goes. */
@Stable
internal class ProposedSwipe(private val scope: CoroutineScope, private val still: Boolean) {
    /** The words one put the finger on. Those are what it takes, whatever is proposed by the time it is let go. */
    var held by mutableStateOf<String?>(null)
        private set
    /** How far they stand beside their place, in dp. */
    var beside by mutableFloatStateOf(0f)
        private set
    private var back: Job? = null

    fun begins(words: String) {
        back?.cancel()
        held = words
    }

    fun goes(way: Float) { if (!still) beside = TakingSwipe.follows(way) }

    fun ends(taken: Boolean) {
        held = null
        if (taken || beside == 0f) beside = 0f
        else back = scope.launch { animate(beside, 0f, animationSpec = spring(Spring.DampingRatioNoBouncy, Spring.StiffnessMedium)) { at, _ -> beside = at } }
    }
}

@Composable
internal fun rememberProposedSwipe(): ProposedSwipe {
    val scope = rememberCoroutineScope()
    val still = prefs.reduceMotion
    return remember(scope, still) { ProposedSwipe(scope, still) }
}

/** The room of the field's words, over which a [swipe] to the right [take]s what is [proposed]; it [tells] the finger from where on it does. A longer press is the field's. */
@Composable
internal fun Modifier.takesBySwipe(swipe: ProposedSwipe, proposed: String?, tells: () -> Unit, take: (String) -> Unit): Modifier {
    val now by rememberUpdatedState(proposed)
    val told by rememberUpdatedState(tells)
    val takes by rememberUpdatedState(take)
    return pointerInput(swipe) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val words = now?.takeIf { down.type != PointerType.Mouse } ?: return@awaitEachGesture
            val speed = VelocityTracker().apply { addPointerInputChange(down) }
            var goes = false
            var over = false
            var taken = false
            swipe.begins(words)
            try {
                while (true) {
                    val event = awaitPointerEvent()
                    val finger = event.changes.firstOrNull { it.id == down.id } ?: break
                    speed.addPointerInputChange(finger)
                    val way = (finger.position.x - down.position.x) / density
                    if (!goes) {
                        if (!finger.pressed || finger.isConsumed || event.changes.size > 1) break
                        if (way <= -TakingSwipe.OTHER || abs(finger.position.y - down.position.y) / density >= TakingSwipe.OTHER) break
                        if (finger.uptimeMillis - down.uptimeMillis >= viewConfiguration.longPressTimeoutMillis) break
                        if (way < TakingSwipe.BEGINS) continue
                        goes = true
                    }
                    finger.consume()
                    if (!finger.pressed) {
                        taken = now != null && TakingSwipe.takes(way, speed.calculateVelocity().x / density)
                        break
                    }
                    swipe.goes(way)
                    val reached = way >= TakingSwipe.TAKES
                    if (reached && !over && now != null) told()
                    over = reached
                }
            } finally { swipe.ends(taken) }
            if (!taken) return@awaitEachGesture
            if (!over) told()
            takes(words)
        }
    }
}

/** What is [proposed], as dim as a hint and on one line; under a finger it goes a little with it. */
@Composable
internal fun ProposedHint(proposed: String, swipe: ProposedSwipe) = Box(Modifier.clipToBounds()) {
    Box(Modifier.graphicsLayer { translationX = swipe.beside.dp.toPx() }) { Hint(oneLine(swipe.held ?: proposed), lines = 2) }
}
