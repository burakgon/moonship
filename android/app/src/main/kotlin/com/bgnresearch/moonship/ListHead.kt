package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Hint
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.keepsFocus
import kotlinx.coroutines.launch

/** The computers the list shows: one chosen in the head, else all of them. */
internal fun Fleet.listed(): List<Computer> = listOnly?.let { id -> saved.filter { it.id == id }.ifEmpty { null } } ?: saved

/** Whether the list can be filtered: by the marks its computers keep, which one with an older Moonship does not, and one without it has no agents to tell. A
 * computer that has not said yet is taken for one that does. */
internal fun Fleet.filters(): Boolean = listed().any { it.profile.isBridge && (it.board.marks != null || !it.interactive || !it.projects.read) }

/** What the list can be of, in the order of its menu, each by its name. */
private val FILTERS = listOf("all" to R.string.list_filter_all, "needs" to R.string.list_filter_needs, "working" to R.string.list_filter_working,
    "today" to R.string.list_filter_today, "archived" to R.string.home_archived)

/** The name of the filter that holds, or null where all is shown. */
@Composable
internal fun filterName(filter: String): String? = FILTERS.firstOrNull { it.first == filter && filter != "all" }?.let { t(it.second) }

/** The list's head: whose list it is, which the name's menu changes, and what is new and what is shown at its end. [lone] is the computer whose list it is, where
 * it is of one, and [gone] whether that is away. */
@Composable
internal fun ListHead(fleet: Fleet, lone: Computer?, gone: Boolean, connect: (Computer) -> Unit) {
    val filters = fleet.filters()
    val state = when {
        lone == null -> null
        gone -> t(if (lone.connecting) R.string.home_connecting else R.string.offline)
        lone.profile.isBridge -> null
        else -> lone.profile.mode.label
    }
    val filter = if (filters) filterName(prefs.listFilter) else null
    PageHead(lone?.profile?.name?.let(::visibleText) ?: t(R.string.tab_agents),
        subtitle = if (state != null && filter != null) t(R.string.home_filtered, state, filter) else state ?: filter,
        tag = "list-computer", menu = { headRows(fleet, lone, connect) }) {
        if (filters) Filter()
        if (lone?.profile?.isBridge == false) HeadControl(G.Plus, t(R.string.home_new_shell), tag = "new-shell", enabled = lone.interactive) {
            fleet.show(lone)
            lone.openShell()
        } else HeadControl(G.Plus, t(R.string.new_workspace_title), tag = "new-workspace") {
            // From the computer in front it begins at the project that is open there.
            fleet.newWorkspace(lone?.takeIf { it.projects.available && it !== fleet.selected })
        }
    }
}

/** Which computers the list is of; and for one that is shown alone what its heading offers where there are several, for it has none. */
private fun MenuRows.headRows(fleet: Fleet, lone: Computer?, connect: (Computer) -> Unit) {
    if (fleet.saved.size > 1) group {
        item(t(R.string.list_all_computers), tag = "list-computer-all", chosen = lone == null) { fleet.listOnly = null }
        for (host in fleet.saved) item(visibleText(host.profile.name), tag = "list-computer-${host.id}", chosen = host === lone,
            note = if (host.interactive) null else t(if (host.connecting) R.string.home_connecting else R.string.offline)) { fleet.listOnly = host.id }
    }
    if (lone != null) computerRows(fleet, lone, connect)
    group { item(t(R.string.add_computer_menu), G.Plus, "list-add-computer") { fleet.open(Panel.Add) } }
}

/** What a computer offers in the list: what can be opened there, and the computer itself. */
internal fun MenuRows.computerRows(fleet: Fleet, host: Computer, connect: (Computer) -> Unit) {
    group {
        if (host.interactive && !host.profile.isBridge) item(t(R.string.home_new_shell), G.Plus) {
            fleet.show(host)
            host.openShell()
        }
        if (host.interactive && host.projects.available) {
            item(t(R.string.home_new_workspace), G.Plus) { fleet.newWorkspace(host) }
            item(t(R.string.home_open_folder), G.FolderPlus, "computer-open-folder") { fleet.open(AddProject(host)) }
            if (host.conversations.able) item(t(R.string.home_resume), G.RotateCcw, "computer-resume") { fleet.resume(host) }
        }
    }
    group {
        if (host.online || host.connecting) item(t(R.string.home_disconnect), G.Unplug) { host.disconnect() }
        else item(t(R.string.connect), G.Plug) { connect(host) }
        item(t(R.string.home_computer_settings), G.Settings, "computer-settings") { fleet.open(Panel.Manage(host)) }
    }
}

/** What the list shows: all, or what needs the person, works, was looked at today, or is archived; and what it leaves out. The icon is filled while any of that
 * holds something back. */
@Composable
private fun Filter() {
    val prefs = prefs
    var open by remember { mutableStateOf(false) }
    val name = t(R.string.list_filter)
    Box {
        HeadControl(G.ListFilter, filterName(prefs.listFilter)?.let { "$name, $it" } ?: name, tag = "list-filter",
            on = prefs.listFilter != "all" || prefs.hideDone || prefs.hideEmpty) { open = true }
        MenuPopup(open, { open = false }) {
            group { for ((filter, words) in FILTERS) item(t(words), tag = "filter-$filter", chosen = prefs.listFilter == filter) { prefs.listFilter(filter) } }
            group {
                item(t(R.string.list_hide_done), tag = "filter-hide-done", chosen = prefs.hideDone) { prefs.hideDone(!prefs.hideDone) }
                item(t(R.string.list_hide_empty), tag = "filter-hide-empty", chosen = prefs.hideEmpty) { prefs.hideEmpty(!prefs.hideEmpty) }
            }
        }
    }
}

/** What is typed in the list's search. The rows are found by [Fleet.search], which a press on what was found empties; this is that with its caret and its
 * keyboard, held where a fold or a turn of the device does not make it anew. */
private val typed = TextFieldState()

/** The search, right under the head: what is typed there finds rows, tabs, files that are open and past conversations of all the computers shown. */
@Composable
internal fun SearchRow(fleet: Fleet, beside: Boolean) {
    val focus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    var typing by remember { mutableStateOf(false) }
    val name = t(R.string.search)
    LaunchedEffect(fleet) {
        var told = fleet.search
        if (typed.text.toString() != told) typed.setTextAndPlaceCursorAtEnd(told)
        launch {
            snapshotFlow { typed.text.toString() }.collect {
                told = it
                fleet.search = it
            }
        }
        snapshotFlow { fleet.search }.collect {
            if (it != told) {
                told = it
                typed.setTextAndPlaceCursorAtEnd(it)
            }
        }
    }
    LaunchedEffect(fleet.searchFocus) {
        if (!fleet.searchFocus) return@LaunchedEffect
        focus.requestFocus()
        fleet.searchFocus = false
    }
    // Back first shows the whole list again; beside the work only while one is at it.
    BackHandler(fleet.search.isNotEmpty() && (typing || !beside)) {
        typed.clearText()
        manager.clearFocus()
    }
    Row(Modifier.padding(start = Measure.margin, end = Measure.margin, bottom = 8.dp).fillMaxWidth().heightIn(min = Measure.target).background(Plane.field, CircleShape),
        verticalAlignment = Alignment.CenterVertically) {
        BasicTextField(typed, Modifier.weight(1f).keepsFocus(typed, asks = false, focus) { typing = it }.onPreviewKeyEvent { key ->
            if (key.key != Key.Escape) return@onPreviewKeyEvent false
            if (key.type == KeyEventType.KeyDown) if (typed.text.isEmpty()) manager.clearFocus() else typed.clearText()
            true
        }.semantics { contentDescription = name }.testTag("workspace-search"), textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue),
            lineLimits = TextFieldLineLimits.SingleLine, keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search),
            onKeyboardAction = { manager.clearFocus() }, decorator = { words ->
                // Its words begin where those of the rows do.
                Row(Modifier.heightIn(min = Measure.target).padding(start = Measure.inset, end = 8.dp), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                    Glyph(G.Search, tint = ink.muted, size = 18.dp)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (typed.text.isEmpty()) Hint(name)
                        words()
                    }
                }
            })
        if (typed.text.isNotEmpty()) HeadControl(G.X, t(R.string.clear), tag = "workspace-search-clear") { typed.clearText() }
    }
}
