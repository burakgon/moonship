package com.bgnresearch.moonship

import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlin.math.abs
import kotlin.math.hypot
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

    companion object {
        /** A finger this near (dp) to where it began rests, and nothing moves. */
        const val REST = 7f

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

        /** How long until the next step: a pull of some two centimetres goes three times as fast as the speed chosen
         * in the key bar's settings. */
        fun pause(chosen: Int, x: Float, y: Float): Long {
            val far = max(abs(x), abs(y))
            return max(16, (chosen * max(0.34f, 1 - max(0f, far - 16) / 80)).toInt()).toLong()
        }
    }
}

/** The arrows in one key that is always in sight, beside the scrolling row. A drag goes that way at once and goes
 * on after the set delay, faster the further the finger is; back at the middle it rests. A tap on an edge is one
 * step, a tap on the middle opens the keys of full size ([expand]). */
@Composable
internal fun DirectionKey(target: PressTarget, expand: () -> Unit) {
    val density = LocalDensity.current
    val scale = density.fontScale.coerceIn(1f, 1.4f)
    val width = 56.dp * scale
    val height = 39.dp * scale
    val context = LocalContext.current
    // With animations turned off the dot stays put and nothing slides.
    val still = remember(context) { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    val scope = rememberCoroutineScope()
    var way by remember(target) { mutableStateOf<Way?>(null) }
    var pull by remember(target) { mutableStateOf(Offset.Zero) }
    var moved by remember(target) { mutableStateOf(false) }
    var going by remember(target) { mutableStateOf<Job?>(null) }
    fun stop() {
        going?.cancel()
        going = null
        way = null
        moved = false
        pull = Offset.Zero
    }
    DisposableEffect(target) { onDispose { going?.cancel() } }
    LaunchedEffect(target.enabled) { if (!target.enabled) stop() }
    fun dragged(x: Float, y: Float) {
        pull = Offset(x, y)
        val next = Way.of(x, y, way)
        if (next == null) {
            // Back at the middle it waits for another way.
            going?.cancel()
            way = null
            return
        }
        moved = true
        if (next == way) return
        going?.cancel()
        way = next
        if (!target.arrow(next.code)) return
        val layout = target.layout
        val chosen = if (next.vertical) layout.vertical else layout.horizontal
        going = scope.launch {
            delay(layout.delay.toLong())
            while (target.enabled && target.arrow(next.code, repeated = true)) delay(Way.pause(chosen, pull.x, pull.y))
        }
    }
    val names = Way.entries.associateWith { t(it.label) }
    val label = t(R.string.arrow_keys)
    val hint = t(R.string.arrow_keys_open)
    val held = names[way]
    Box(Modifier.size(width, 48.dp).testTag("arrow-pad").semantics {
        contentDescription = label
        role = Role.Button
        held?.let { stateDescription = it }
        onClick(hint) { if (target.enabled) expand(); target.enabled }
        customActions = Way.entries.map { side -> CustomAccessibilityAction(names.getValue(side)) { target.arrow(side.code) } }
    }.pointerInput(target) {
        awaitEachGesture {
            val down = awaitFirstDown()
            if (!target.enabled) return@awaitEachGesture
            down.consume()
            var lifted = false
            while (true) {
                val event = awaitPointerEvent()
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed) { lifted = true; break }
                val d = (change.position - down.position) / density.density
                dragged(d.x, d.y)
                change.consume()
            }
            if (lifted && !moved && target.enabled) {
                // Where the key was touched: its middle opens the keys of full size, an edge is one step.
                val top = (48.dp.toPx() - height.toPx()) / 2
                val x = down.position.x / width.toPx() - 0.5f
                val y = (down.position.y - top) / height.toPx() - 0.5f
                if (max(abs(x), abs(y)) <= 0.24f) expand()
                else target.arrow(if (abs(x) > abs(y)) (if (x < 0) TerminalKey.LEFT else TerminalKey.RIGHT)
                    else if (y < 0) TerminalKey.UP else TerminalKey.DOWN)
            }
            stop()
        }
    }, contentAlignment = Alignment.Center) {
        val enabled = target.enabled
        Box(Modifier.size(width, height).clip(RoundedCornerShape(11.dp))
            .background(if (way == null) ink.text.copy(alpha = .1f) else ink.tint.copy(alpha = .23f))
            .alpha(if (enabled) 1f else .5f), contentAlignment = Alignment.Center) {
            // Four small chevrons round the dot; the one of the way held is strong.
            val color = ink.text
            androidx.compose.foundation.Canvas(Modifier.size(width, height)) {
                val unit = 1.dp.toPx() * scale
                val stroke = androidx.compose.ui.graphics.drawscope.Stroke(1.9f * unit, cap = androidx.compose.ui.graphics.StrokeCap.Round,
                    join = androidx.compose.ui.graphics.StrokeJoin.Round)
                for (side in Way.entries) {
                    val strength = if (way == null) .7f else if (way == side) 1f else .25f
                    val tip = Offset(center.x + side.x * 20f * unit, center.y + side.y * 13.5f * unit)
                    // Arms 3.6 wide, 2.2 back from the tip, turned to face the way.
                    val back = Offset(-side.x * 2.2f * unit, -side.y * 2.2f * unit)
                    val across = Offset(side.y * 3.6f * unit, side.x * 3.6f * unit)
                    val path = androidx.compose.ui.graphics.Path().apply {
                        moveTo(tip.x + back.x + across.x, tip.y + back.y + across.y)
                        lineTo(tip.x, tip.y)
                        lineTo(tip.x + back.x - across.x, tip.y + back.y - across.y)
                    }
                    drawPath(path, color.copy(alpha = strength), style = stroke)
                }
            }
            // The dot follows the finger a little way, as a stick would.
            val far = max(1f, hypot(pull.x, pull.y))
            val reach = if (still) 0f else min(far * .3f, 6f * scale)
            Box(Modifier.offset { IntOffset((pull.x / far * reach).dp.roundToPx(), (pull.y / far * reach).dp.roundToPx()) }
                .size(7.dp * scale).clip(CircleShape)
                .background(ink.text.copy(alpha = if (way == null) .32f else .9f)))
        }
        // The finger covers the key: where it goes stands above the finger.
        val showing = way
        if (moved && showing != null) Callout(showing, pull)
    }
}

@Composable
private fun Callout(way: Way, pull: Offset) {
    val density = LocalDensity.current
    val offset = with(density) { IntOffset((pull.x * .35f).dp.roundToPx(), (-74f + min(0f, pull.y) * .9f).dp.roundToPx()) }
    Popup(alignment = Alignment.Center, offset = offset, properties = PopupProperties(focusable = false, clippingEnabled = false)) {
        Box(Modifier.size(56.dp).shadow(14.dp, RoundedCornerShape(17.dp), ambientColor = Color.Black.copy(alpha = .25f),
            spotColor = Color.Black.copy(alpha = .25f)).clip(RoundedCornerShape(17.dp)).background(ink.card)
            .border(.5.dp, ink.hairline, RoundedCornerShape(17.dp)).testTag("arrow-callout"), contentAlignment = Alignment.Center) {
            Glyph(way.arrow, tint = ink.text, size = 23.dp)
        }
    }
}
