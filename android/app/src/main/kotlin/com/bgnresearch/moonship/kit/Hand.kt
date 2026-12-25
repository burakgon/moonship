package com.bgnresearch.moonship.kit

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.Span
import com.bgnresearch.moonship.prefs
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/* Rows that are moved with the finger, in the list and among the messages that wait in a chat. A long press takes a row up and shows its menu. Who goes on without lifting the
 * finger has the menu go and the row follow, while the others make room; who lifts the finger has the menu. One gesture: there is nothing to press before it, and no handle. */

/** What a person holds of a list. */
internal interface Load {
    /** What its row goes by in the list: that is the room for it, and shows nothing meanwhile. */
    val key: Any
    /** What the row goes by into which it goes as it is let go of: its own, or another one that takes it in. */
    val goal: Any
    /** The space over it in its own row, which is no part of it, in px. */
    val space: Int
    /** Its row among all of the list, where that is known. */
    val place: Int?
    /** It has another place to go to. Else it gives way a little under the finger, and goes home. */
    val goes: Boolean
    /** From where to where such places are, as the list is seen now: beyond them it goes along a little, and less and less. None where that is all of the list. */
    val within: Span? get() = null
    /** The finger went on with it: its menu goes. */
    fun taken()
    /** Once for each picture while the finger has it: its middle is at [y], from the top of the list. [beside]: the finger left the list at its side. */
    fun held(y: Float, beside: Boolean, nanos: Long)
    /** It is let go of; or the finger was [lost], as to a gesture of the system's, and nothing comes of it. */
    fun left(lost: Boolean)
    /** It lies at its place. What asks a person something waits for that: a window that opens takes the time in which it goes there. */
    fun there() {}
}

/** What of a [list] is in a person's hand. From the moment something is, its finger is heard here alone: neither does the list scroll by it nor is a row swiped. */
@Stable
internal class Hand(val list: LazyListState, private val scope: CoroutineScope, private val density: Density, private val slop: Float, private val still: Boolean) {
    /** What is held, or on its way to its place. */
    var load by mutableStateOf<Load?>(null)
        private set
    /** Where the top of that is, in px from the top of the list; how far it is lifted, from 0 to 1; and how much of it is seen. */
    var top by mutableFloatStateOf(0f)
        private set
    var lifted by mutableFloatStateOf(0f)
        private set
    var seen by mutableFloatStateOf(1f)
        private set
    /** How tall it is, and how much of the list is seen. */
    var tall = 0f
        private set
    var height = 0f
        private set
    private var width = 0f
    /** A row at the list's end with nothing in it, into which the list is not scrolled. */
    var end: Any? = null

    private var down by mutableStateOf(false)
    private var taken = false
    private var finger = Offset.Zero
    /** Where the finger was as it took it, and where the top of that was. */
    private var from = Offset.Zero
    private var rest = 0f
    private var motion: Job? = null
    private var pictures: Job? = null

    /** The finger that came down on the list has something, from the long press on until it is up. What is still on its way to its place then is nobody's: the next one that comes
     * down has the list. */
    var holds = false
        private set

    /** Nobody has a finger on the list, nothing of it is held or on its way, and it does not scroll. */
    val rests get() = !down && load == null && !list.isScrollInProgress

    fun span(item: LazyListItemInfo): Span = list.layoutInfo.let { info ->
        val start = (item.offset - info.viewportStartOffset).toFloat()
        val top = if (info.reverseLayout) info.viewportSize.height - start - item.size else start
        Span(top, top + item.size)
    }

    private fun span(key: Any?) = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key }?.let(::span)

    /** Takes up a row that a long press found, and says whether a finger is there to have it: a key can press for long too, and so can a second finger. */
    fun lift(load: Load): Boolean {
        val row = span(load.key)
        if (!down || holds || row == null) return false
        motion?.cancel()
        this.load = load
        holds = true
        taken = false
        from = finger
        rest = row.top + load.space
        tall = row.foot - rest
        top = rest
        seen = 1f
        lifted = 0f
        motion = scope.launch { if (still) lifted = 1f else animate(0f, 1f, animationSpec = spring(stiffness = 700f)) { at, _ -> lifted = at } }
        return true
    }

    private fun moves(at: Offset) {
        finger = at
        val load = load?.takeIf { holds } ?: return
        val far = at - from
        if (!taken && far.getDistance() > slop) {
            taken = true
            load.taken()
            if (load.goes) pictures = scope.launch {
                var before = 0L
                while (true) withFrameNanos { now ->
                    // The list as it was last laid out is scrolled first, and then the row looks where it is there: what it changes is in this same picture.
                    if (before != 0L) scroll(load, (now - before).coerceAtMost(LATE) / 1e9f)
                    before = now
                    follow(load)
                    load.held(top + tall / 2, beside(), now)
                }
            }
        }
        follow(load)
    }

    /** Puts it where the finger has it. */
    private fun follow(load: Load) {
        val at = rest + finger.y - from.y
        val within = load.within
        top = when {
            !load.goes -> rest + resisted(at - rest, .55f, MOST)
            // It stays in sight, half of it at least, and does not jump where less of it was seen as it was taken.
            within == null -> at.coerceIn(minOf(rest, -tall / 2), maxOf(rest, height - tall / 2))
            else -> (minOf(0f, at - within.top) + maxOf(0f, at + tall - within.foot)).let { over -> at - over + resisted(over, 1f, MOST / 2) }
        }
    }

    private fun beside() = with(density) { finger.x < -BESIDE.toPx() || finger.x > width + BESIDE.toPx() }

    /** How far goes what may not go as far as the finger does: that [share] of the way at first, then less and less, and never as far as [most]. */
    private fun resisted(far: Float, share: Float, most: Dp): Float = far * share / (1 + abs(far) * share / with(density) { most.toPx() })

    /** Near its ends the list goes on by itself, faster the nearer; but only toward the one to which the finger went from where it took the row, and while there is more to go
     * past. */
    private fun scroll(load: Load, seconds: Float) {
        val near = with(density) { NEAR.toPx() }
        if (height <= 4 * near || beside()) return
        val share = when {
            finger.y < near && finger.y < from.y -> -minOf(1f, 1 - finger.y / near)
            finger.y > height - near && finger.y > from.y -> minOf(1f, 1 - (height - finger.y) / near)
            else -> return
        }
        if (load.within?.let { if (share < 0) it.top >= 0 else it.foot <= height } == true) return
        var by = share * with(density) { SPEED.toPx() } * seconds
        if (by > 0) span(end)?.let { by = by.coerceAtMost((it.top - height).coerceAtLeast(0f)) }
        list.dispatchRawDelta(if (list.layoutInfo.reverseLayout) -by else by)
    }

    private fun up(lost: Boolean) {
        val load = load?.takeIf { holds }
        down = false
        holds = false
        pictures?.cancel()
        if (load == null) return
        load.left(lost)
        motion?.cancel()
        motion = scope.launch {
            val at = top
            val high = lifted
            try {
                if (!still) animate(0f, 1f, animationSpec = tween(GLIDE, easing = FastOutSlowInEasing)) { share, _ ->
                    top = at + (goal(load) - at) * share
                    lifted = high * (1 - share)
                    if (load.goal != load.key) seen = 1 - share
                }
                this@Hand.load = null
            } finally {
                load.there()
            }
        }
    }

    /** Where it goes to: the place of its row as the list has it by now; out at the end of the list at which that is out of sight. */
    private fun goal(load: Load): Float {
        span(load.goal)?.let { return it.top + if (load.goal == load.key) load.space else 0 }
        val place = load.place ?: return top
        return if (place < list.firstVisibleItemIndex != list.layoutInfo.reverseLayout) -tall else height
    }

    /** The room goes from one place in the list to another, by its row among all: what stands over both stays where it is. The list would else go along with the first row in
     * sight, which can be the room itself. */
    fun keeps(before: Int, after: Int) {
        if (before == after) return
        val first = list.firstVisibleItemIndex
        val far = list.firstVisibleItemScrollOffset
        if (minOf(before, after) == first) list.requestScrollToItem(first, far) else if (before == first) list.requestScrollToItem(first + 1, far)
    }

    /** For the part of a page in which the list scrolls, and over it what is held. */
    val touch = Modifier.onSizeChanged {
        width = it.width.toFloat()
        height = it.height.toFloat()
    }.pointerInput(this) {
        try {
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                down = true
                finger = first.position
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    val change = event.changes.firstOrNull { it.id == first.id }
                    val mine = holds
                    // One that was taken away comes as one that is up and used already.
                    val lost = change == null || change.isConsumed
                    if (mine) event.changes.forEach { it.consume() }
                    if (change == null || !change.pressed) {
                        up(lost)
                        break
                    }
                    moves(change.position)
                }
            }
        } finally {
            // The list went from under the finger, as in a window that is given another size: nothing tells of that finger any more.
            up(lost = true)
        }
    }

    private companion object {
        /** So near to an end of what is seen of the list it scrolls by itself, and at most so far in a second. */
        val NEAR = 56.dp
        val SPEED = 900.dp
        /** So far at the side of the list the finger has left it. */
        val BESIDE = 44.dp
        /** No further goes what may not go. */
        val MOST = 48.dp
        /** A picture that came late, in ns: the list does not leap for it. */
        const val LATE = 50_000_000L
        /** How long it takes to its place, in ms. */
        const val GLIDE = 220
    }
}

/** A hand for what [list] shows. */
@Composable
internal fun rememberHand(list: LazyListState): Hand {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val slop = LocalViewConfiguration.current.touchSlop
    val still = prefs.reduceMotion
    return remember(list, density, slop, still) { Hand(list, scope, density, slop, still) }
}

/** The row of the list that goes by [key]: it shows nothing while it is the room for what the [hand] holds. It is drawn then too, where nothing is seen of it: the system empties what
 * is not drawn, and of a row that got its look for an open menu meanwhile only the shadow would come back. */
internal fun Modifier.roomIn(hand: Hand, key: Any) = drawWithContent {
    if (hand.load?.key != key) drawContent() else clipRect(right = 0f, bottom = 0f) { this@drawWithContent.drawContent() }
}

/** What the [hand] holds, over the list that it is taken from: a little larger than in there. TalkBack has the row itself. */
@Composable
internal fun InHand(hand: Hand, face: @Composable (Load) -> Unit) {
    val load = hand.load ?: return
    Box(Modifier.fillMaxWidth().graphicsLayer {
        translationY = hand.top
        scaleX = 1 + GROWS * hand.lifted
        scaleY = 1 + GROWS * hand.lifted
        alpha = hand.seen
    }.pointerInput(Unit) {
        // On its way to its place nothing in it can be pressed.
        awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
    }.clearAndSetSemantics { testTag = "in-hand" }) { face(load) }
}

/** The [plane] on which it lies there, with a shadow under it. As it is let down that becomes the [ground] it has in the list. It hides what it is over all the while, for a shadow is
 * seen through what does not. */
internal fun Modifier.liftedIn(hand: Hand, ground: Color, plane: Color, corner: Dp) = graphicsLayer {
    shadowElevation = 12.dp.toPx() * hand.lifted
    shape = RoundedCornerShape(corner)
}.drawWithContent {
    drawRoundRect(if (hand.holds) plane else plane.copy(alpha = hand.lifted.coerceIn(0f, 1f)).compositeOver(ground), cornerRadius = CornerRadius(corner.toPx()))
    drawContent()
}

/** So much larger it is. */
private const val GROWS = .02f
