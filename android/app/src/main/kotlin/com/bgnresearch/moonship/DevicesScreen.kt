package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceList
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/** The simulators and emulators of a computer, and the one that is looked at and used. On a narrow screen a row opens over the list, on a wide one beside it. */
@Composable
internal fun DevicesScreen(fleet: Fleet, page: DevicesPage) {
    val model = page.model
    val host = page.host
    val context = LocalContext.current
    LifecycleStartEffect(page) {
        model.begins()
        // The page ends its line itself as it is left: a turn of this phone only draws it anew.
        onStopOrDispose { }
    }
    LaunchedEffect(page) {
        if (page.begun) return@LaunchedEffect
        // What a person most likely comes for is in front by itself.
        snapshotFlow { model.list != null }.first { it }
        page.begun = true
        val found = model.seeks(page.wanted, page.terminal)
        page.straight = page.straight && found != null
        (found ?: model.chosen())?.let {
            model.show(it)
            page.listed = false
        }
    }
    LaunchedEffect(model.made) {
        val made = model.made.ifEmpty { return@LaunchedEffect }
        model.made = emptyList()
        made.presentAll(context)
    }
    val device = model.device
    val wide = LocalFrame.current.panes
    val gone = device == null
    LaunchedEffect(gone) { if (gone && page.begun) page.listed = true }
    // Back, by the button. The picture goes with its page.
    val left = !wide && page.listed && !gone
    LaunchedEffect(left) {
        if (!left) return@LaunchedEffect
        delay(500)
        model.leaves()
    }
    // The clock stands over the picture, and so does the list beside it.
    val dark = !gone && (wide || !page.listed)
    SideEffect { page.dark = dark }

    fun logs(id: String, app: String?) {
        fleet.reset()
        fleet.show(host)
        // By a shell: what is opened as Moonship itself passes for a chat there.
        host.launchWords(listOf("/bin/sh", "-c", "exec \"$0\" \"$@\"", "moonship", "device", "--on", id, "logs") + listOfNotNull(app))
    }
    fun open(id: String) {
        page.straight = false
        page.listed = false
        model.show(id)
    }

    val away = { fleet.back() }
    // There is no list: a wide screen shows why over its whole width.
    val signed = model.list == null
    Row(Modifier.fillMaxSize().tagged("devices")) {
        if (wide && !signed && !(model.bare && !gone)) {
            val frame = LocalFrame.current
            Box(Modifier.width(FramePlan.RAIL + frame.list).fillMaxHeight()) { DevicePlaces(fleet, page, beside = true, away, ::open) }
            Spacer(Modifier.width(frame.gap.coerceAtLeast(1.dp)).fillMaxHeight().background(ink.hairline))
        }
        Box(Modifier.weight(1f).fillMaxHeight()) {
            if (device != null && (wide || !page.listed)) {
                val list = { page.straight = false; page.listed = true }
                if (!wide && !model.bare && !model.typing && !page.straight) BackHandler(onBack = list)
                DeviceViewer(model, device, if (wide) null else if (page.straight) away else list, if (wide) null else list, if (wide) null else ({ DevicesCut(fleet, model) }), ::logs)
            } else if (wide && !signed) Column(Modifier.fillMaxSize(), Arrangement.spacedBy(12.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                Glyph(G.Smartphone, tint = ink.quiet, size = 32.dp)
                Text(t(R.string.dev_choose), color = ink.muted, style = Type.row, textAlign = TextAlign.Center)
            } else DevicePlaces(fleet, page, beside = false, away, ::open)
        }
    }
    DeviceQuestions(model, ::logs)
}

/** The list of them, with why there is none where there is none. */
@Composable
private fun DevicePlaces(fleet: Fleet, page: DevicesPage, beside: Boolean, back: () -> Unit, open: (String) -> Unit) {
    val model = page.model
    val host = page.host
    val name = visibleText(host.profile.name)
    val list = model.list
    Column(Modifier.fillMaxSize()) {
        PageHead(t(R.string.dev_title), subtitle = name.takeIf { fleet.saved.size > 1 }, back = back, tag = "devices")
        if (list == null) {
            DeviceSign(fleet, model, host, name)
            return@Column
        }
        if (list.devices.isEmpty() && !list.ios.able && !list.android.able) {
            val whys = listOf(list.ios.why, list.android.why).filter(String::isNotEmpty).map { saidSentences(it) }
            PlaceState(PlaceState.Empty, name, Modifier.weight(1f).toEnd(), "devices-place", failed = "", empty = PlaceWords(t(R.string.dev_none, name), whys.firstOrNull(), icon = G.Smartphone, more = whys.drop(1)))
            return@Column
        }
        DeviceRows(host, model, list, beside, Modifier.weight(1f).toEnd(), open)
        if (model.cut) PageFoot { DevicesCut(fleet, model) }
    }
}

/** Why nothing comes from the computer for longer than a moment, and what helps. It comes back by itself. */
@Composable
private fun DevicesCut(fleet: Fleet, model: DevicesModel) {
    when (val standing = model.standing) {
        DevicesModel.Standing.Asking, DevicesModel.Standing.Open -> Unit
        DevicesModel.Standing.Away -> ConnectionLine(fleet, model.host, tag = "devices-away")
        is DevicesModel.Standing.Older -> {
            val which = older(model.host, standing)
            NetLine(Net.NeedsYou, t(R.string.dev_older, visibleText(which.profile.name)), tag = "devices-older", action = t(R.string.updates_way)) { fleet.openUpdates(which) }
        }
        is DevicesModel.Standing.Failed -> NetLine(Net.Failed, standing.words, tag = "devices-failed")
    }
}

/** The one whose Moonship is from before this. */
private fun older(host: Computer, standing: DevicesModel.Standing.Older) = if (standing.between) host.hop ?: host else host

@Composable
private fun ColumnScope.DeviceSign(fleet: Fleet, model: DevicesModel, host: Computer, name: String) {
    val standing = model.standing
    val which = if (standing is DevicesModel.Standing.Older) older(host, standing) else host
    PlaceState(when (standing) {
        DevicesModel.Standing.Asking, DevicesModel.Standing.Open -> PlaceState.Reading
        DevicesModel.Standing.Away -> if (host.connecting) PlaceState.Dialing else PlaceState.Offline
        is DevicesModel.Standing.Older -> PlaceState.Old
        is DevicesModel.Standing.Failed -> PlaceState.Failed
    }, name, Modifier.weight(1f).toEnd(), "devices-place", connect = { fleet.connect(host) },
        failed = listOfNotNull(t(R.string.dev_answerless, name), (standing as? DevicesModel.Standing.Failed)?.words).joinToString("\n"),
        old = PlaceWords(t(R.string.dev_older, visibleText(which.profile.name)), t(R.string.dev_older_line), t(R.string.updates_way), G.Download) { fleet.openUpdates(which) }, empty = PlaceWords(""))
}

@Composable
private fun DeviceRows(host: Computer, model: DevicesModel, list: DeviceList, beside: Boolean, modifier: Modifier, open: (String) -> Unit) {
    val state = rememberLazyListState()
    val running = t(R.string.resume_running)
    val words = Device.System.entries.associateWith { t(if (it == Device.System.Ios) R.string.dev_new_ios_way else R.string.dev_new_android_way) }
    LazyColumn(modifier.fillMaxWidth().fades(16.dp, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).tagged("device-list"), state,
        PaddingValues(start = if (beside) 6.dp else 0.dp, end = if (beside) 6.dp else 0.dp, bottom = Measure.margin)) {
        fun LazyListScope.rows(all: List<Device>) = items(all, { it.id }) { DeviceRow(host, model, it, beside) { open(it.id) } }
        if (list.running.isNotEmpty()) {
            item("running") { SectionTitle(running) }
            rows(list.running)
        }
        for (system in Device.System.entries) {
            val means = list.means(system)
            val off = list.off(system)
            if (!means.able && off.isEmpty() && means.why.isEmpty()) continue
            item(system.value) { SectionTitle(if (system == Device.System.Ios) "iOS" else "Android", Modifier.padding(top = 4.dp)) }
            rows(off)
            if (means.able) item(system.value + "/new") {
                Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { model.opened = DeviceSheet.New(system) }.tagged("device-new-" + system.value).heightIn(min = 52.dp)
                    .padding(horizontal = Measure.margin), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                    Glyph(G.Plus, tint = Brand.word, size = 22.dp.grown())
                    NameText(words.getValue(system), color = Brand.word, style = Type.body)
                }
            } else if (means.why.isNotEmpty()) item(system.value + "/why") {
                NameText(saidSentences(means.why), Modifier.padding(horizontal = Measure.margin, vertical = 6.dp), ink.muted, Type.second)
            }
        }
    }
}

/** One of them: what it is, how it stands, and who uses it. */
@Composable
private fun DeviceRow(host: Computer, model: DevicesModel, device: Device, beside: Boolean, open: () -> Unit) {
    val context = LocalContext.current
    var asked by remember { mutableStateOf(false) }
    val lit = beside && model.front == device.id
    Box {
        Row(Modifier.fillMaxWidth().then(if (beside) Modifier.face(lit, 12.dp) else Modifier).combinedClickable(role = Role.Button, onLongClickLabel = t(R.string.options), onLongClick = { asked = true }, onClick = open)
            .semantics(mergeDescendants = true) { if (lit) selected = true }.tagged("device-row-" + device.name).padding(horizontal = if (beside) 10.dp else Measure.margin), verticalAlignment = Alignment.CenterVertically) {
            Glyph(device.sign, tint = if (device.state == Device.State.On) ink.text else ink.muted, size = 22.dp.grown())
            WordsAndEnd(Type.body, Modifier.weight(1f).padding(start = 14.dp), gap = 10.dp, around = 10.dp, below = 0.dp, most = 3, end = stands(device)) {
                Column(Modifier.heightIn(min = 60.dp).padding(vertical = 10.dp), Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
                    NameText(visibleText(device.name), style = Type.body.copy(fontWeight = FontWeight.Medium, lineHeight = Type.row.lineHeight), maxLines = 2)
                    if (device.about.isNotEmpty()) NameText(device.about, color = ink.muted, style = Type.second, maxLines = if (largeText) 3 else 1)
                    val broken = device.broken
                    val users = device.users.mapNotNull { host.sessions[it]?.tabTitle?.ifEmpty { null } }.joinToString(", ")
                    if (broken != null) NameText(saidSentences(broken), color = ink.warning, style = Type.second, maxLines = 3)
                    else if (users.isNotEmpty()) NameText(t(R.string.dev_used, visibleText(users)), color = ink.muted, style = Type.second, maxLines = if (largeText) 3 else 1)
                }
            }
            if (!beside && device.state != Device.State.Off) Glyph(G.ChevronRight, Modifier.padding(start = 8.dp), tint = ink.quiet, size = 18.dp)
        }
        MenuPopup(asked, { asked = false }) { deviceRow(model, device, open, context::copy) }
    }
}

/** How it stands, at the end of its row. */
private fun stands(device: Device): (@Composable () -> Unit)? = when (device.state) {
    Device.State.On -> ({
        val on = t(R.string.dev_on)
        Box(Modifier.size(8.dp).background(ink.good, CircleShape).semantics { contentDescription = on })
    })
    Device.State.Starting, Device.State.Stopping -> ({
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TurningRing(size = 16.dp, tint = ink.muted)
            NameText(t(if (device.state == Device.State.Starting) R.string.start_starting else R.string.dev_stopping), color = ink.muted, style = Type.second)
        }
    })
    Device.State.Off -> if (device.broken != null) null else ({ Text(t(R.string.new_work_start), color = Brand.word, style = Type.row.copy(fontWeight = FontWeight.SemiBold)) })
}

private fun MenuRows.deviceRow(model: DevicesModel, device: Device, open: () -> Unit, copy: (String) -> Unit) {
    if (device.state != Device.State.Off) group {
        item(t(R.string.show), device.sign, "device-show-row", onClick = open)
        if (device.state == Device.State.On) item(t(R.string.dev_apps_way), G.LayoutGrid) { model.opened = DeviceSheet.Apps(device.id) }
    }
    deviceEnds(model, device)
    group {
        item(t(R.string.session_rename), G.Pencil, "device-rename") { model.asked = DeviceAsk(DeviceAsk.Kind.Rename, device) }
        item(t(if (device.system == Device.System.Ios) R.string.dev_copy_id else R.string.dev_copy_name), G.Copy) { copy(device.id.removePrefix("avd:")) }
        item(t(R.string.delete_space), G.Trash, "device-delete", danger = true) { model.grave = DeviceGrave.Delete(device) }
    }
}
