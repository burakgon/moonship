package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.TabChip
import com.bgnresearch.moonship.kit.TabChips
import com.bgnresearch.moonship.kit.tells

/** The top of a session, one row and never a second: the way back, or where a list stands beside it the sign that puts that away and brings it back; the workspace's
 * tabs with the open one in sight; a new tab; where there is room for a column at the other side, the sign of that; and "…" with all the rest. What the person reads
 * and writes under it never moves for what this row has to say. */
@Composable
internal fun SessionTop(state: WorkspaceState) = OneRow {
    val host = state.host
    val fleet = state.fleet
    val frame = LocalFrame.current
    val focus = LocalFocusManager.current
    val current = host.selectedSession
    val tabs = shownTabs(host.projects.tabs.filter { it in host.sessions }, host.together, host.selected)
    val files = host.projects.documents
    val document = current?.document
    val actions = remember(host) { ProjectActions(state.fleet, host) }
    val clock = planClock(0)
    val ws = host.projects.active?.takeIf { it.id.isNotEmpty() && host.board.able }
    LaunchedEffect(actions, ws?.folder, host.connectionId, host.interactive) { if (ws != null) actions.read(ws) }
    val running = ws?.let(actions::running).orEmpty()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(actions, ws?.id, host.connectionId, host.interactive, running) {
        if (ws != null && running.isNotEmpty()) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { actions.follow(ws, running) }
    }
    val chips = tabs.mapNotNull { tab -> chip(host, tab) } + files.map { chip(it, files) }
    fun file(id: String) = files.firstOrNull { it.chipId == id }
    fun session(id: String) = tabs.firstOrNull { it.chipId == id }?.let { host.sessions[it.target] }
    Row(Modifier.fillMaxWidth().height(Measure.target).testTag("session-top"), verticalAlignment = Alignment.CenterVertically) {
        if (frame.panes) HeadControl(G.PanelLeft, t(if (frame.away) R.string.session_show_list else R.string.session_hide_list), tag = "list-toggle") {
            fleet.putList(!frame.away)
        } else HeadControl(G.ChevronLeft, t(R.string.back), tag = "workspace-back") { fleet.leave() }
        TabChips(chips, document?.chipId ?: tabs.firstOrNull { it.target == host.selected }?.chipId, { id ->
            focus.clearFocus()
            val session = session(id)
            if (session == null) file(id)?.select()
            else if (host.sessions[session.id] === session && !session.closing) host.select(session.id)
        }, Modifier.weight(1f), "workspace-tabs") { id ->
            val session = session(id)
            if (session != null) {
                val sleeping = host.sleeping
                if (host.facts[session.id]?.conversation == true) putRows(host, session.id, clock)
                turnRows(fleet, host, session.id)
                tabRows(!session.raw, { state.rename = Target(session) }, { session.copyNumber(); host.notice = R.string.copied }, { sleepRow(it, sleeping.offer(listOf(session.id)), sleeping::say) { offer ->
                    sleeping.act(state.fleet, offer, ofList = false)
                } }) { state.close(session) }
            }
            else file(id)?.let { tab -> fileRows(!tab.saving) { tab.close() } }
        }
        if (current != null) TurnedSign(state, current)
        NewTabControl(state)
        if (current != null && frame.third) HeadControl(G.PanelRight, t(if (fleet.panelOpen) R.string.session_hide_side else R.string.session_show_side), tag = "panel-toggle") {
            fleet.panelOpen = !fleet.panelOpen
        }
        if (current != null) SessionMenu(state, Target(current), actions)
    }
}

/** "+": a new tab, of what its menu offers. A computer reached by plain SSH has nothing to choose: there it is a Terminal at once. While
 * one is on its way a ring turns in its place, and nothing else says so. */
@Composable
private fun NewTabControl(state: WorkspaceState) {
    val host = state.host
    val focus = LocalFocusManager.current
    val menu = newTabMenu(state)
    var open by remember(host) { mutableStateOf(false) }
    val opening = host.openingTerminal
    val name = t(R.string.session_new_tab)
    // A press on it is answered to the ear too.
    val heard = if (opening) Modifier.tells(name) else Modifier
    LaunchedEffect(host, host.connectionId, host.interactive, host.agentProfiles != null) { if (host.interactive && host.profile.isBridge) host.readAgents() }
    Box {
        RoundTarget(G.Plus, name, Color.Transparent, ink.text, heard, "workspace-new-tab", host.interactive, chosen = null, busy = opening) {
            focus.clearFocus()
            if (host.profile.isBridge) {
                menu.opening()
                open = true
            } else state.stateNewTab()
        }
        MenuPopup(open, { open = false }, head = true, rows = menu.rows)
    }
}

/** The panes a wide window shows together, one list for each Split. On a phone, and while one pane has the window, every pane is a tab. */
private val Computer.together: List<List<Int>>
    get() = if (!expanded || zoomed) emptyList() else sidebar.rows.filter { it.ids.size > 1 }.flatMap { row -> row.ids.map { row.groupFor(it).ids }.distinct() }

/** One tab of the row: the Terminal it goes to, and those that are seen with it. */
internal class ShownTab(val target: Int, val panes: List<Int>) {
    /** It stays the same one whichever of its panes is in front. */
    val id get() = panes.first()
    val chipId get() = "tab $id"
}

/** The tabs in the computer's [order]; panes that are seen [together] are one of them, where the first stands, and go to the one that
 * is [selected] among them. */
internal fun shownTabs(order: List<Int>, together: List<List<Int>>, selected: Int?): List<ShownTab> = order.mapNotNull { id ->
    val panes = together.firstOrNull { id in it }?.filter(order::contains) ?: listOf(id)
    if (panes.first() != id) null else ShownTab(selected?.takeIf(panes::contains) ?: id, panes)
}

/** A bare Terminal has its own sign: nothing in it says how it goes, and no agent is in it. */
internal fun bareShell(signal: Signal, agent: AgentProgram?, chat: Boolean, status: String, conversation: Boolean) =
    signal == Signal.None && agent == null && !chat && status.isEmpty() && !conversation

/** What a Terminal's tab shows and says. Of several panes the one that asks for the person most gives the sign. */
@Composable
private fun chip(host: Computer, tab: ShownTab): TabChip<String>? {
    val session = host.sessions[tab.target] ?: return null
    val speaks = tab.panes.mapNotNull(host.sessions::get).maxByOrNull { it.signal } ?: session
    val facts = speaks.facts
    val agent = AgentProgram.told(facts.app, facts.program)
    val status = Status.of(speaks.signal)
    val name = visibleText(session.tabTitle)
    val until = if (status == Status.Limit) speaks.plan?.let { planWords(it, System.currentTimeMillis()) } else null
    val apart = host.projects.listing.workspace(tab.target)?.takeIf { it.apart }
    val on = apart?.let { visibleText(it.branchOn) }?.takeIf { it.isNotEmpty() }?.let { t(R.string.list_branch, it) }
    return TabChip(tab.chipId, if (tab.panes.size > 1) "$name +${tab.panes.size - 1}" else name, status, agent,
        bareShell(speaks.signal, agent, speaks.id in host.sidebar.chats, facts.status, facts.conversation),
        value = listOfNotNull(until, agent?.label?.takeIf { it != name }, on).joinToString(", "), tag = "workspace-tab-${tab.id}", branch = apart != null)
}

/** A file's tab: its name, as much of its folder as tells it from another of that name, and whether it is saved. */
@Composable
private fun chip(file: WorkspaceFile, files: List<WorkspaceFile>) =
    TabChip(file.chipId, visibleText(file.title(files)), icon = G.FileCode, unsaved = file.dirty,
        value = if (file.dirty) t(R.string.session_unsaved) else "", tag = "file-tab-${file.path}")

private val WorkspaceFile.chipId get() = "file ${owner.id} $absolute"

/** A session with no tab open: how it is with the computer in one quiet sentence, and the one thing to do about it. */
@Composable
internal fun NoTab(state: WorkspaceState, modifier: Modifier = Modifier) {
    val host = state.host
    val fleet = state.fleet
    val connect = connecting(fleet)
    val menu = newTabMenu(state)
    val first = host.first
    val away = first.failure?.takeIf { !host.online && !host.connecting }
    var restarted by remember(host) { mutableStateOf(false) }
    val place = when {
        away != null -> PlaceState.Empty
        host.openingTerminal -> PlaceState.Reading
        else -> PlaceState.of(host.interactive, host.connecting, able = true, read = true, failed = false, empty = true)
    }
    val words = when (away) {
        null -> if (host.profile.isBridge) PlaceWords(t(R.string.session_no_tab), action = t(R.string.session_new_tab), menu = menu.rows, run = menu.opening)
            else PlaceWords(t(R.string.session_no_tab), action = t(R.string.session_new_terminal)) { state.stateNewTab() }
        Failure.Keeper -> PlaceWords(host.profile.name, t(away.message()), t(R.string.session_review)) { restarted = true }
        Failure.Authentication, Failure.BadKey -> PlaceWords(host.profile.name, t(away.message()), t(R.string.session_sign_in)) { fleet.signIn(first) }
        Failure.Expired, Failure.Forgotten -> PlaceWords(host.profile.name, why(host, under = true), t(R.string.net_again)) { fleet.network.again(first) }
        Failure.Installation, Failure.Identity, Failure.HostKey -> PlaceWords(host.profile.name, why(host), t(R.string.home_computer_settings)) { fleet.open(Panel.Manage(first)) }
        else -> PlaceWords(host.profile.name, why(host), t(R.string.kit_try_again)) { connect(host) }
    }
    PlaceState(place, host.profile.name, modifier, "no-tab", connect = { connect(host) }, failed = "", empty = words)
    if (restarted) AskBeside(t(R.string.session_review), listOf(Answer(t(R.string.continue_action), "no-tab-review", danger = false) { first.acceptKeeper() }),
        { restarted = false }, "no-tab-ask", listOf(t(R.string.keeper_warning)))
}

/** The ground of what is chosen among tabs and rows that stand on a page. */
internal val activeTab: Color @Composable get() = when {
    !ink.dark -> ink.text.copy(alpha = .07f)
    ink.base == Color.Black -> Color(0xFF1C1C1E)
    else -> ink.layer
}
