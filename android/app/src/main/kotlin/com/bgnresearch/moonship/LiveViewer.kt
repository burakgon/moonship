package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.VideoQuality

/** Only the framing survives a new capture. Input mode, text, pointer and
 * command menus are owned by a single grant and disappear on interruption. */
internal class LiveTools {
    var pad by mutableStateOf<Boolean?>(null)
    var typing by mutableStateOf(false)
    var drag by mutableStateOf(false)
    var keys by mutableStateOf(false)
    var draft by mutableStateOf("")
    val pointer = ScreenPointer()
}

@Composable
internal fun LiveViewer(playback: LivePlayback, dismiss: () -> Unit) {
    val input = playback.input
    val tools = remember(input) { LiveTools() }
    var framing by remember { mutableStateOf(LiveFraming()) }
    var options by remember { mutableStateOf(false) }
    var hidden by remember(input) { mutableStateOf(false) }
    val minimal = hidden && playback.live && playback.notice == null
    val density = LocalDensity.current
    val fold = LocalFold.current
    var origin by remember { mutableStateOf(Offset.Zero) }

    if (!playback.available) {
        LaunchedEffect(Unit) { dismiss() }
        return
    }
    BackHandler(minimal || tools.typing) {
        if (minimal) hidden = false else tools.typing = false
    }
    if (minimal) CinemaBars()
    LaunchedEffect(playback.live, playback.notice) {
        if (!playback.live || playback.notice != null) hidden = false
    }
    fun hide() {
        options = false
        tools.typing = false
        tools.keys = false
        hidden = true
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black)
        .onGloballyPositioned { origin = it.positionInWindow() }) {
        val gap = fold?.let {
            val vertical = it.orientation == FoldingFeature.Orientation.VERTICAL
            val bounds = it.bounds
            val start = if (vertical) bounds.left - origin.x else bounds.top - origin.y
            val end = if (vertical) bounds.right - origin.x else bounds.bottom - origin.y
            Fold(vertical, start / density.density, end / density.density)
        }
        val deck = LiveDeck(maxWidth.value, maxHeight.value, gap, input != null, tools.pad, tools.typing, minimal)
        Box(Modifier.area(deck.picture).testTag("live-picture")) {
            Column(Modifier.fillMaxSize()) {
                if (!minimal) TopBar(playback, dismiss) { options = true }
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    LiveCanvas(playback, tools.pointer, framing, deck.trackpad, tools.drag, Modifier.fillMaxSize()) {
                        if (playback.live && input == null) hidden = !hidden
                    }
                    if (!playback.live) Loading(playback, dismiss)
                }
                if (playback.live && !minimal && deck.tools == null) {
                    if (tools.typing && input != null) LiveKeyboard(input, tools)
                    LiveButtons(playback, tools, pad = false)
                }
            }
            if (minimal) FloatingLive(playback) { hidden = false }
        }
        deck.tools?.let { side ->
            Column(Modifier.area(side).testTag("live-deck").background(ink.base), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    when {
                        input != null && tools.typing -> LiveKeyboard(input, tools)
                        input != null && deck.trackpad -> LivePad(playback, input, tools)
                        else -> Inspector(playback, { options = true }, { framing = LiveFraming() }, ::hide)
                    }
                }
                if (playback.live) LiveButtons(playback, tools, deck.trackpad)
            }
        }
    }
    if (options) Options(playback, { options = false }, { framing = LiveFraming(it) }, ::hide)
    if (tools.keys && input != null) LiveKeys(input) { tools.keys = false }
}

private fun Modifier.area(region: LiveRegion) = absoluteOffset(region.x.dp, region.y.dp)
    .size(region.width.dp, region.height.dp)

/** The system's bars go out of sight, and come back for a moment by a swipe over an edge. */
@Composable
internal fun CinemaBars() {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(window) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        val old = controller.systemBarsBehavior
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
        onDispose {
            controller.show(WindowInsetsCompat.Type.systemBars())
            controller.systemBarsBehavior = old
        }
    }
}

@Composable
private fun TopBar(playback: LivePlayback, dismiss: () -> Unit, options: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Tool(G.X, t(R.string.close), Modifier.testTag("live-close"), color = ink.text, onClick = dismiss)
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(playback.source.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Statistics(playback, compact = true)
        }
        Tool(G.SlidersHorizontal, t(R.string.options), Modifier.testTag("live-options"), color = ink.text, onClick = options)
    }
}

@Composable
private fun Statistics(playback: LivePlayback, compact: Boolean = false) {
    val header = playback.header ?: return
    val stats = listOfNotNull(
        "${header.width}×${header.height}",
        playback.framesPerSecond?.let { t(R.string.live_fps, it) },
        playback.latency?.let { if (compact) t(R.string.time_ms, it) else t(R.string.live_control_latency, it) },
    ).joinToString(" · ")
    Text(stats, Modifier.testTag("live-stats"), color = ink.muted, fontFamily = FontFamily.Monospace,
        style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center, maxLines = if (compact) 1 else 2, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun Loading(playback: LivePlayback, dismiss: () -> Unit) {
    val issue = playback.problem
    if (issue != null) {
        Column(Modifier.widthIn(max = 380.dp).verticalScroll(rememberScrollState()).padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Glyph(G.CirclePause, size = 42.dp)
            Text(t(R.string.live_paused), style = MaterialTheme.typography.titleLarge)
            CopyText(t(R.string.live_pause_note))
            CopyText(t(issue.message()))
            Action(t(R.string.live_resume), Modifier.testTag("live-resume"), icon = G.Play) { playback.play() }
            Action(t(R.string.live_choose), icon = G.AppWindow, secondary = true, onClick = dismiss)
        }
    } else {
        Row(Modifier.testTag("live-wait").padding(12.dp).clip(RoundedCornerShape(24.dp))
            .background(ink.raised.copy(alpha = .92f)).padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            CircularProgressIndicator(Modifier.size(19.dp), strokeWidth = 2.dp)
            Text(t(if (playback.picture == null) R.string.connecting else R.string.live_frozen))
        }
    }
}

@Composable
private fun Inspector(playback: LivePlayback, quality: () -> Unit, fit: () -> Unit, hide: () -> Unit) {
    Column(Modifier.widthIn(max = 460.dp).verticalScroll(rememberScrollState()).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            val source = playback.source
            Detail(source.name.take(120), subtitle = source.title.take(180), icon = source.kind.icon)
            Rule()
            Detail(t(R.string.live_quality), subtitle = t(playback.quality.title), icon = G.SlidersHorizontal, onClick = quality)
            Rule()
            Detail(t(R.string.live_fit), Modifier.testTag("live-fit"), icon = G.Shrink, onClick = fit)
            Rule()
            Detail(t(R.string.live_hide), icon = G.Expand, enabled = playback.live, onClick = hide)
        }
        CopyText(t(R.string.live_canvas_note))
    }
}

private val VideoQuality.title get() = when (this) {
    VideoQuality.Adaptive -> R.string.live_adaptive
    VideoQuality.Sharp -> R.string.live_sharp
    VideoQuality.LowData -> R.string.live_low_data
}

@Composable
private fun Options(playback: LivePlayback, close: () -> Unit, frame: (Boolean) -> Unit, hide: () -> Unit) {
    Sheet(t(R.string.live_screens), close) {
        Group {
            Detail(t(R.string.live_fit), Modifier.testTag("live-opt-fit"), icon = G.Shrink) { close(); frame(false) }
            Rule()
            Detail(t(R.string.live_fill), Modifier.testTag("live-opt-fill"), icon = G.Expand) { close(); frame(true) }
            Rule()
            Detail(t(R.string.live_hide), Modifier.testTag("live-hide"), icon = G.Fullscreen,
                enabled = playback.live, onClick = hide)
        }
        Section(t(R.string.live_quality))
        Group {
            VideoQuality.entries.forEachIndexed { index, quality ->
                if (index != 0) Rule()
                val selected = playback.quality == quality
                Detail(t(quality.title), Modifier.testTag("live-quality-${quality.name}"),
                    icon = if (selected) G.CircleCheck else G.Circle, tone = if (selected) ink.tint else ink.muted,
                    hint = false) {
                    close()
                    if (!selected) playback.play(quality)
                }
            }
        }
        if (playback.input != null || playback.requesting) CopyText(t(R.string.live_quality_note))
        if (playback.live) {
            Section(t(R.string.live_stats))
            Statistics(playback)
            playback.firstPicture?.let { CopyText(t(R.string.live_first, it)) }
            CopyText(t(R.string.live_canvas_note))
        }
    }
}

@Composable
private fun FloatingLive(playback: LivePlayback, show: () -> Unit) {
    DraggableOverlay { placement, drag ->
        val grip = t(R.string.web_drag)
        Row(placement.clip(RoundedCornerShape(24.dp)).background(ink.layer.copy(alpha = .94f))
            .border(1.dp, ink.hairline, RoundedCornerShape(24.dp)), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(48.dp).testTag("live-grip").semantics { contentDescription = grip }.pointerInput(drag) {
                detectDragGestures { change, delta -> change.consume(); drag(delta) }
            }, contentAlignment = Alignment.Center) { Glyph(G.GripVertical, tint = ink.muted) }
            if (playback.input != null) Tool(G.CircleStop, t(R.string.live_release), Modifier.testTag("live-release"),
                color = ink.danger) { playback.stopControl() }
            Tool(G.Minimize, t(R.string.live_show), Modifier.testTag("live-show"), onClick = show)
        }
    }
}
