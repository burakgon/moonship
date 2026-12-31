package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceWait
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.RoundControl
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.TabChip
import com.bgnresearch.moonship.kit.TabChips
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.tells
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** What it looks like. */
internal val Device.sign: G get() = when (form) {
    Device.Form.Phone -> G.Smartphone
    Device.Form.Foldable -> G.BookOpen
    Device.Form.Tablet -> G.Tablet
    Device.Form.Watch -> G.Watch
    Device.Form.Other -> G.Monitor
}

/** Its kind and its system's version; its kind only where its own name does not say it. */
internal val Device.about: String get() = listOf(model.takeUnless { name.contains(it, ignoreCase = true) }.orEmpty(), version).filter(String::isNotEmpty).joinToString(" · ")

/** What stands on the glass of a device that shows nothing now, and what helps. [dim]: how dark its last picture is made. */
internal sealed class DeviceSilence(val dim: Float) {
    data class Broken(val why: String) : DeviceSilence(1f)
    data object Off : DeviceSilence(1f)
    data object Stopping : DeviceSilence(1f)
    data object Starting : DeviceSilence(1f)
    data object Dark : DeviceSilence(0f)
    data class Fault(val told: String?) : DeviceSilence(1f)
    data object Coming : DeviceSilence(.55f)

    companion object {
        /** None while its picture is [live]. [seen]: there is one of before. */
        fun of(device: Device, wait: DeviceWait?, live: Boolean, seen: Boolean): DeviceSilence? = when {
            device.broken != null -> Broken(device.broken!!)
            device.state == Device.State.Off -> Off
            device.state == Device.State.Stopping -> Stopping
            else -> when (wait) {
                // It has begun again already, or the list says so in a moment.
                DeviceWait.Off, DeviceWait.Stopping -> Coming
                DeviceWait.Starting -> Starting
                DeviceWait.Dark -> Dark
                is DeviceWait.Fault -> Fault(wait.told)
                null -> if (live) null else if (device.state == Device.State.Starting && !seen) Starting else Coming
            }
        }
    }
}

// What is on the glass of a device and under it, in the light as in the dark: it is a picture, on black.
private val WHITE = Color.White
private val KEY = Color(0xFF333333)
private val ROW = Color(0xFF171717)
private val RED = Color(0xFFE0352B)
/** How high the keys over this phone's keyboard are. */
private val KEYS = 52.dp

/** One device, looked at and used. It stands on black in every look, as a picture does. [back]: to where it was opened from, or to the list; none where that stands
 * beside it. [all] is to the list. [cut] says why nothing comes from the computer for a while; the list beside it says so itself. */
@Composable
internal fun DeviceViewer(model: DevicesModel, device: Device, back: (() -> Unit)?, all: (() -> Unit)?, cut: (@Composable () -> Unit)?, logs: (String, String?) -> Unit) {
    val playback = model.playback
    val silence = DeviceSilence.of(device, playback.wait, playback.live, playback.glass != null)
    val density = LocalDensity.current
    val context = LocalContext.current
    val fold = LocalFold.current
    var origin by remember { mutableStateOf(Offset.Zero) }
    val running = model.list?.devices.orEmpty().filter { it.state != Device.State.Off || it.id == device.id }

    BackHandler(model.typing) { model.typing = false }
    BackHandler(model.bare) { model.bare = false }
    if (model.bare) CinemaBars()
    Lit(playback.live)
    LaunchedEffect(playback.live) { while (playback.live) { delay(1_000); playback.measures() } }

    Column(Modifier.fillMaxSize().background(Color.Black)) {
        if (!model.bare) DeviceHead(model, device, running, back, all) { logs(device.id, null) }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().onGloballyPositioned { origin = it.positionInWindow() }) {
            val (wide, high) = maxWidth.value to maxHeight.value
            val hinge = fold?.takeUnless { model.bare }?.let {
                val vertical = it.orientation == FoldingFeature.Orientation.VERTICAL
                val start = if (vertical) it.bounds.left - origin.x else it.bounds.top - origin.y
                val end = if (vertical) it.bounds.right - origin.x else it.bounds.bottom - origin.y
                Fold(vertical, start / density.density, end / density.density).takeIf { hinge -> DeviceFrames.halved(wide, high, hinge) }
            }
            val aside = hinge == null && DeviceFrames.aside(wide, high)
            Column(Modifier.fillMaxSize()) {
                if (!model.bare && !aside && hinge == null && running.size > 1) DeviceChips(model, device, running)
                DeviceDeck(hinge, !model.bare, Modifier.weight(1f).fillMaxWidth(), picture = {
                    DevicePicture(model, device, silence, cut)
                }, foot = { DeviceFoot(model, device, aside, silence == null) })
            }
            if (model.typing) DeviceKeyRow(model, Modifier.align(Alignment.BottomCenter)) { model.paste(context.pasted()) }
            if (model.bare && !model.typing) DraggableOverlay { placement, drag ->
                RoundControl(G.Minimize, t(R.string.live_show), placement.pointerInput(drag) { detectDragGestures { change, by -> change.consume(); drag(by) } }, "device-show") { model.bare = false }
            }
        }
    }
}

/** The phone does not go dark over what is being looked at. */
@Composable
private fun Lit(live: Boolean) {
    val view = LocalView.current
    DisposableEffect(live) {
        view.keepScreenOn = live
        onDispose { view.keepScreenOn = false }
    }
}

/** Its name, with those that run behind it, what is measured, and all that can be done with it. */
@Composable
private fun DeviceHead(model: DevicesModel, device: Device, running: List<Device>, back: (() -> Unit)?, all: (() -> Unit)?, logs: () -> Unit) {
    val context = LocalContext.current
    val playback = model.playback
    val facts = if (largeText) null else listOfNotNull(
        device.version.ifEmpty { null },
        // A picture that stands still sends none.
        playback.framesPerSecond?.takeIf { playback.live && it > 0 }?.let { t(R.string.live_fps, it) },
        model.trip?.takeIf { playback.live }?.let { t(R.string.time_ms, max(1, it.roundToInt())) },
    ).joinToString(" · ")
    PageHead(visibleText(device.name), subtitle = facts, back = back, tag = "device", menu = if (running.size < 2 && all == null) null else ({
        // With its system: an iPhone and an Android phone often bear one name.
        group { for (one in running) item(visibleText(one.name), one.sign, "device-other-" + one.name, one.version, chosen = one.id == device.id) { model.show(one.id) } }
        if (all != null) group { item(t(R.string.dev_all), G.LayoutGrid, "device-all", onClick = all) }
    })) { PageMenu("device-more") { device(model, device, context::pasted, logs) } }
}

/** Those that run. The one in front keeps its place while it is off. */
@Composable
private fun DeviceChips(model: DevicesModel, device: Device, running: List<Device>) {
    val shown = t(R.string.dev_shown)
    TabChips(running.map { one ->
        val calls = one.id in model.called
        TabChip(one.id, visibleText(one.name), if (calls) Status.Question else Status.Idle, icon = one.sign.takeUnless { calls }, value = if (calls) shown else "", tag = "device-chip-" + one.name)
    }, device.id, model::show, tag = "device-chips", edge = Measure.gap)
}

/** Lays the page out by [DeviceFrames]. The picture keeps its place in the tree wherever it stands, and with it the keyboard and every finger on it. */
@Composable
private fun DeviceDeck(hinge: Fold?, footed: Boolean, modifier: Modifier, picture: @Composable () -> Unit, foot: @Composable () -> Unit) =
    Layout(listOf(picture, { if (footed) foot() }), modifier) { (pictures, feet), constraints ->
        val (wide, high) = constraints.maxWidth / density to constraints.maxHeight / density
        val across = when {
            hinge != null -> if (hinge.vertical) wide - hinge.end else wide
            DeviceFrames.aside(wide, high) -> DeviceFrames.COLUMN
            else -> wide
        }
        val buttons = feet.firstOrNull()?.measure(Constraints(maxWidth = (across * density).toInt().coerceAtLeast(0), maxHeight = constraints.maxHeight))
        val frames = if (buttons == null) DeviceFrames(LiveRegion(0f, 0f, wide, high), LiveRegion(0f, high, wide, 0f), false) else DeviceFrames.of(wide, high, buttons.height / density, hinge)
        val shown = pictures.first().measure(Constraints.fixed((frames.picture.width * density).toInt(), (frames.picture.height * density).toInt()))
        layout(constraints.maxWidth, constraints.maxHeight) {
            shown.place((frames.picture.x * density).roundToInt(), (frames.picture.y * density).roundToInt())
            buttons?.place((frames.foot.x * density).roundToInt(), (frames.foot.y * density).roundToInt())
        }
    }

@Composable
private fun DevicePicture(model: DevicesModel, device: Device, silence: DeviceSilence?, cut: (@Composable () -> Unit)?) {
    val density = LocalDensity.current
    val name = t(R.string.dev_screen, visibleText(device.name))
    var low by remember { mutableIntStateOf(0) }
    // How far up this phone's keyboard goes over the picture, with what stands on it.
    val window = LocalWindowInfo.current.containerSize.height
    val keyboard = WindowInsets.ime.getBottom(density)
    val row = with(density) { KEYS.roundToPx() }
    val bars = WindowInsets.systemBars.union(WindowInsets.displayCutout).getBottom(density)
    val covered = if (model.typing) (low - (window - max(keyboard, bars)) + row).coerceAtLeast(0) else 0
    PutAway(model, keyboard > 0)
    Box(Modifier.fillMaxSize().padding(top = if (model.bare) 0.dp else 4.dp).onGloballyPositioned { low = (it.positionInWindow().y + it.size.height).roundToInt() }) {
        AndroidView({ DevicePad(it, model) }, Modifier.fillMaxSize().tagged("device-canvas"), onRelease = DevicePad::leaves) {
            it.takes(DevicePad.Shows(device, model.playback.glass, silence?.dim ?: 0f, model.bare, model.typing, covered, name))
        }
        if (silence != null) DeviceSilent(model, device, silence, Modifier.align(Alignment.Center))
        val deaf = device.deaf
        val foot = Modifier.align(Alignment.BottomCenter).padding(Measure.gap).widthIn(max = 480.dp)
        if (model.cut) cut?.let { Box(foot) { it() } } else if (silence == null && deaf != null) {
            val words = saidSentences(deaf)
            NameText(words, foot.background(Color.Black.copy(alpha = .8f), RoundedCornerShape(Measure.corner))
                .padding(horizontal = Measure.inset, vertical = 10.dp).tells(words).tagged("device-deaf"), WHITE, Type.second, TextAlign.Center)
        }
    }
}

/** The keyboard was put away by its own key or by the system's Back: whoever does that has written. One that is connected shows none here. */
@Composable
private fun PutAway(model: DevicesModel, up: Boolean) {
    val now by rememberUpdatedState(up)
    LaunchedEffect(model.typing) {
        if (!model.typing) return@LaunchedEffect
        snapshotFlow { now }.first { it }
        snapshotFlow { now }.first { !it }
        model.typing = false
    }
}

/** What a device says that shows nothing, over the middle of its glass. */
@Composable
private fun DeviceSilent(model: DevicesModel, device: Device, silence: DeviceSilence, modifier: Modifier) {
    // What comes has been waited for a while: until then nothing says so.
    var late by remember { mutableStateOf(false) }
    LaunchedEffect(silence == DeviceSilence.Coming, device.id) {
        late = false
        if (silence != DeviceSilence.Coming) return@LaunchedEffect
        delay(400)
        late = true
    }
    // Where the line is broken for a while, that is said at the foot.
    if (silence == DeviceSilence.Coming && (!late || model.cut)) return
    Column(modifier.widthIn(max = 300.dp).verticalScroll(rememberScrollState()).padding(20.dp).tagged("device-silent"), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        when (silence) {
            is DeviceSilence.Broken -> SilentWords(t(R.string.dev_broken), saidSentences(silence.why))
            DeviceSilence.Off -> {
                SilentWords(t(R.string.dev_off))
                MainAnswer(t(R.string.new_work_start), tag = "device-start", wide = false) { model.show(device.id) }
            }
            DeviceSilence.Stopping -> SilentWaits(t(R.string.dev_stopping))
            DeviceSilence.Starting -> SilentWaits(t(R.string.start_starting))
            DeviceSilence.Dark -> {
                SilentWords(t(R.string.dev_dark))
                MainAnswer(t(R.string.sleep_wake), tag = "device-wake", wide = false) { model.press("lock") }
            }
            is DeviceSilence.Fault -> {
                SilentWords(silence.told?.let { saidSentences(it) } ?: t(R.string.dev_screenless))
                MainAnswer(t(R.string.kit_try_again), tag = "device-again", wide = false, onClick = model::again)
            }
            DeviceSilence.Coming -> SilentWaits(null)
        }
    }
}

@Composable
private fun SilentWords(first: String, second: String? = null) = Column(Modifier.tells(listOfNotNull(first, second).joinToString(" ")), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
    NameText(first, color = WHITE, style = Type.heading, align = TextAlign.Center)
    if (second != null) NameText(second, color = WHITE.copy(alpha = .7f), style = Type.second, align = TextAlign.Center)
}

@Composable
private fun SilentWaits(words: String?) {
    val name = words ?: t(R.string.connecting)
    Column(Modifier.semantics(mergeDescendants = true) { contentDescription = name }.tells(name), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        TurningRing(size = 32.dp, tint = WHITE, track = WHITE.copy(alpha = .2f))
        if (words != null) NameText(words, color = WHITE.copy(alpha = .8f), style = Type.second.copy(fontWeight = FontWeight.Medium), align = TextAlign.Center)
    }
}

// The buttons

private class DeviceAct(val name: Int, val icon: G, val id: String, val press: () -> Unit)

/** What a device has buttons for, each by its name. */
private fun acts(model: DevicesModel, device: Device): List<DeviceAct> {
    fun press(name: Int, icon: G, button: String) = DeviceAct(name, icon, button) { model.press(button) }
    val home = press(R.string.dev_home, G.House, "home")
    val whole = DeviceAct(R.string.full_screen, G.Maximize, "bare") { model.bare = true }
    if (device.form == Device.Form.Watch) return listOf(home, whole)
    val rotate = DeviceAct(R.string.dev_rotate, G.RotateCw, "rotate") { model.turn("rotate") }
    val keyboard = DeviceAct(R.string.dev_keyboard, G.Keyboard, "keyboard") { model.typing = true }
    return if (device.system == Device.System.Android) {
        listOf(press(R.string.back, G.ArrowLeft, "back"), home, press(R.string.dev_recents, G.GalleryVerticalEnd, "switcher"), rotate, keyboard, whole)
    } else listOf(home, press(R.string.dev_lock, G.LockKeyhole, "lock"), rotate, keyboard, whole)
}

/** The buttons under a picture, or beside it below each other ([column]). Over them how long its screen is recorded by now. */
@Composable
private fun DeviceFoot(model: DevicesModel, device: Device, column: Boolean, live: Boolean) {
    Column(Modifier.fillMaxWidth().foot().padding(horizontal = if (column) 0.dp else Measure.gap).padding(top = if (column) 0.dp else 6.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
        model.film?.let { DeviceFilming(it, column, model::finishFilm) }
        val all: @Composable (Modifier) -> Unit = { each ->
            for (act in acts(model, device)) DeviceButton(t(act.name), act.icon, "device-" + act.id, column, live || act.id == "bare", each, act.press)
            if (device.form == Device.Form.Foldable) DeviceFold(model, column, live, each)
        }
        if (column) Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) { all(Modifier.fillMaxWidth()) }
        else Row(Modifier.widthIn(max = 520.dp).fillMaxWidth()) { all(Modifier.weight(1f)) }
    }
}

@Composable
private fun DeviceFold(model: DevicesModel, low: Boolean, enabled: Boolean, modifier: Modifier) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        DeviceButton(t(R.string.dev_fold), G.BookOpen, "device-fold", low, enabled, Modifier.fillMaxWidth()) { open = true }
        MenuPopup(open, { open = false }) {
            group { for ((name, to) in listOf(R.string.dev_unfolded to "open", R.string.dev_half to "half", R.string.dev_folded to "closed")) item(t(name), tag = "device-fold-$to") { model.fold(to) } }
        }
    }
}

/** [low]: in a column there may be six of them in the height of a phone's side. Its name grows with the letters of this phone only as far as all of them fit beside each other. */
@Composable
private fun DeviceButton(name: String, icon: G, tag: String, low: Boolean, enabled: Boolean, modifier: Modifier, press: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val scale = LocalDensity.current.fontScale
    val size = (11 * scale.coerceAtMost(1.2f) / scale).sp
    Column(modifier.heightIn(min = if (low) 42.dp else 48.dp).alpha(if (enabled) 1f else .35f).clip(RoundedCornerShape(12.dp)).background(if (pressed) WHITE.copy(alpha = .16f) else Color.Transparent)
        .clickable(touch, null, enabled, role = Role.Button, onClick = press).semantics(mergeDescendants = true) {}.tagged(tag).padding(vertical = 2.dp),
        Arrangement.spacedBy(if (low) 1.dp else 3.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Box(Modifier.height(if (low) 20.dp else 24.dp), contentAlignment = Alignment.Center) { Glyph(icon, tint = WHITE, size = if (low) 18.dp else 20.dp) }
        BasicText(name, Modifier.padding(horizontal = 1.dp), TextStyle(WHITE, size, FontWeight.Medium, textAlign = TextAlign.Center), overflow = TextOverflow.Ellipsis, maxLines = 1,
            autoSize = TextAutoSize.StepBased((8.25f * scale.coerceAtMost(1.2f) / scale).sp, size, .25.sp))
    }
}

/** How long the screen is recorded by now, and its end. */
@Composable
private fun DeviceFilming(film: DeviceFilm, narrow: Boolean, stop: () -> Unit) {
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(film) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            delay(1_000 - (now - film.began) % 1_000)
        }
    }
    val seconds = ((now - film.began) / 1000).coerceAtLeast(0)
    val clock = "%d:%02d".format(java.util.Locale.ROOT, seconds / 60, seconds % 60)
    val words = t(R.string.dev_record_end)
    val style = Type.second.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum", textAlign = TextAlign.Center)
    val shape = if (narrow) RoundedCornerShape(12.dp) else CircleShape
    val face = Modifier.heightIn(min = Measure.target).clickable(remember { MutableInteractionSource() }, null, onClickLabel = words, role = Role.Button, onClick = stop).tagged("device-film-stop").padding(vertical = 5.dp)
        .clip(shape).background(RED)
    if (narrow) Column(face.fillMaxWidth().padding(horizontal = 4.dp, vertical = 5.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(clock, color = WHITE, style = style)
        Text(words, color = WHITE, style = style.copy(fontSize = 11.sp, lineHeight = 13.sp), maxLines = 2)
    } else Row(face.padding(horizontal = 14.dp, vertical = 7.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Text(clock, color = WHITE, style = style)
        Text(words, color = WHITE, style = style, maxLines = 1)
    }
}

// Over this phone's keyboard

/** What stands on this phone's keyboard while it types on a device, or at the foot where one is connected: the keys it does not have itself, what was copied here, and the
 * way out. */
@Composable
private fun DeviceKeyRow(model: DevicesModel, modifier: Modifier, paste: () -> Unit) {
    val density = LocalDensity.current
    val up = (WindowInsets.ime.getBottom(density) - WindowInsets.systemBars.union(WindowInsets.displayCutout).getBottom(density)).coerceAtLeast(0)
    Row(modifier.offset { IntOffset(0, -up) }.fillMaxWidth().height(KEYS).background(ROW).padding(horizontal = Measure.gap), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            DeviceKeyFace(t(R.string.live_left), "device-key-left", { model.strike(DeviceKey.LEFT) }) { Glyph(G.ArrowLeft, tint = WHITE, size = 18.dp) }
            DeviceKeyFace(t(R.string.live_down), "device-key-down", { model.strike(DeviceKey.DOWN) }) { Glyph(G.ArrowDown, tint = WHITE, size = 18.dp) }
            DeviceKeyFace(t(R.string.live_up), "device-key-up", { model.strike(DeviceKey.UP) }) { Glyph(G.ArrowUp, tint = WHITE, size = 18.dp) }
            DeviceKeyFace(t(R.string.live_right), "device-key-right", { model.strike(DeviceKey.RIGHT) }) { Glyph(G.ArrowRight, tint = WHITE, size = 18.dp) }
            DeviceKeyFace(t(R.string.paste), "device-paste", paste, repeats = false) { KeyWord(t(R.string.paste)) }
            DeviceKeyFace(t(R.string.terminal_tab), "device-key-tab", { model.strike(DeviceKey.TAB) }) { KeyWord("tab") }
            DeviceKeyFace(t(R.string.terminal_escape), "device-key-esc", { model.strike(DeviceKey.ESCAPE) }) { KeyWord("esc") }
        }
        Box(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { model.typing = false }.tagged("device-keys-done").padding(horizontal = 10.dp),
            contentAlignment = Alignment.Center) { Text(t(R.string.space_done), color = Brand.word, style = Type.second.copy(fontWeight = FontWeight.SemiBold), maxLines = 1) }
    }
}

@Composable
private fun KeyWord(words: String) = Text(words, color = WHITE, style = Type.second.copy(fontWeight = FontWeight.Medium), maxLines = 1)

/** A key that goes on for as long as it is held down, as a keyboard's own do. */
@Composable
private fun DeviceKeyFace(name: String, tag: String, strike: () -> Unit, repeats: Boolean = true, face: @Composable () -> Unit) {
    var down by remember { mutableStateOf(false) }
    val strikes by rememberUpdatedState(strike)
    Box(Modifier.heightIn(min = Measure.target).pointerInput(repeats) {
        coroutineScope {
            awaitEachGesture {
                awaitFirstDown()
                down = true
                var times = 0
                val held = if (!repeats) null else launch {
                    delay(400)
                    while (true) {
                        strikes()
                        times++
                        delay(60)
                    }
                }
                val up = waitForUpOrCancellation()
                held?.cancel()
                down = false
                if (up != null && times == 0) strikes()
            }
        }
    }.clearAndSetSemantics {
        contentDescription = name
        role = Role.Button
        onClick { strikes(); true }
        testTag = tag
    }, contentAlignment = Alignment.Center) {
        Box(Modifier.widthIn(min = 40.dp).height(36.dp).background(if (down) WHITE.copy(alpha = .35f) else KEY, RoundedCornerShape(9.dp)).padding(horizontal = 10.dp), contentAlignment = Alignment.Center) { face() }
    }
}
