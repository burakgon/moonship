package com.bgnresearch.moonship.kit

import androidx.annotation.StringRes
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.Signal
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.prefs
import com.bgnresearch.moonship.t

/** What an agent, a tab or a run is doing. */
internal enum class Status(@param:StringRes val words: Int) {
    Working(R.string.kit_working),
    /** It waits for the person: a permission, a question. */
    Question(R.string.kit_waiting),
    Done(R.string.kit_done),
    /** It stands because its plan is used up, which is no failure. */
    Limit(R.string.kit_limit),
    Failed(R.string.kit_failed),
    /** It was put to sleep: nothing of it runs until it is woken. */
    Asleep(R.string.sleep_asleep),
    Waking(R.string.sleep_waking),
    Idle(0);

    companion object {
        /** The sign of what the list knows of a Terminal. */
        fun of(signal: Signal): Status = when (signal) {
            Signal.None -> Idle
            Signal.Asleep -> Asleep
            Signal.Waking -> Waking
            Signal.Working -> Working
            Signal.Waiting -> Question
            Signal.Done -> Done
            Signal.Plan, Signal.PlanNeedsYou -> Limit
            Signal.Failed -> Failed
        }
    }
}

/** A state in one small sign, the same in a row, a tab and a card. Its colour is the state's and never an ornament: a blue ring
 * while it works, amber while it waits for the person or for its plan, green once it is done, red where it failed. Asleep it has a
 * moon and on its way back a ring, both without a colour. TalkBack hears the state, unless the words beside it say it already
 * ([silent]). A state of nothing keeps its room and says nothing. */
@Composable
internal fun StatusGlyph(status: Status, modifier: Modifier = Modifier, size: Dp = 20.dp, silent: Boolean = false) {
    if (status == Status.Idle) {
        Spacer(modifier.size(size))
        return
    }
    val words = t(status.words)
    val mark = if (silent) modifier else modifier.semantics { contentDescription = words }
    when (status) {
        Status.Working -> return TurningRing(mark, size)
        Status.Waking -> return TurningRing(mark, size, tint = ink.muted)
        Status.Asleep -> return Glyph(G.Moon, mark, tint = ink.muted, size = size)
        else -> {}
    }
    val colour = when (status) {
        Status.Done -> ink.good
        Status.Failed -> ink.danger
        else -> ink.warning
    }
    Spacer(mark.size(size).drawWithCache {
        val inside = when (status) {
            Status.Question -> "M6.1 6.35a1.95 1.95 0 1 1 3 1.65c-.78.45-1.1.8-1.1 1.45"
            Status.Done -> "m5.25 8.2 1.9 1.9 3.6-4.15"
            Status.Limit -> "M8 4.5V8l2.35 1.5"
            else -> "M8 4.6v4"
        }.let { PathParser().parsePathString(it).toPath() }
        val factor = this.size.minDimension / 16
        val middle = Offset(8f, 8f)
        val pen = Stroke(1.4f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                when (status) {
                    Status.Question, Status.Failed -> {
                        val sign = if (status == Status.Question) Color.Black else Color.White
                        drawCircle(colour, 7.1f, middle)
                        drawPath(inside, sign, style = pen)
                        drawCircle(sign, .92f, Offset(8f, 11.45f))
                    }
                    else -> {
                        drawCircle(colour, 6.4f, middle, style = pen)
                        drawPath(inside, colour, style = pen)
                    }
                }
            }
        }
    })
}

/** A faint ring that fills: how much of something is done, from 0 to 1. */
@Composable
internal fun PartRing(part: Float, modifier: Modifier = Modifier, size: Dp = 20.dp, tint: Color = Brand.blue, track: Color = ink.text.copy(alpha = .16f)) {
    val now by animateFloatAsState(part.coerceIn(0f, 1f), if (prefs.reduceMotion) snap() else tween(250), label = "part")
    Canvas(modifier.size(size)) {
        val pen = min(2.dp, size * .12f).toPx()
        val radius = this.size.minDimension * 7.1f / 16 - pen / 2
        drawCircle(track, radius, style = Stroke(pen))
        if (now > 0) drawArc(tint, -90f, 360 * now, false, center - Offset(radius, radius), Size(radius * 2, radius * 2), style = Stroke(pen, cap = StrokeCap.Round))
    }
}

/** A faint ring with a part of it turning: at work, being read, being reached. It stands still where the system was asked for less
 * motion. */
@Composable
internal fun TurningRing(modifier: Modifier = Modifier, size: Dp = 20.dp, tint: Color = Brand.blue, track: Color = ink.text.copy(alpha = .16f),
    still: Boolean = prefs.reduceMotion) {
    val turn = if (still) null else rememberInfiniteTransition(label = "ring")
        .animateFloat(0f, 360f, infiniteRepeatable(tween(1_100, easing = LinearEasing)), label = "turn")
    Canvas(modifier.size(size)) {
        val pen = min(2.dp, size * .12f).toPx()
        // As wide outside as the round signs it stands among.
        val radius = this.size.minDimension * 7.1f / 16 - pen / 2
        val from = center - Offset(radius, radius)
        drawCircle(track, radius, style = Stroke(pen))
        drawArc(tint, (turn?.value ?: 0f) - 50, 108f, false, from, Size(radius * 2, radius * 2), style = Stroke(pen, cap = StrokeCap.Round))
    }
}
