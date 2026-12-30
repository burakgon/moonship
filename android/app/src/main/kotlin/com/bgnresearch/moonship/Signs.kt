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
    Star(emptyList(), listOf("M8 1.8c.5 3.6 2.6 5.7 6.2 6.2-3.6.5-5.7 2.6-6.2 6.2C7.5 10.6 5.4 8.5 1.8 8 5.4 7.5 7.5 5.4 8 1.8Z")),
    Prompt(listOf("m3.4 4.4 3.6 3.6-3.6 3.6", "M8.6 11.8h4")),
    Branch(listOf("M6.2 3.9a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M6.2 12.1a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z",
        "M13 5.2a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0Z", "M4.6 5.5v5", "M11.4 6.8c0 2.6-6.8 1.2-6.8 3.7")),
    Commit(listOf("M10.6 8a2.6 2.6 0 1 1-5.2 0a2.6 2.6 0 1 1 5.2 0Z", "M8 1.5v3.9", "M8 10.6v3.9")),
    Down(listOf("m4.8 6.6 3.2 3.2 3.2-3.2")),
    Check(listOf("M13.7 8a5.7 5.7 0 1 1-11.4 0a5.7 5.7 0 1 1 11.4 0Z", "m5.6 8.2 1.7 1.7 3.2-3.7")),
    Failed(listOf("M13.7 8a5.7 5.7 0 1 1-11.4 0a5.7 5.7 0 1 1 11.4 0Z", "M8 5v3.6"), listOf("M8.85 11a.85.85 0 1 1-1.7 0a.85.85 0 1 1 1.7 0Z")),
    /** A menu's value: it opens a list up or down. */
    UpDown(listOf("m5.4 6.4 2.6-2.6 2.6 2.6", "m5.4 9.6 2.6 2.6 2.6-2.6")),
    Refresh(listOf("M13 8a5 5 0 1 1-1.6-3.7", "M13 3v2.8h-2.8")),
    /** The browser's profile that keeps nothing: a hat over glasses. */
    Private(listOf("M1.6 7.6h12.8", "M7.1 11.3a2.1 2.1 0 1 1-4.2 0a2.1 2.1 0 1 1 4.2 0Z", "M13.1 11.3a2.1 2.1 0 1 1-4.2 0a2.1 2.1 0 1 1 4.2 0Z", "M7.1 11h1.8"), listOf("M4.6 3h6.8l1 4h-8.8Z")),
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
