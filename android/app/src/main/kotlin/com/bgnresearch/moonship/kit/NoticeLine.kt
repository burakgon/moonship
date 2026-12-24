package com.bgnresearch.moonship.kit

import android.view.accessibility.AccessibilityManager
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.prefs
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** One line over the foot for what was just done, with the way to take it back: "Marked done" and Undo. It asks nothing and goes by
 * itself. Where what it says is still to come (a tab that closes once the time is over) a ring shows what is [remaining], from 1 to
 * 0; it is read while drawing, so the line itself is not made anew. TalkBack hears it once, when it comes. The [other] thing that can
 * be done about it is offered by a long press. A finger on the line never reaches what lies under it. */
@Composable
internal fun NoticeLine(words: String, modifier: Modifier = Modifier, tag: String = "", remaining: (() -> Float)? = null, action: String? = null,
    failed: Boolean = false, actionTag: String = if (tag.isEmpty()) "" else "$tag-action", other: NoticeOther? = null, onOther: () -> Unit = {},
    onAction: () -> Unit = {}) {
    val shape = RoundedCornerShape(Measure.target / 2)
    var more by remember { mutableStateOf(false) }
    Box(modifier.widthIn(max = 520.dp).fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).shadow(3.dp, shape).background(Plane.field, shape).border(1.dp, Plane.line, shape)
            .tagged(tag).pointerInput(other) { detectTapGestures(onLongPress = { if (other != null) more = true }) }
            .padding(start = Measure.margin, end = if (action == null) Measure.margin else 8.dp), horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
            if (remaining != null) AtFirstLine(Type.row, Modifier.padding(top = LINE)) {
                val tint = ink.text
                Canvas(Modifier.size(16.dp.grown())) {
                    val pen = 2.dp.toPx()
                    val radius = (size.minDimension - pen) / 2
                    val from = center - Offset(radius, radius)
                    drawCircle(tint.copy(alpha = .16f), radius, style = Stroke(pen))
                    drawArc(tint, -90f, 360f * remaining().coerceIn(0f, 1f), false, from, Size(radius * 2, radius * 2), style = Stroke(pen, cap = StrokeCap.Round))
                }
            } else if (failed) AtFirstLine(Type.row, Modifier.padding(top = LINE)) { StatusGlyph(Status.Failed, size = 18.dp.grown(), silent = true) }
            LineWords(words, action, actionTag, onAction, Modifier.weight(1f), Modifier.tells(words, urgent = failed).then(if (other == null) Modifier
                else Modifier.semantics { customActions = listOf(CustomAccessibilityAction(other.words) { onOther(); true }) }))
        }
        if (other != null) MenuPopup(more, { more = false }) { group { item(other.words, tag = other.tag, danger = other.danger) { onOther() } } }
    }
}

/** Where [notices] are seen: one place for the whole app, over the foot of whatever page is open. */
@Composable
internal fun NoticeSlot(notices: Notices, modifier: Modifier = Modifier) {
    val still = prefs.reduceMotion
    val service = LocalContext.current.getSystemService(AccessibilityManager::class.java)
    val asked = LocalAccessibilityManager.current
    SideEffect {
        notices.stay = { action ->
            Notices.time(action, listening = service?.isTouchExplorationEnabled == true,
                asked = asked?.calculateRecommendedTimeoutMillis(Notices.usual(action), containsText = true, containsControls = action) ?: 0)
        }
    }
    val now = notices.shown
    LaunchedEffect(now) {
        if (now == null) return@LaunchedEffect
        withTimeoutOrNull(notices.left()) { snapshotFlow(now.still).first { !it } }
        if (notices.shown === now) notices.turn()
    }
    AnimatedContent(now, modifier, transitionSpec = {
        if (still) EnterTransition.None togetherWith ExitTransition.None
        else (fadeIn() + slideInVertically { it / 2 }) togetherWith (fadeOut() + slideOutVertically { it / 2 })
    }, contentAlignment = Alignment.BottomCenter, label = "notice") { notice ->
        if (notice == null) Box(Modifier.fillMaxWidth())
        else {
            var left by remember(notice) { mutableFloatStateOf(notices.remaining()) }
            if (notice.due != null) LaunchedEffect(notice) {
                // By the clock and not by an animation: it says a time, also where animations are off. Then once a second is enough.
                while (true) {
                    if (still) delay(1_000) else withFrameNanos {}
                    if (notices.shown === notice) left = notices.remaining()
                }
            }
            NoticeLine(notice.words, tag = notice.tag, remaining = if (notice.due == null) null else ({ left }), action = notice.action, failed = notice.failed,
                actionTag = notice.actionTag, other = notice.other, onOther = { if (notices.shown === notice) notices.press(other = true) },
                onAction = { if (notices.shown === notice) notices.press() })
        }
    }
}
