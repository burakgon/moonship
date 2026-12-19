package com.bgnresearch.moonship

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The mock-up's own signs, on a 16-unit square with a 1.35 stroke, where
 * Lucide has no equal: the list's states, the strip's tabs and Changes. */
internal enum class S(val stroke: List<String>, val fill: List<String> = emptyList()) {
    Devices(listOf("M3.3 3.2h6a1.5 1.5 0 0 1 1.5 1.5v3.8a1.5 1.5 0 0 1-1.5 1.5h-6a1.5 1.5 0 0 1-1.5-1.5V4.7a1.5 1.5 0 0 1 1.5-1.5Z",
        "M4.2 12.8h4", "M11.4 6h1.6a1.2 1.2 0 0 1 1.2 1.2v4.6a1.2 1.2 0 0 1-1.2 1.2h-1.6a1.2 1.2 0 0 1-1.2-1.2V7.2a1.2 1.2 0 0 1 1.2-1.2Z")),
    Gear(listOf("M3 5h5.5M11.5 5H13M3 11h1.5M7.5 11H13", "M11.5 5a1.5 1.5 0 1 1-3 0a1.5 1.5 0 1 1 3 0Z",
        "M7.5 11a1.5 1.5 0 1 1-3 0a1.5 1.5 0 1 1 3 0Z")),
    Star(emptyList(), listOf("M8 1.8c.5 3.6 2.6 5.7 6.2 6.2-3.6.5-5.7 2.6-6.2 6.2C7.5 10.6 5.4 8.5 1.8 8 5.4 7.5 7.5 5.4 8 1.8Z")),
    Prompt(listOf("m3.4 4.4 3.6 3.6-3.6 3.6", "M8.6 11.8h4")),
    Chat(listOf("M5 2.8C3.3 2.8 2.2 3.9 2.2 5.6V8.4C2.2 10 3.2 11 4.6 11.1V13.2L7.4 11.2H11C12.7 11.2 13.8 10.1 13.8 8.4V5.6C13.8 3.9 12.7 2.8 11 2.8Z")),
    Globe(listOf("M13.6 8a5.6 5.6 0 1 1-11.2 0a5.6 5.6 0 1 1 11.2 0Z", "M2.4 8h11.2",
        "M8 2.4c3.6 3.6 3.6 7.6 0 11.2", "M8 2.4c-3.6 3.6-3.6 7.6 0 11.2")),
    Branch(listOf("M6.2 3.9a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M6.2 12.1a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z",
        "M13 5.2a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M4.6 5.5v5", "M11.4 6.8c0 2.6-6.8 1.2-6.8 3.7")),
    PullRequest(listOf("M6.2 3.9a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M6.2 12.1a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z",
        "M13 12.1a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M4.6 5.5v5", "M11.4 10.5V6.3c0-1-.6-1.6-1.6-1.6H8",
        "M9.6 3 7.9 4.7l1.7 1.7")),
    Commit(listOf("M10.6 8a2.6 2.6 0 1 1-5.2 0a2.6 2.6 0 1 1 5.2 0Z", "M8 1.5v3.9", "M8 10.6v3.9")),
    Down(listOf("m4.8 6.6 3.2 3.2 3.2-3.2")),
    Check(listOf("M13.7 8a5.7 5.7 0 1 1-11.4 0a5.7 5.7 0 1 1 11.4 0Z", "m5.6 8.2 1.7 1.7 3.2-3.7")),
    Failed(listOf("M13.7 8a5.7 5.7 0 1 1-11.4 0a5.7 5.7 0 1 1 11.4 0Z", "M8 5v3.6"), listOf("M8.85 11a.85.85 0 1 1-1.7 0a.85.85 0 1 1 1.7 0Z")),
    More(emptyList(), listOf("M5 8a1.2 1.2 0 1 1-2.4 0a1.2 1.2 0 1 1 2.4 0Z", "M9.2 8a1.2 1.2 0 1 1-2.4 0a1.2 1.2 0 1 1 2.4 0Z",
        "M13.4 8a1.2 1.2 0 1 1-2.4 0a1.2 1.2 0 1 1 2.4 0Z")),
    Plus(listOf("M8 3.2v9.6", "M3.2 8h9.6")),
    /** Scheduled tasks: a clock. */
    Clock(listOf("M14 8a6 6 0 1 1-12 0a6 6 0 1 1 12 0Z", "M8 4.8V8l2.2 1.4")),
    /** Issues: a ring with a dot, as GitHub marks an open one. */
    Issue(listOf("M14 8a6 6 0 1 1-12 0a6 6 0 1 1 12 0Z"), listOf("M9.4 8a1.4 1.4 0 1 1-2.8 0a1.4 1.4 0 1 1 2.8 0Z")),
    Search(listOf("M11.2 7.1a4.1 4.1 0 1 1-8.2 0a4.1 4.1 0 1 1 8.2 0Z", "M10.2 10.2 13.2 13.2")),
    Back(listOf("m9.4 4.8-3.2 3.2 3.2 3.2")),
    /** A menu's value: it opens a list up or down. */
    UpDown(listOf("m5.4 6.4 2.6-2.6 2.6 2.6", "m5.4 9.6 2.6 2.6 2.6-2.6")),
    Refresh(listOf("M13 8a5 5 0 1 1-1.6-3.7", "M13 3v2.8h-2.8")),
    Panel(listOf("M4.6 3h6.8a2.4 2.4 0 0 1 2.4 2.4v5.2a2.4 2.4 0 0 1-2.4 2.4H4.6a2.4 2.4 0 0 1-2.4-2.4V5.4A2.4 2.4 0 0 1 4.6 3Z", "M9.6 3v10")),
}

@Composable
internal fun Sign(sign: S, modifier: Modifier = Modifier, tint: Color = ink.text, size: Dp = 16.dp) {
    Spacer(modifier.size(size).drawWithCache {
        val lines = sign.stroke.map { PathParser().parsePathString(it).toPath() }
        val shapes = sign.fill.map { PathParser().parsePathString(it).toPath() }
        val factor = this.size.minDimension / 16f
        val pen = Stroke(width = 1.35f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                for (path in lines) drawPath(path, tint, style = pen)
                for (path in shapes) drawPath(path, tint, style = Fill)
            }
        }
    })
}

/** Waiting for you: an amber disc with a dark question mark. */
@Composable
internal fun AskSign(modifier: Modifier = Modifier, size: Dp = 20.dp) {
    val amber = ink.warning
    Spacer(modifier.size(size).drawWithCache {
        val hook = PathParser().parsePathString("M6.3 6.5a1.75 1.75 0 1 1 2.7 1.5c-.7.4-1 .7-1 1.3").toPath()
        val factor = this.size.minDimension / 16f
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                drawCircle(amber, 6.3f, Offset(8f, 8f))
                drawPath(hook, Color.Black, style = Stroke(1.35f, cap = StrokeCap.Round, join = StrokeJoin.Round))
                drawCircle(Color.Black, .85f, Offset(8f, 11.2f))
            }
        }
    })
}

/** Working: a faint ring with a turning quarter in Moonship's blue. */
@Composable
internal fun WorkSign(modifier: Modifier = Modifier, size: Dp = 20.dp, still: Boolean = prefs.reduceMotion) {
    val track = ink.hairline
    val blue = if (ink.dark) Color(0xFF4F7DFF) else Color(0xFF2F62F0)
    val turn = if (still) 0f else {
        val spin = rememberInfiniteTransition(label = "work")
        val angle by spin.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart), label = "turn")
        angle
    }
    Canvas(modifier.size(size)) {
        val factor = this.size.minDimension / 16f
        val width = 1.6f * factor
        val inset = 2.4f * factor
        val box = Size(this.size.width - 2 * inset, this.size.height - 2 * inset)
        drawArc(track, 0f, 360f, false, Offset(inset, inset), box, style = Stroke(width))
        drawArc(blue, turn - 90f, 90f, false, Offset(inset, inset), box, style = Stroke(width, cap = StrokeCap.Round))
    }
}
