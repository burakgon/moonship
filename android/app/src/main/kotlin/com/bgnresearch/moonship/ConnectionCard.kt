package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

@Composable
internal fun ConnectionCard(host: Computer) {
    val health = host.health
    val context = LocalContext.current
    var showing by remember(host) { mutableStateOf(false) }
    var copied by remember(host) { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(2_500)
            copied = false
        }
    }
    Group {
        if (health.samples.size >= 2) {
            RoundTrips(health)
            Rule(0.dp)
        }
        Detail(t(R.string.events_history), Modifier.testTag("connection-history"), icon = G.Clock3,
            subtitle = health.events.lastOrNull()?.let { t(it.kind.title) }) { showing = true }
        Rule()
        Detail(t(if (copied) R.string.events_copied else R.string.events_copy),
            Modifier.testTag("copy-diagnostics"), subtitle = t(R.string.events_copy_hint),
            icon = if (copied) G.Check else G.Copy, hint = false) {
            context.copy(host.diagnostics())
            copied = true
        }
    }
    if (showing) History(host) { showing = false }
}

@Composable
private fun RoundTrips(health: Health) {
    val accent = ink.tint
    val data = health.samples
    val top = data.max().coerceAtLeast(1.0)
    Column(Modifier.padding(17.dp).semantics(mergeDescendants = true) {}) {
        Section(t(R.string.events_trip, data.size))
        Canvas(Modifier.fillMaxWidth().height(72.dp).padding(vertical = 11.dp, horizontal = 3.dp)) {
            val path = Path()
            var end = Offset.Zero
            data.forEachIndexed { i, v ->
                end = Offset(size.width * i / data.lastIndex, size.height * (1f - (v / top).toFloat()))
                if (i == 0) path.moveTo(end.x, end.y) else path.lineTo(end.x, end.y)
            }
            drawPath(path, accent, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
            drawCircle(accent, radius = 3.dp.toPx(), center = end)
            path.lineTo(size.width, size.height)
            path.lineTo(0f, size.height)
            path.close()
            drawPath(path, accent.copy(alpha = 0.12f))
        }
        CopyText(t(R.string.events_trip_summary, health.percentile(50), health.percentile(95)))
    }
}

@Composable
private fun History(host: Computer, dismiss: () -> Unit) {
    val events = host.health.events
    val now by produceState(SystemClock.elapsedRealtime(), host) {
        while (true) {
            value = SystemClock.elapsedRealtime()
            delay(5_000)
        }
    }
    Sheet(t(R.string.events_history), dismiss) {
        Section(t(R.string.events_elapsed))
        if (events.isEmpty()) CopyText(t(R.string.events_empty))
        else Group {
            events.asReversed().forEachIndexed { index, event ->
                if (index > 0) Rule()
                val icon = when (event.kind) {
                    LinkEvent.Resumed, LinkEvent.GridReady, LinkEvent.Verified, LinkEvent.ViewerRepaired -> G.CircleCheck
                    LinkEvent.LinkClosed, LinkEvent.LinkTimeout, LinkEvent.VerificationFailed -> G.WifiOff
                    LinkEvent.Uncertain, LinkEvent.Unsent, LinkEvent.InputTimeout -> G.KeyboardOff
                    LinkEvent.ManualRefresh, LinkEvent.ListRetry, LinkEvent.Verifying -> G.RefreshCw
                    else -> G.Activity
                }
                val tone = when (icon) {
                    G.CircleCheck -> ink.good
                    G.WifiOff, G.KeyboardOff -> ink.warning
                    else -> ink.tint
                }
                val values = listOfNotNull(event.transport.name, t(R.string.events_age, event.secondsAgo(now)),
                    event.duration?.let { t(R.string.time_ms, it) })
                Detail(t(event.kind.title), Modifier.testTag("history-event-$index").semantics(mergeDescendants = true) {},
                    icon = icon, tone = tone, subtitle = values.joinToString(" · "))
            }
        }
        CopyText(t(R.string.events_private))
    }
}
