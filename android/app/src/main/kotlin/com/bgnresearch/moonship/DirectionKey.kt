package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** One of the four ways of the direction key, with the key it sends. */
internal enum class Way(val code: Int, val x: Int, val y: Int, val arrow: G, val label: Int) {
    Left(TerminalKey.LEFT, -1, 0, G.ArrowLeft, R.string.terminal_left),
    Right(TerminalKey.RIGHT, 1, 0, G.ArrowRight, R.string.terminal_right),
    Up(TerminalKey.UP, 0, -1, G.ArrowUp, R.string.terminal_up),
    Down(TerminalKey.DOWN, 0, 1, G.ArrowDown, R.string.terminal_down);

    val vertical get() = y != 0
    /** How far the upper key of the four is turned to be this one. */
    val turn get() = if (vertical) (if (y < 0) 0f else 180f) else (if (x > 0) 90f else 270f)

    companion object {
        /** A finger this near (dp) to where it began rests, and nothing moves. */
        const val REST = 7f
        /** A tap slips so far (dp), and is one still. */
        const val SLIP = 12f
        /** Sideways it goes once the finger stayed as long (ms). One that swipes over the keys beside this one, or a tap that slipped, means no arrow: with a left one on an
         * empty line Claude Code leaves its conversation. */
        const val SURE = 120L

        /** Which way a pull (dp) goes. It keeps the way it has until another is clearly meant,
         * so that a slanted finger does not waver. */
        fun of(x: Float, y: Float, now: Way? = null): Way? {
            val across = abs(x)
            val along = abs(y)
            if (max(across, along) < REST) return null
            val (a, b) = when {
                now == null -> across to along
                now.vertical -> across to along * 1.3f
                else -> across * 1.3f to along
            }
            return if (a > b) (if (x < 0) Left else Right) else (if (y < 0) Up else Down)
        }

        /** The edge under a finger, measured from the middle of a key that is taken as 56 by 44, whatever its size on the screen. The middle
         * is an ellipse of 12 by 8: small, but worth more than its size, since a miss there would send an arrow nobody asked for. */
        fun at(x: Float, y: Float): Way? {
            if ((x / 12) * (x / 12) + (y / 8) * (y / 8) <= 1) return null
            return if (abs(x) / 28 > abs(y) / 22) (if (x < 0) Left else Right) else (if (y < 0) Up else Down)
        }

        /** How long until the next step: a pull of some two centimetres goes three times as fast as the speed chosen
         * in the key bar's settings. */
        fun pause(chosen: Int, x: Float, y: Float): Long {
            val far = max(abs(x), abs(y))
            return max(16, (chosen * max(0.34f, 1 - max(0f, far - 16) / 80)).toInt()).toLong()
        }
    }
}

/** The arrows in one key that is always in sight. A drag goes that way at once, sideways once it is sure that it was meant, and goes on after the set delay, faster
 * the further the finger is; back at the middle it rests. A tap on an edge is one step, and goes on while it is held. A tap on the middle opens the four
 * arrows in the keys' place ([toggle]); while they are [open] a tap anywhere on it closes them. */
@Composable
internal fun DirectionKey(target: PressTarget, open: Boolean, resting: Boolean, toggle: () -> Unit) {
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val opened by rememberUpdatedState(open)
    /** Where it goes now, once it goes. */
    var way by remember(target) { mutableStateOf<Way?>(null) }
    /** The edge the finger came down on. */
    var edge by remember(target) { mutableStateOf<Way?>(null) }
    var pull by remember(target) { mutableStateOf(Offset.Zero) }
    /** A held edge counts from the middle of the key, a drag from where it began. */
    var origin by remember(target) { mutableStateOf(Offset.Zero) }
    var touched by remember(target) { mutableStateOf(false) }
    var moved by remember(target) { mutableStateOf(false) }
    /** It was pulled sideways, and nobody knows yet whether that was meant. */
    var doubts by remember(target) { mutableStateOf(false) }
    var going by remember(target) { mutableStateOf<Job?>(null) }
    fun stop() {
        going?.cancel()
        going = null
        way = null
        edge = null
        origin = Offset.Zero
        touched = false
        moved = false
        doubts = false
        pull = Offset.Zero
    }
    DisposableEffect(target) { onDispose { going?.cancel() } }
    LaunchedEffect(target.enabled) { if (!target.enabled) stop() }
    /** That way now, then on after [after] ms, at the pace of the pull. */
    fun go(next: Way, after: Long) {
        going?.cancel()
        way = next
        edge = null
        moved = true
        doubts = false
        if (!target.arrow(next.code)) return
        val layout = target.layout
        val chosen = if (next.vertical) layout.vertical else layout.horizontal
        going = scope.launch {
            delay(max(after, Way.pause(chosen, pull.x, pull.y)))
            while (target.enabled && target.arrow(next.code, repeated = true)) delay(Way.pause(chosen, pull.x, pull.y))
        }
    }
    /** Down on an edge and held there: after the set delay it goes that way, as if pulled from the middle. [side] is the edge at [place]. */
    fun land(place: Offset, side: Way?) {
        edge = side
        touched = true
        val held = side ?: return
        going = scope.launch {
            delay(target.layout.delay.toLong())
            if (!target.enabled) return@launch
            origin = place
            pull = place
            go(held, after = 0)
        }
    }
    fun dragged(x: Float, y: Float) {
        pull = Offset(origin.x + x, origin.y + y)
        val next = Way.of(pull.x, pull.y, way)
        if (next == null) {
            // Back at the middle it waits for another way.
            if (moved) {
                going?.cancel()
                way = null
                doubts = false
            }
            return
        }
        if (next == way) return
        // Up and down at once, and from one side to the other.
        if (next.vertical || way?.vertical == false) return go(next, after = target.layout.delay.toLong())
        if (doubts || abs(pull.x) < Way.SLIP) return
        going?.cancel()
        edge = null
        doubts = true
        going = scope.launch {
            delay(Way.SURE)
            doubts = false
            if (target.enabled) Way.of(pull.x, pull.y, way)?.let { go(it, after = target.layout.delay.toLong()) }
        }
    }
    val names = Way.entries.associateWith { t(it.label) }
    val label = t(R.string.arrow_keys)
    val hint = t(if (open) R.string.arrow_keys_close else R.string.arrow_keys_open)
    val held = names[way]
    Box(Modifier.width(PIECE).fillMaxHeight().testTag("arrow-pad").semantics {
        contentDescription = label
        role = Role.Button
        selected = open
        if (!target.enabled) disabled()
        held?.let { stateDescription = it }
        onClick(hint) { if (target.enabled) toggle(); target.enabled }
        customActions = Way.entries.map { side -> CustomAccessibilityAction(names.getValue(side)) { target.arrow(side.code) } }
    }.pointerInput(target) {
        awaitEachGesture {
            val down = awaitFirstDown()
            if (!target.enabled) return@awaitEachGesture
            down.consume()
            val place = (down.position - Offset(size.width / 2f, size.height / 2f)) / density.density
            // Open, it has no edges: a tap anywhere closes the arrows.
            val at = if (opened) null else Way.at(place.x * 56 / size.width.toDp().value, place.y * 44 / size.height.toDp().value)
            land(place, at)
            var lifted = false
            var far = 0f
            while (true) {
                val event = awaitPointerEvent()
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed) { lifted = true; break }
                val d = (change.position - down.position) / density.density
                far = max(abs(d.x), abs(d.y))
                dragged(d.x, d.y)
                change.consume()
            }
            // Let go of before it went: an edge is one step, the middle opens the arrows or puts them away.
            val tapped = lifted && touched && !moved && far < Way.SLIP && target.enabled
            val side = edge
            stop()
            if (tapped) { if (side != null) target.arrow(side.code) else toggle() }
        }
    }, contentAlignment = Alignment.Center) {
        Spacer(Modifier.size(34.dp).lit(touched || open))
        PadSign(way ?: edge, Modifier.alpha(if (resting) RESTING else 1f))
        // The finger covers the key: where it goes stands above the finger.
        way?.let { Callout(it, pull) }
    }
}

/** Four keys round a middle, as on a game's controller; the one of the way it goes is filled. */
@Composable
private fun PadSign(way: Way?, modifier: Modifier) {
    val tint = ink.text
    Spacer(modifier.size(25.dp.grown()).drawWithCache {
        // The upper one; the others are the same, turned about the middle.
        val petal = PathParser().parsePathString(
            "M10.3 2h3.4A1.2 1.2 0 0 1 14.9 3.2v3.4a1.2 1.2 0 0 1-.35.85L12.75 9.25a1.06 1.06 0 0 1-1.5 0L9.45 7.45A1.2 1.2 0 0 1 9.1 6.6V3.2A1.2 1.2 0 0 1 10.3 2Z").toPath()
        val factor = size.minDimension / 24f
        val line = Stroke(1.55f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                for (side in Way.entries) rotate(side.turn, Offset(12f, 12f)) {
                    drawPath(petal, tint, style = line)
                    if (side == way) drawPath(petal, tint, style = Fill)
                }
            }
        }
    })
}

@Composable
private fun Callout(way: Way, pull: Offset) {
    val density = LocalDensity.current
    val offset = with(density) { IntOffset((pull.x * .35f).dp.roundToPx(), (-74f + min(0f, pull.y) * .9f).dp.roundToPx()) }
    Popup(alignment = Alignment.Center, offset = offset, properties = PopupProperties(focusable = false, clippingEnabled = false)) {
        Box(Modifier.size(56.dp).shadow(6.dp, CircleShape).background(Plane.field, CircleShape).border(1.dp, Plane.line, CircleShape)
            .testTag("arrow-callout"), contentAlignment = Alignment.Center) {
            Glyph(way.arrow, tint = ink.text, size = 24.dp)
        }
    }
}
