package com.bgnresearch.moonship

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.terminal.TerminalDirection

/** Only a gesture on the selected, single visible pane may borrow a
 * read-only screen. The stream has no input, focus or size claim. */
internal class PaneSlide(
    val source: Target, val destination: Session, val direction: TerminalDirection, val plan: PanePlan,
) {
    private val host = source.host
    private val rows = host.sidebar.rows
    private val client = host.bridge
    val current get() = source.selected && host.visible && host.bridge === client &&
        host.group?.ids?.singleOrNull() == source.id && host.sidebar.rows == rows &&
        !destination.closing && host.sessions[destination.id] === destination
    val across = direction == TerminalDirection.LEFT || direction == TerminalDirection.RIGHT
    val sign = if (direction == TerminalDirection.LEFT || direction == TerminalDirection.UP) 1f else -1f
    val icon = when (direction) {
        TerminalDirection.LEFT -> G.ArrowLeft
        TerminalDirection.RIGHT -> G.ArrowRight
        TerminalDirection.UP -> G.ArrowUp
        TerminalDirection.DOWN -> G.ArrowDown
    }
}

@Composable
internal fun BoxScope.SlidePreview(slide: PaneSlide, motion: Motion) {
    if (!slide.current) return
    val reduced = prefs.reduceMotion
    val target = slide.destination
    if (!reduced) {
        Box(Modifier.fillMaxSize().graphicsLayer {
            val distance = (motion.fraction - 1f) * slide.sign
            translationX = if (slide.across) distance * size.width else 0f
            translationY = if (!slide.across) distance * size.height else 0f
        }.clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
            if (target.screen != null) Thumbnail(target, Modifier.fillMaxSize(), rounded = false) {}
            else Glyph(G.Terminal, tint = ink.quiet, size = 32.dp)
        }
        val edge = ink.hairline
        Canvas(Modifier.fillMaxSize()) {
            val cut = if (slide.sign > 0f) motion.fraction else 1f - motion.fraction
            if (slide.across) {
                val x = size.width * cut
                drawLine(edge, Offset(x, 0f), Offset(x, size.height), 4.dp.toPx())
            } else {
                val y = size.height * cut
                drawLine(edge, Offset(0f, y), Offset(size.width, y), 4.dp.toPx())
            }
        }
    }
    val shape = RoundedCornerShape(22.dp)
    val indicator = ink.tint
    val quiet = ink.quiet
    Row(
        Modifier.align(Alignment.BottomCenter).padding(12.dp).widthIn(max = 310.dp).testTag("pane-slide")
            .shadow(8.dp, shape).clip(shape).background(ink.raised).border(1.dp, ink.hairline, shape)
            .padding(horizontal = 13.dp, vertical = 9.dp),
        horizontalArrangement = Arrangement.spacedBy(11.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Canvas(Modifier.size(70.dp, 44.dp).testTag("pane-map")) {
            val boxes = slide.plan.cells
            val width = boxes.values.maxOf { it.right }.coerceAtLeast(1f)
            val height = boxes.values.maxOf { it.bottom }.coerceAtLeast(1f)
            fun frame(rect: Rect): Rect {
                val box = Rect(rect.left / width * size.width, rect.top / height * size.height,
                    rect.right / width * size.width, rect.bottom / height * size.height)
                return box.deflate(minOf(1.6.dp.toPx(), box.minDimension * .19f))
            }
            val progress = if (reduced) 1f else motion.fraction
            val corner = CornerRadius(3.dp.toPx())
            for ((id, cell) in boxes) {
                val box = frame(cell)
                val fill = when (id) {
                    slide.source.id -> indicator.copy(alpha = .16f + .65f * (1f - progress))
                    target.id -> indicator.copy(alpha = .16f + .65f * progress)
                    else -> quiet.copy(alpha = .18f)
                }
                drawRoundRect(fill, box.topLeft, box.size, corner)
            }
            val place = lerp(frame(boxes.getValue(slide.source.id)), frame(boxes.getValue(target.id)), progress)
            drawRoundRect(indicator, place.topLeft, place.size, corner, style = Stroke(1.3.dp.toPx()))
        }
        Column(Modifier.weight(1f, fill = false)) {
            Text(visibleText(slide.source.session.tabTitle), color = ink.muted, maxLines = 1,
                fontSize = 12.sp, lineHeight = 16.sp, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Glyph(slide.icon, size = 18.dp)
                Text(visibleText(target.tabTitle), Modifier.padding(start = 4.dp), maxLines = 1,
                    fontWeight = FontWeight.SemiBold, fontSize = 14.sp, lineHeight = 18.sp,
                    overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
