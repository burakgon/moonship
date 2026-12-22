package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.DraggableState
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop

/** Which row of the list stands aside for what it can be put away with: one at a time. A press anywhere in the list, a scroll and Back
 * put it back. */
@Stable
internal class OpenRow {
    var key by mutableStateOf<String?>(null)
    fun close() { key = null }
}

/** What a swipe does. The whole way toward the row's end it is [done], and is told whether that worked. Toward its start the [acts] come out
 * behind the row and wait for a press. A swipe destroys nothing.
 *
 * The row goes out with what is done and leaves the list, or it [stays] in its place and only reads differently from then on. [words] and
 * [ground] say what it is that is done. */
internal class RowSwipe(val done: (((Boolean) -> Unit) -> Unit)?, val acts: List<SwipeAct>, @param:StringRes val words: Int = R.string.list_done,
    val ground: Color = SwipeGround.done, val stays: Boolean = false) {
    val offers get() = done != null || acts.isNotEmpty()
}

internal class SwipeAct(@param:StringRes val words: Int, val icon: G, val ground: Color, val tag: String, val run: () -> Unit)

/** The grounds of what a swipe brings, each dark enough for white words. */
internal object SwipeGround {
    val done = Color(0xFF1C7C38)
    val snooze = Color(0xFF5856D6)
    val quiet = Color(0xFF636366)
}

/** Where a row comes to rest once the finger is up: in its place, out at its end, for it is done, or aside for what it can be put away
 * with. */
internal enum class Aside { Rest, Done, Acts }

/** Where a row stands while it is swiped. It is under the finger as far as something comes out there, and goes out only the way it was first
 * moved: one that is brought back is in its place again, however far and fast the finger goes on. All of it is in px, more than 0 toward
 * the row's end. */
@Stable
internal class RowSlide {
    var offset by mutableFloatStateOf(0f)
        private set
    /** The row's own width, whether it can be [done] with at all, and how wide what stands behind its end is. */
    var width = 0f
    var finishes = false
    var acts = 0f
    val done get() = if (finishes) width else 0f

    /** How far the finger is from where the row is in its place, which way that went first, and where the row stood as it came down. */
    private var pulled = 0f
    private var way = 0f
    private var began = 0f

    val drag = DraggableState { by ->
        pulled += by
        if (way == 0f) way = sign(pulled)
        offset = if (way > 0f) pulled.coerceIn(0f, done) else pulled.coerceIn(-acts, 0f)
    }

    fun held() {
        began = offset
        pulled = offset
        way = sign(offset)
    }

    /** Where it goes from here. How far it was moved decides, or a flick of at least [quick] px in a second once the row has gone [least] that
     * way. A flick back always brings it back. */
    fun aim(velocity: Float, quick: Float, least: Float): Aside {
        val far = if (offset > 0f) done else acts
        val flick = abs(velocity) >= quick
        // One that stood aside goes back as easily as it came.
        val part = if (began == 0f) PART else 1f - PART
        return when {
            offset == 0f || flick && velocity * offset < 0f -> Aside.Rest
            flick && abs(offset) >= least || abs(offset) >= far * part -> if (offset > 0f) Aside.Done else Aside.Acts
            else -> Aside.Rest
        }
    }

    /** Goes to [place] and no further. A finger that comes down meanwhile takes it from there. */
    suspend fun to(place: Float, velocity: Float = 0f) = drag.drag {
        val from = offset
        animate(from, place, velocity, spring(stiffness = 700f)) { at, _ -> offset = at.coerceIn(minOf(from, place), maxOf(from, place)) }
    }
}

/** A [row] that can be swiped, where [swipe] says to what. It follows the finger, and does nothing before that is up. */
@Composable
internal fun Swipeable(key: String, swipe: RowSwipe?, open: OpenRow, row: @Composable () -> Unit) {
    if (swipe == null) return row()
    val now by rememberUpdatedState(swipe)
    val slide = remember { RowSlide() }
    val act = ACT.grown()
    val acts = with(LocalDensity.current) { (act * swipe.acts.size).toPx() }
    val quick = with(LocalDensity.current) { QUICK.toPx() }
    val least = with(LocalDensity.current) { LEAST.toPx() }
    SideEffect {
        slide.finishes = now.done != null
        slide.acts = acts
    }
    val moved by remember { derivedStateOf { slide.offset != 0f } }
    val ahead by remember { derivedStateOf { slide.offset > 0f } }
    // What came out stays behind the row until that is back, also where it is no longer offered: what was read is not to be read again.
    val brought = remember { arrayOf<RowSwipe>(swipe) }
    SideEffect { if (swipe.offers) brought[0] = swipe }
    // Far enough to be done with once the finger is up.
    val past by remember { derivedStateOf { slide.offset > 0f && slide.offset >= slide.done * PART } }
    val feels = prefs.haptics
    val haptic = LocalHapticFeedback.current
    LaunchedEffect(slide, feels) {
        snapshotFlow { past }.drop(1).collect { if (it && feels) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) }
    }
    val mine = open.key == key
    LaunchedEffect(mine) { if (!mine && slide.offset < 0f) slide.to(0f) }
    // A row that leaves the list stands aside no more: the next press and Back are for what is seen.
    DisposableEffect(open, key) { onDispose { if (open.key == key) open.close() } }
    val mirrored = LocalLayoutDirection.current == LayoutDirection.Rtl
    Box(Modifier.onSizeChanged { slide.width = it.width.toFloat() }) {
        if (moved) Behind(if (swipe.offers) swipe else brought[0], act, ahead, past) { open.close() }
        Box(Modifier.offset { IntOffset(slide.offset.roundToInt(), 0) }.draggable(slide.drag, Orientation.Horizontal, onDragStarted = {
            // One row at a time stands aside.
            if (open.key != key) open.close()
            slide.held()
        }, onDragStopped = { velocity ->
            when (slide.aim(velocity, quick, least)) {
                Aside.Rest -> {
                    if (open.key == key) open.close()
                    slide.to(0f, velocity)
                }
                Aside.Acts -> {
                    open.key = key
                    slide.to(-slide.acts, velocity)
                }
                Aside.Done -> if (now.stays) {
                    now.done?.invoke {}
                    slide.to(0f)
                } else {
                    slide.to(slide.done, velocity)
                    val said = CompletableDeferred<Boolean>()
                    now.done?.invoke { said.complete(it) } ?: said.complete(false)
                    // The computer tells that the row is put away, and it leaves the list with that. Where it was refused, or is there after a
                    // while still, it comes back.
                    if (said.await()) delay(STILL)
                    slide.to(0f)
                }
            }
        }, reverseDirection = mirrored).background(Plane.ground)) { row() }
    }
}

/** What comes to sight behind a row that is moved: at its start, once it goes [ahead], what is done with it; at its end what waits for a press.
 * TalkBack has all of it among the row's own actions. */
@Composable
private fun BoxScope.Behind(swipe: RowSwipe, act: Dp, ahead: Boolean, past: Boolean, close: () -> Unit) {
    if (ahead) Row(Modifier.matchParentSize().clearAndSetSemantics {}.background(swipe.ground).padding(horizontal = 24.dp).alpha(if (past) 1f else .6f),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Glyph(G.Check, tint = Color.White, size = 20.dp.grown())
        Text(t(swipe.words), color = Color.White, style = Type.heading, maxLines = 1)
    } else if (swipe.acts.isNotEmpty()) Row(Modifier.matchParentSize().padding(start = 1.dp), horizontalArrangement = Arrangement.End) {
        for (one in swipe.acts) Column(Modifier.width(act).fillMaxHeight().background(one.ground).clickable(role = Role.Button) { close(); one.run() }
            .tagged(one.tag), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically)) {
            OneRow {
                Glyph(one.icon, tint = Color.White, size = 20.dp)
                Text(t(one.words), color = Color.White, style = Type.small.copy(fontWeight = FontWeight.Medium), maxLines = 1, softWrap = false)
            }
        }
    }
}

/** How wide each of the acts is. */
private val ACT = 76.dp
/** The part of the way that is enough, of the row's width or of the acts'. */
private const val PART = .4f
/** A flick is faster than this in a second, and has moved the row at least so far. */
private val QUICK = 900.dp
private val LEAST = 40.dp
/** How long a row waits out of sight for the computer to tell that it was put away. */
private const val STILL = 2_000L
