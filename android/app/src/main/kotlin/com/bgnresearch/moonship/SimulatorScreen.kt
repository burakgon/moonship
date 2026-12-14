package com.bgnresearch.moonship

import android.text.format.DateFormat
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.bgnresearch.moonship.bridge.*
import java.util.Date

@Composable
internal fun SimulatorLink(fleet: Fleet, host: Computer, dismiss: () -> Unit = {}) {
    Detail(t(R.string.simulators), Modifier.testTag("sim-open"), icon = G.Smartphone, enabled = host.interactive) {
        dismiss()
        fleet.open(SimulatorPage(host))
    }
}

private val Simulation.icon get() = when {
    this is AndroidEmulator -> G.Smartphone
    this is AppleSimulator && hasHinge -> G.Columns2
    this is AppleSimulator && runtime.startsWith("watchOS") -> G.Watch
    this is AppleSimulator && deviceType.contains("iPad", true) -> G.Tablet
    this is AppleSimulator && !runtime.startsWith("iOS") -> G.Monitor
    else -> G.Smartphone
}

private val Simulation.heading: String
    @Composable get() = when {
        this is AndroidEmulator && (name.startsWith("sdk ", true) || name.startsWith("generic ", true)) ->
            t(R.string.sim_android_phone)
        else -> name
    }

private val Simulation.label get() = when (this) {
    is AndroidEmulator -> "Android · $id"
    is AppleSimulator -> runtime
}

@Composable
internal fun SimulatorScreen(fleet: Fleet, page: SimulatorPage) {
    BackHandler { page.back(fleet) }
    LaunchedEffect(page) { if (!page.scanned && page.available) page.scan() }
    if (page.immersive) SimulatorPicture(fleet, page)
    else TwoPanes(page.device != null, master = { expanded -> DeviceList(fleet, page, expanded) },
        detail = { SimulatorPicture(fleet, page) })
    val device = page.device ?: return
    if (page.menu) DeviceActions(page, device)
    page.confirm?.let { token ->
        val extra = if (device is AppleSimulator) "\n\n" + t(R.string.sim_pinch) else ""
        Confirm(t(R.string.sim_prompt, device.heading), t(R.string.sim_permission, page.host.profile.name) + extra,
            t(R.string.sim_control), { page.confirm = null }) { page.grant(token) }
    }
}

@Composable
private fun DeviceList(fleet: Fleet, page: SimulatorPage, expanded: Boolean) {
    val host = page.host
    val idle = !page.busy && page.device == null && page.available
    Page(t(R.string.simulators), fleet::back, host.profile.name, tools = {
        Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("sim-scan"), enabled = idle) { page.scan() }
    }) {
        if (host.canReadVideo) Group { LiveLink(fleet, host, ScreenKind.Simulator) }
        if (!page.available) {
            ErrorNote(t(if (host.canUseSSH) R.string.target_changed else R.string.sim_ssh))
            Action(t(R.string.manage_computers), icon = G.Laptop) { fleet.open(Panel.Manage(host)) }
            return@Page
        }
        if (!expanded || page.device == null) CopyText(t(R.string.sim_remote, host.profile.name))
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (page.device == null) page.problem?.let { ErrorNote(t(it)) }
        Section(t(R.string.sim_apple))
        when {
            page.apple.isNotEmpty() -> DeviceRows(page, page.apple)
            page.appleFailed -> CopyText(t(R.string.sim_apple_failed))
            !page.busy && page.scanned -> CopyText(t(R.string.sim_empty_apple))
            !page.busy -> Action(t(R.string.refresh), secondary = true) { page.scan() }
        }
        Section(t(R.string.sim_android))
        if (page.android.isNotEmpty()) DeviceRows(page, page.android)
        else {
            when {
                page.androidFailed -> ErrorNote(t(R.string.sim_android_failed))
                !page.busy && page.androidRequested -> CopyText(t(R.string.sim_empty_android))
                !page.androidRequested -> CopyText(t(R.string.sim_android_hint))
            }
            if (!page.androidRequested || !page.busy) {
                Action(t(R.string.sim_find_android), Modifier.testTag("sim-android"), G.Search,
                    secondary = page.apple.isNotEmpty(), enabled = idle) { page.scan(true) }
            }
        }
    }
}

@Composable
private fun DeviceRows(page: SimulatorPage, devices: List<Simulation>) {
    Group {
        for ((index, device) in devices.withIndex()) {
            if (index > 0) Rule()
            val selected = page.device === device
            Detail(device.heading, Modifier.testTag("sim-device-${device.id}"), device.label,
                device.icon, enabled = page.current && !page.sending, hint = !selected,
                end = { if (selected) Glyph(G.Check, tint = ink.good) }) { page.choose(device) }
        }
    }
}

@Composable
private fun SimulatorPicture(fleet: Fleet, page: SimulatorPage) {
    val device = page.device
    if (device == null) {
        Column(Modifier.fillMaxSize().padding(28.dp), horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center) {
            Glyph(G.Smartphone, tint = ink.quiet, size = 58.dp)
            Spacer(Modifier.height(14.dp))
            CopyText(t(R.string.sim_choose))
        }
        return
    }
    val picture = page.shot
    val context = LocalContext.current
    val status = when {
        page.control -> t(R.string.sim_active)
        picture?.surface?.panel?.active == false -> t(R.string.sim_inactive)
        page.live -> t(R.string.sim_live)
        else -> t(R.string.sim_view)
    }
    val stamp = picture?.let {
        DateFormat.getTimeFormat(context).format(Date(it.time)) + " · " + byteSize(it.surface.bytes.size.toLong())
    }
    Column(Modifier.fillMaxSize()) {
        if (!page.immersive) {
            Top(device.heading, listOfNotNull(status, stamp).joinToString(" · "), {
                Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("sim-back")) { page.back(fleet) }
            }) {
                Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("sim-refresh"),
                    enabled = page.current && !page.refreshing && !page.sending, onClick = page::refresh)
                if (device.canRotate || (picture?.surface?.displays?.size ?: 0) > 1)
                    Tool(G.Ellipsis, t(R.string.sim_device_actions), Modifier.testTag("sim-menu"),
                        enabled = !page.sending && picture != null) { page.menu = true }
            }
            page.problem?.let { ErrorNote(t(it)) }
        }
        val frame = Color(0xff0d1015)
        BoxWithConstraints(Modifier.fillMaxWidth().weight(1f)) {
            val wide = maxWidth > maxHeight && maxHeight >= 218.dp && picture != null &&
                (maxWidth.value - 64f) * picture.image.height >= maxHeight.value * picture.image.width
            val rail = !page.immersive && wide
            val bar = !page.immersive && !wide
            val labels = bar && maxHeight >= 350.dp && maxWidth >= 320.dp && !largeText
            val barHeight = if (labels) 76.dp else 58.dp
            val padding = Modifier.padding(end = if (rail) 60.dp else 0.dp, bottom = if (bar) barHeight else 0.dp)
            Box(Modifier.fillMaxSize().then(padding).background(frame), contentAlignment = Alignment.Center) {
                when {
                    picture == null && page.refreshing -> CircularProgressIndicator()
                    picture == null -> TextButton(onClick = page::refresh, enabled = page.current) {
                        Text(t(R.string.retry), color = Color.White)
                    }
                    page.control -> ControllingPicture(page, picture)
                    else -> ZoomPicture(picture.image, t(R.string.sim_image),
                        Modifier.fillMaxSize().testTag("sim-image"), identity = page.displayToken)
                }
                if (page.sending) CircularProgressIndicator(
                    Modifier.align(Alignment.TopStart).padding(10.dp).size(34.dp)
                        .background(frame.copy(alpha = .9f), RoundedCornerShape(50)).padding(7.dp),
                    color = Color.White, strokeWidth = 2.dp,
                )
            }
            when {
                rail -> Column(Modifier.align(Alignment.CenterEnd).width(60.dp).verticalScroll(rememberScrollState()),
                    horizontalAlignment = Alignment.CenterHorizontally) { PreviewActions(fleet, page) }
                bar -> Row(Modifier.align(Alignment.BottomCenter).height(barHeight).fillMaxWidth()
                    .horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.SpaceEvenly,
                    verticalAlignment = Alignment.CenterVertically) { PreviewActions(fleet, page, labels) }
                else -> Row(Modifier.align(Alignment.TopEnd).padding(10.dp)
                    .background(ink.layer.copy(alpha = .94f), RoundedCornerShape(18.dp))) {
                    if (page.control) Tool(G.Hand, t(R.string.sim_stop), active = true, enabled = !page.sending,
                        onClick = page::toggleControl)
                    Tool(G.Minimize, t(R.string.back), Modifier.testTag("sim-restore")) { page.immersive = false }
                }
            }
        }
    }
}

@Composable
private fun PreviewActions(fleet: Fleet, page: SimulatorPage, labels: Boolean = false) {
    val usable = page.current && !page.sending && page.shot != null
    @Composable fun button(icon: G, description: Int, title: Int, tag: String,
        active: Boolean = false, enabled: Boolean = usable, click: () -> Unit,
    ) {
        val label = t(description)
        val modifier = Modifier.testTag("sim-$tag")
        if (!labels) {
            Tool(icon, label, modifier, active = active, enabled = enabled, onClick = click)
            return
        }
        val tint = if (active) ink.tint else if (enabled) ink.text else ink.quiet
        Column(modifier.width(79.dp).height(68.dp).clip(RoundedCornerShape(16.dp))
            .background(if (active) ink.tint.copy(alpha = .13f) else Color.Transparent)
            .clickable(enabled, role = Role.Button, onClick = click)
            .semantics { contentDescription = label },
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            Glyph(icon, tint = tint, size = 22.dp)
            Spacer(Modifier.height(5.dp))
            Text(t(title), fontSize = 12.sp, lineHeight = 14.sp, maxLines = 2, color = tint, textAlign = TextAlign.Center)
        }
    }
    button(if (page.live) G.Pause else G.Play, if (page.live) R.string.sim_pause else R.string.sim_live,
        if (page.live) R.string.sim_pause_short else R.string.sim_live_short, "live", active = page.live, click = page::toggleLive)
    button(G.Hand, if (page.control) R.string.sim_stop else R.string.sim_control,
        if (page.control) R.string.sim_stop_short else R.string.sim_control_short, "control",
        active = page.control, enabled = page.active, click = page::toggleControl)
    button(G.Camera, R.string.markup_capture, R.string.sim_capture_short, "mark") { page.mark(fleet) }
    button(G.Maximize, R.string.full_screen, R.string.full_screen, "fullscreen") { page.immersive = true }
}

@Composable
private fun ControllingPicture(page: SimulatorPage, picture: SimulatorShot) {
    val token = page.displayToken
    val center = ScreenPoint(.5, .5)
    val top = ScreenPoint(.5, .25)
    val bottom = ScreenPoint(.5, .75)
    @Composable fun action(title: Int, a: ScreenPoint, b: ScreenPoint, ms: Long) =
        CustomAccessibilityAction(t(title)) {
            if (page.active) {
                page.send(SimulatorAction.Touch(a, b, ms), token)
                true
            } else false
        }
    val commands = listOf(
        action(R.string.sim_tap_center, center, center, 90),
        action(R.string.sim_hold_center, center, center, 720),
        action(R.string.sim_swipe_up, bottom, top, 270),
        action(R.string.sim_swipe_down, top, bottom, 270),
    )
    val label = t(R.string.sim_image) + " · " + t(R.string.sim_active)
    val color = ink.tint
    Box(Modifier.fillMaxSize().border(2.dp, color).testTag("sim-touch").semantics {
        contentDescription = label
        customActions = commands
    }) {
        Image(picture.image.asImageBitmap(), null, Modifier.fillMaxSize())
        AndroidView(factory = ::SimulatorTouch, modifier = Modifier.fillMaxSize(), update = { view ->
            view.update(page, color.toArgb())
        })
    }
}

@Composable
private fun DeviceActions(page: SimulatorPage, device: Simulation) {
    val token = page.displayToken
    val displays = page.shot?.surface?.displays.orEmpty()
    Sheet(device.heading, { page.menu = false }) {
        if (displays.size > 1) {
            Section(t(R.string.sim_display))
            Group {
                Detail(t(R.string.sim_follow), Modifier.testTag("sim-follow"), icon = G.Focus,
                    end = { if (page.display == null) Glyph(G.Check) }) { page.panel(null) }
                for (panel in displays) {
                    Rule()
                    Detail(panel.name, Modifier.testTag("sim-panel-${panel.id}"),
                        t(if (panel.active) R.string.sim_follow else R.string.sim_inactive), G.Smartphone,
                        end = { if (page.display == panel.id) Glyph(G.Check) }) { page.panel(panel.id) }
                }
            }
        }
        @Composable fun command(label: Int, tag: String, icon: G, action: SimulatorAction) {
            Detail(t(label), Modifier.testTag("sim-$tag"), icon = icon,
                enabled = page.active && (action !is SimulatorAction.Posture || page.hasTouch)) {
                page.send(action, token)
            }
        }
        if (device.canRotate) {
            Section(t(R.string.sim_device_actions))
            Group {
                command(R.string.sim_rotate, "rotate", G.RotateCw, SimulatorAction.Rotate)
                if (device is AppleSimulator && device.hasHinge) {
                    Rule()
                    command(R.string.sim_cover, "cover", G.Smartphone, SimulatorAction.Posture.Closed)
                    Rule()
                    command(R.string.sim_book, "book", G.BookOpen, SimulatorAction.Posture.Book)
                    Rule()
                    command(R.string.sim_flat, "flat", G.Columns2, SimulatorAction.Posture.Open)
                }
                if (device is AndroidEmulator) {
                    Rule()
                    command(R.string.sim_home, "home", G.LayoutGrid, SimulatorAction.Home)
                    Rule()
                    command(R.string.sim_back, "previous", G.ChevronLeft, SimulatorAction.Back)
                }
            }
        }
        if (device is AppleSimulator && !page.hasTouch) CopyText(t(R.string.sim_install_tool))
    }
}
