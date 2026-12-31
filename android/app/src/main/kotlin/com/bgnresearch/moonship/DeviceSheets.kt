package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceApp
import com.bgnresearch.moonship.bridge.DeviceDraft
import com.bgnresearch.moonship.bridge.DeviceKinds
import com.bgnresearch.moonship.bridge.DeviceWords
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.ChoiceRow
import com.bgnresearch.moonship.kit.ChoicesRow
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.FieldRow
import com.bgnresearch.moonship.kit.MakeSheet
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

/** What is asked for a device, in one question. */
internal class DeviceAsk(val kind: Kind, val device: Device) {
    sealed interface Kind {
        data object Link : Kind
        data object Place : Kind
        data object Rename : Kind
        data object Install : Kind
        /** A notification for one of its apps; an Android shows one of its own. */
        data class Push(val app: String?, val name: String) : Kind
    }
}

/** What cannot be taken back. */
internal sealed interface DeviceGrave {
    data class Erase(val device: Device) : DeviceGrave
    data class Delete(val device: Device) : DeviceGrave
    data class Uninstall(val device: Device, val app: DeviceApp) : DeviceGrave
}

/** A page over that of the devices. */
internal sealed interface DeviceSheet {
    data class New(val system: Device.System) : DeviceSheet
    data class Apps(val device: String) : DeviceSheet
}

/** The questions about devices, and the pages over theirs. */
@Composable
internal fun DeviceQuestions(model: DevicesModel, logs: (String, String?) -> Unit) {
    when (val sheet = model.opened) {
        is DeviceSheet.New -> NewDevice(model, sheet.system) { model.opened = null }
        is DeviceSheet.Apps -> DeviceApps(model, sheet.device, logs) { model.opened = null }
        null -> Unit
    }
    model.asked?.let { ask -> key(ask) { Question(model, ask) { if (model.asked === ask) model.asked = null } } }
    model.grave?.let { grave -> key(grave) { Grave(model, grave) { if (model.grave === grave) model.grave = null } } }
}

@Composable
private fun Question(model: DevicesModel, ask: DeviceAsk, dismiss: () -> Unit) {
    val id = ask.device.id
    /** What cannot be that is not said to be wrong while it is written: it cannot be given then. */
    fun fits(it: Boolean) = if (it) null else ""
    when (val kind = ask.kind) {
        DeviceAsk.Kind.Link -> NameAlert(t(R.string.dev_link), "", "https://… · myapp://…", { words ->
            DeviceWords.link(words)?.let { model.does("open", id, JSONObject().put("link", it)) }
        }, dismiss, "device-ask", confirm = t(R.string.alert_open), problem = { fits(DeviceWords.link(it) != null) })
        DeviceAsk.Kind.Place -> {
            val set = t(R.string.dev_location_set)
            NameAlert(t(R.string.dev_place), "", t(R.string.dev_place_hint), { words ->
                DeviceWords.place(words)?.let { (north, east) -> model.does("location", id, JSONObject().put("north", north).put("east", east), then = set) }
            }, dismiss, "device-ask", confirm = t(R.string.dev_place_set), problem = { fits(DeviceWords.place(it) != null) })
        }
        DeviceAsk.Kind.Rename -> NameAlert(t(R.string.session_rename_now), ask.device.name, t(R.string.name), { model.does("rename", id, JSONObject().put("name", it)) }, dismiss, "device-ask",
            confirm = t(R.string.session_rename_now), problem = { fits(it.isNotEmpty()) })
        DeviceAsk.Kind.Install -> {
            val ios = ask.device.system == Device.System.Ios
            val resources = LocalResources.current
            NameAlert(t(R.string.dev_install_title), "", if (ios) "/…/App.app" else "/…/app.apk", { path ->
                model.does("install", id, JSONObject().put("path", path), then = resources.getString(R.string.dev_installed, path.trimEnd('/').substringAfterLast('/')))
            }, dismiss, "device-ask", t(if (ios) R.string.dev_install_ios else R.string.dev_install_android), t(R.string.dev_install), problem = { fits(it.isNotEmpty()) })
        }
        is DeviceAsk.Kind.Push -> PushQuestion(kind.name, dismiss) { told ->
            model.does("push", id, JSONObject().put("told", told).also { if (kind.app != null) it.put("app", kind.app) })
        }
    }
}

/** What a notification says, in two lines. */
@Composable
private fun PushQuestion(name: String, dismiss: () -> Unit, send: (JSONObject) -> Unit) {
    val title = rememberTextFieldState(t(R.string.dev_push_hello))
    val words = rememberTextFieldState()
    val told = DeviceWords.notification(title.text.toString(), words.text.toString())
    fun give() {
        dismiss()
        told?.let(send)
    }
    val fields: @Composable ColumnScope.() -> Unit = {
        Words(title, t(R.string.dev_push_title), "device-push-title")
        Words(words, t(R.string.dev_push_says), "device-push-says", last = true)
    }
    val high = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() }
    if (high < 480.dp) MakeSheet(t(R.string.dev_push, name), t(R.string.agent_send), ::give, dismiss, "device-ask", ready = told != null) {
        Column(Modifier.padding(horizontal = Measure.margin), Arrangement.spacedBy(Measure.gap), content = fields)
    } else AlertDialog(dismiss, title = { NameText(t(R.string.dev_push, name), style = Type.title) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Measure.gap), content = fields)
    }, confirmButton = { DialogAnswer(t(R.string.agent_send), "device-ask-save", enabled = told != null, onClick = ::give) },
        dismissButton = { DialogAnswer(t(R.string.cancel), "device-ask-cancel", onClick = dismiss) }, modifier = Modifier.tagged("device-ask"))
}

@Composable
private fun Words(field: TextFieldState, hint: String, tag: String, last: Boolean = false) =
    BasicTextField(field, Modifier.fillMaxWidth().semantics { contentDescription = hint }.tagged(tag), textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue),
        lineLimits = TextFieldLineLimits.SingleLine, keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = if (last) ImeAction.Done else ImeAction.Next), decorator = { written ->
            Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).background(Plane.field, RoundedCornerShape(Measure.corner)).padding(horizontal = Measure.inset, vertical = 10.dp),
                contentAlignment = Alignment.CenterStart) {
                if (field.text.isEmpty()) NameText(hint, color = ink.muted, style = Type.body, maxLines = 1)
                written()
            }
        })

@Composable
private fun Grave(model: DevicesModel, grave: DeviceGrave, dismiss: () -> Unit) = when (grave) {
    is DeviceGrave.Erase -> {
        val done = t(R.string.dev_erased)
        AskBeside(t(R.string.dev_erase_ask, visibleText(grave.device.name)), listOf(Answer(t(R.string.dev_erase), "device-grave") { model.does("erase", grave.device.id, then = done) }), dismiss,
            "device-grave-ask", listOf(t(R.string.dev_erase_line)))
    }
    is DeviceGrave.Delete -> AskBeside(t(R.string.dev_delete_ask, visibleText(grave.device.name)), listOf(Answer(t(R.string.task_delete_yes), "device-grave") { model.does("delete", grave.device.id) }), dismiss,
        "device-grave-ask", listOf(t(if (grave.device.system == Device.System.Ios) R.string.dev_delete_ios else R.string.dev_delete_android)))
    is DeviceGrave.Uninstall -> AskBeside(t(R.string.dev_uninstall_ask, visibleText(grave.app.name)), listOf(Answer(t(R.string.dev_uninstall), "device-grave") { model.uninstalls(grave.app.id, grave.device.id) }), dismiss,
        "device-grave-ask", listOf(t(R.string.dev_uninstall_line, visibleText(grave.device.name))))
}

// A new one

/** Makes a simulator or an emulator: what it is, which system it runs, and what it is called. All of it is chosen already, and can be another. */
@Composable
private fun NewDevice(model: DevicesModel, first: Device.System, leave: () -> Unit) {
    var draft by remember { mutableStateOf(DeviceDraft(first)) }
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf<String?>(null) }
    val name = rememberTextFieldState()
    val scope = rememberCoroutineScope()
    val all = model.kinds
    val why = model.kindless
    val taken = model.list?.devices?.map(Device::name).orEmpty()
    LaunchedEffect(Unit) { model.readsKinds() }
    LaunchedEffect(all, draft, taken) {
        draft = draft.settled(all, taken)
        if (name.text.toString() != draft.name) name.setTextAndPlaceCursorAtEnd(draft.name)
    }
    // What is written is the person's from then on.
    LaunchedEffect(Unit) { snapshotFlow { name.text.toString() }.collect { if (it != draft.name) draft = draft.called(it) } }
    val told = draft.asked(all)
    fun make() {
        if (told == null || busy) return
        busy = true
        failed = null
        scope.launch {
            try {
                model.make(told)
                leave()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failed = (error as? DevicesModel.Refused)?.words
            } finally {
                busy = false
            }
        }
    }
    MakeSheet(t(if (draft.system == Device.System.Ios) R.string.dev_new_ios else R.string.dev_new_android), t(R.string.dev_create), ::make, leave, "device-new", ready = told != null, busy = busy) {
        val versions = draft.versions(all)
        val both = model.list?.let { it.ios.able && it.android.able } == true
        SheetCard(apart = 4.dp) {
            if (both) row("system") {
                ChoiceRow(t(R.string.dev_system), if (draft.system == Device.System.Ios) "iOS" else "Android", "device-new-system") {
                    for ((system, words) in listOf(Device.System.Ios to "iOS", Device.System.Android to "Android")) {
                        item(words, tag = "device-new-system-${system.value}", chosen = draft.system == system) { if (draft.system != system) draft = DeviceDraft(system) }
                    }
                }
            }
            if (all == null && why == null) row("reads") {
                Row(Modifier.fillMaxWidth().padding(horizontal = Measure.inset, vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    NameText(t(R.string.dev_kinds), Modifier.weight(1f), ink.muted, Type.body)
                    TurningRing(tint = ink.muted)
                }
            } else if (versions.isNotEmpty()) {
                row("kind") { KindRow(draft.kinds(all).firstOrNull { it.id == draft.kind }?.name.orEmpty(), draft, all) { draft = draft.copy(kind = it) } }
                row("version") {
                    ChoiceRow(t(if (both) R.string.dev_version else R.string.dev_system), versions.firstOrNull { it.id == draft.version }?.name.orEmpty(), "device-new-version") {
                        for (one in versions) item(one.name, chosen = one.id == draft.version) { draft = draft.copy(version = one.id) }
                    }
                }
                row("name") { FieldRow(t(R.string.name), name, "", "device-new-name") }
            }
        }
        failed?.let { CardNote(it, Modifier.tells(it).tagged("device-new-failed").padding(horizontal = Measure.margin * 2, vertical = Measure.gap), ink.warning) }
        if (versions.isEmpty() && (all != null || why != null)) Column(Modifier.padding(horizontal = Measure.margin * 2, vertical = Measure.gap), Arrangement.spacedBy(12.dp)) {
            val says = saidSentences(why ?: model.list?.means(draft.system)?.why.orEmpty())
            if (says.isNotEmpty()) CardNote(says, Modifier.tells(says))
            PlainAnswer(t(R.string.kit_try_again), tag = "device-new-again", wide = false, onClick = model::readsKinds)
        }
    }
}

/** What it is to be, those of one family together under its name. */
@Composable
private fun KindRow(value: String, draft: DeviceDraft, all: DeviceKinds?, choose: (String) -> Unit) {
    val kinds = draft.kinds(all)
    val families = kinds.map { it.family }.distinct()
    val names = families.associateWith { family ->
        when (family) {
            "phone" -> t(R.string.dev_phones)
            "foldable" -> t(R.string.dev_foldables)
            "tablet" -> t(R.string.dev_tablets)
            "watch" -> t(R.string.dev_watches)
            "tv" -> t(R.string.dev_televisions)
            else -> family
        }
    }
    ChoicesRow(t(R.string.dev_one), value, "device-new-kind") {
        for (family in families) group(names[family].takeIf { families.size > 1 }) {
            for (kind in kinds) if (kind.family == family) item(kind.name, chosen = kind.id == draft.kind) { choose(kind.id) }
        }
    }
}

// Its apps

/** The apps on a device. A press opens one there. */
@Composable
private fun DeviceApps(model: DevicesModel, id: String, logs: (String, String?) -> Unit, leave: () -> Unit) {
    val device = model.device(id)
    var apps by remember { mutableStateOf<List<DeviceApp>?>(null) }
    var why by remember { mutableStateOf<String?>(null) }
    var again by remember { mutableIntStateOf(0) }
    val query = rememberTextFieldState()
    LaunchedEffect(model.uninstalled, again) {
        why = null
        try { apps = DeviceApp.all(model.ask("apps", id)) } catch (error: DevicesModel.Refused) { why = error.words }
    }
    WholeSheet(if (device == null) t(R.string.dev_apps) else t(R.string.dev_apps_on, visibleText(device.name)), leave, "device-apps") { go ->
        val all = apps
        if (all == null || why != null && all.isEmpty()) {
            PlaceState(if (why != null) PlaceState.Failed else PlaceState.Reading, "", Modifier.weight(1f), "device-apps-place", retry = { again++ },
                failed = listOfNotNull(t(R.string.dev_apps_failed), why).joinToString("\n"), empty = PlaceWords(""))
            return@WholeSheet
        }
        SearchField(query, t(R.string.dev_apps_find), "device-apps-search")
        val term = query.text.toString().trim()
        val found = all.filter { term.isEmpty() || it.name.contains(term, ignoreCase = true) || it.id.contains(term, ignoreCase = true) }
        val (system, own) = found.partition(DeviceApp::system)
        if (found.isEmpty() && term.isNotEmpty()) {
            PlaceState(PlaceState.Empty, "", Modifier.weight(1f), failed = "", empty = PlaceWords(t(R.string.home_no_results, term), icon = G.Search))
            return@WholeSheet
        }
        fun launch(app: DeviceApp) {
            model.does("launch", id, JSONObject().put("app", app.id))
            model.show(id)
            go()
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().tagged("device-apps-rows"), contentPadding = PaddingValues(bottom = Measure.margin)) {
            item("own") { SectionTitle(t(R.string.dev_apps_own)) }
            if (own.isEmpty()) item("none") { NameText(t(R.string.dev_apps_none), Modifier.padding(horizontal = Measure.margin, vertical = 10.dp), ink.muted, Type.body) }
            items(own, { it.id }) { AppRow(model, device, it, logs) { launch(it) } }
            if (system.isNotEmpty()) item("system") { SectionTitle(t(R.string.dev_apps_system), Modifier.padding(top = Measure.gap)) }
            items(system, { "system/" + it.id }) { AppRow(model, device, it, logs) { launch(it) } }
        }
    }
}

@Composable
private fun AppRow(model: DevicesModel, device: Device?, app: DeviceApp, logs: (String, String?) -> Unit, launch: () -> Unit) {
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().padding(end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).clickable(onClickLabel = t(R.string.dev_apps_opens), role = Role.Button, onClick = launch).tagged("device-app-" + app.id).heightIn(min = 56.dp)
            .padding(start = Measure.margin, end = Measure.gap, top = 8.dp, bottom = 8.dp), Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
            NameText(visibleText(app.name), style = Type.body, maxLines = 2)
            if (app.id != app.name) Text(app.id, color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
        if (device != null) PageMenu("device-app-more-" + app.id) {
            group {
                item(t(R.string.alert_open), G.Play, onClick = launch)
                item(t(R.string.stop), G.Square) { model.does("end", device.id, JSONObject().put("app", app.id)) }
                item(t(R.string.dev_logs), G.SquareTerminal) { logs(device.id, app.id) }
                if (device.system == Device.System.Ios) item(t(R.string.dev_push_way), G.Bell) { model.asked = DeviceAsk(DeviceAsk.Kind.Push(app.id, app.name), device) }
                more(t(R.string.dev_may), G.Shield, "device-app-may") { permissions(model, device, app) }
                item(t(R.string.dev_copy_id), G.Copy) { context.copy(app.id) }
            }
            if (!app.system) group { item(t(R.string.dev_uninstall_way), G.Trash, danger = true) { model.grave = DeviceGrave.Uninstall(device, app) } }
        }
    }
}

private fun MenuRows.permissions(model: DevicesModel, device: Device, app: DeviceApp) = group {
    val again = t(R.string.dev_may_again)
    for (what in DeviceChoices.permissions(device.system)) more(t(what.name)) {
        group {
            for ((words, allow) in listOf(R.string.net_allow to "yes", R.string.dev_may_not to "no", R.string.dev_may_ask to "ask")) item(t(words)) {
                model.does("permission", device.id, JSONObject().put("app", app.id).put("what", what.value).put("allow", allow), then = again)
            }
        }
    }
}
