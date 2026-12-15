package com.bgnresearch.moonship

import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.CancellationException

@Composable
internal fun Terminals(fleet: Fleet, page: Panel.Terminals) {
    val host = page.host
    val search = remember(page.query) { ClientSearch(page.query) }
    var closing by remember { mutableStateOf<CloseIntent?>(null) }
    val matches = fleet.saved.sortedBy { it !== host }.mapNotNull { computer ->
        val sidebar = computer.sidebar
        val folded = page.folded.filter { it.host === computer && computer.sessions[it.id] === it }
        val order = if (search.empty) sidebar.visibleIds(folded.map { it.id }.toSet()) else sidebar.ordered
        val sessions = order.mapNotNull(computer.sessions::get).filter {
            search.score(it.facts, computer.profile.name, sidebar, computer.online) != null
        }
        if (!search.empty && sessions.isEmpty()) null else computer to sessions
    }
    val pending = fleet.saved.firstNotNullOfOrNull { it.pendingClose }
    val drag = remember(fleet, page) { PaneDrag(fleet, page) }
    Box(Modifier.fillMaxSize().paneDrags(drag)) {
        SessionList(fleet, page, host, drag, search, matches, pending) { closing = it }
        PaneDragStatus(drag, page.scroll)
    }
    closing?.let { target -> TerminalClosePrompt(fleet, target) { closing = null } }
}

@Composable
private fun SessionList(
    fleet: Fleet, page: Panel.Terminals, host: Computer, drag: PaneDrag, search: ClientSearch,
    matches: List<Pair<Computer, List<Session>>>, pending: Computer.PendingClose?, closing: (CloseIntent) -> Unit,
) {
    val focus = LocalFocusManager.current
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.start_sessions), null, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            ActivityTool(fleet, onlyWaiting = true)
            Tool(G.LayoutGrid, t(R.string.terminal_overview)) { fleet.show(host); host.overview(true) }
        }
        if (WindowInsets.ime.getBottom(LocalDensity.current) == 0) Destinations(fleet, host, LaunchPoint.Sessions)
        Row(Modifier.padding(horizontal = 14.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Field(page.query, t(R.string.terminal_filter), Modifier.weight(1f).testTag("terminal-filter"),
                icon = G.Search, submit = { focus.clearFocus() }) { page.query = it }
            if (page.query.isNotEmpty()) Tool(G.X, t(R.string.clear), Modifier.testTag("terminal-filter-clear")) {
                page.query = ""
            }
        }
        LaunchedEffect(page, page.query) {
            if (!page.positioned || !search.empty) {
                val index = if (search.empty) matches.firstOrNull()?.second?.indexOf(host.selectedSession) ?: -1 else -1
                page.scroll.scrollToItem(if (index > 3) index else 0)
                page.positioned = true
            }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("session-list")
            .onGloballyPositioned { drag.viewport = it.boundsInWindow() }, state = page.scroll,
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 12.dp)) {
            if (matches.isEmpty()) item { CopyText(t(R.string.no_results), Modifier.padding(16.dp)) }
            matches.forEach { (computer, sessions) ->
                val collapsed = search.empty && computer in page.collapsed
                val parents = computer.sidebar.parents.values.toSet()
                item("host-" + computer.id) {
                    ComputerHeading(fleet, computer, drag, search.empty, collapsed) {
                        if (collapsed) page.collapsed.remove(computer) else page.collapsed.add(computer)
                    }
                }
                if (!collapsed) items(sessions, key = { computer.id + "/" + it.id }) { session ->
                    val collapsible = search.empty && session.id in parents
                    SessionRow(fleet, session, drag, collapsible, session in page.folded, toggle = {
                        if (!page.folded.remove(session)) page.folded.add(session)
                    }, close = {
                        fleet.cancelPendingClose()
                        closing(CloseIntent(Target(session)))
                    })
                    Rule()
                }
            }
        }
        if (pending != null) Closing(pending.session.host, pending)
    }
}

@Composable
private fun ComputerHeading(
    fleet: Fleet, computer: Computer, drag: PaneDrag, collapsible: Boolean, collapsed: Boolean, toggle: () -> Unit,
) {
    val name = computer.profile.name
    val count = computer.sessions.size
    val permit = localNetwork()
    Row(Modifier.fillMaxWidth().testTag("list-heading-${computer.id}").paneArea(drag, PaneArea.Computer, computer)
        .padding(horizontal = 6.dp, vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
        if (collapsible && count > 0) Tool(if (collapsed) G.ChevronRight else G.ChevronDown,
            t(if (collapsed) R.string.list_show_computer else R.string.list_hide_computer, name),
            Modifier.testTag("fold-host-${computer.id}"), color = ink.muted, onClick = toggle)
        else Glyph(G.Laptop, Modifier.padding(horizontal = 11.dp), tint = computer.indicator())
        Column(Modifier.weight(1f)) {
            Text(name, fontWeight = FontWeight.SemiBold)
            val state = if (count == 0) t(R.string.list_none) else pluralStringResource(R.plurals.terminal_count, count, count)
            CopyText(computer.status() + " · " + state)
        }
        if (!computer.online) Tool(G.Plug, t(R.string.connect), enabled = !computer.connecting) {
            if (computer.profile.needsLan()) permit { fleet.connect(computer) } else fleet.connect(computer)
        } else if (count == 0) Tool(G.Plus, t(R.string.new_terminal)) {
            fleet.show(computer)
            computer.newTerminal()
        }
        if (computer.interactive && computer.profile.isBridge) {
            computer.selectedSession?.takeIf { !it.closing && !it.ended }?.let { selected ->
                Tool(G.CirclePlay, t(R.string.program_title), Modifier.testTag("list-program-${computer.id}")) {
                    if (Target(selected).selected) fleet.open(OpenProgram(selected))
                }
            }
        }
        Tool(G.Settings, t(R.string.manage_computers)) { fleet.open(Panel.Manage(computer)) }
    }
}

@Composable
private fun SessionRow(
    fleet: Fleet, session: Session, drag: PaneDrag, collapsible: Boolean, folded: Boolean, toggle: () -> Unit, close: () -> Unit,
) {
    val host = session.host
    val info = session.facts
    val helper = host.sidebar.parents[session.id]
    val pinned = session.id in host.sidebar.pins
    val unread = session.id in host.sidebar.unseen
    val icon = when {
        info.needsAttention -> G.Bell
        pinned -> G.Pin
        helper != null -> G.Bot
        else -> G.Terminal
    }
    val tone = when {
        info.needsAttention -> ink.warning
        session.active -> ink.tint
        else -> ink.quiet
    }
    val folder = info.folder.ifEmpty { info.app.ifEmpty { info.program } }
    val state = if (info.exitStatus != null) t(R.string.exited)
        else activityGroup(info, host.online)?.let { t(it.title) }
    val helperText = helper?.let { t(R.string.list_helper) + " #$it" }
    val badge = if (pinned) t(R.string.list_pinned) else null
    val summary = listOfNotNull(state, helperText, badge, folder.ifEmpty { null }).joinToString(" · ")
    Row(Modifier.fillMaxWidth().padding(start = if (helper == null || largeText) 0.dp else 18.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Detail(
            "${session.id}  ${info.label}", subtitle = summary, icon = icon,
            modifier = Modifier.weight(1f).testTag("select-${session.id}")
                .paneArea(drag, PaneArea.Row, host, session).semantics { selected = session.active },
            tone = tone, hint = false, enabled = !session.closing,
            end = if (session.active) ({ Glyph(G.Check, tint = ink.good) }) else if (unread) ({
                val hint = t(R.string.list_unread)
                Glyph(G.CircleDot, Modifier.semantics { contentDescription = hint }, tint = ink.tint, size = 14.dp)
            }) else null,
        ) {
            if (host.sessions[session.id] === session && !session.closing) fleet.show(host, session.id)
        }
        if (host.interactive && host.profile.isBridge && host.sessions.size > 1 && !session.closing) {
            Tool(G.GripVertical, t(R.string.pane_move_name, info.label), Modifier.testTag("list-move-${session.id}")
                .paneArea(drag, PaneArea.Row, host, session), color = ink.muted) {
                if (Target(session).valid) fleet.open(MovePanel(session))
            }
        }
        Column {
            if (collapsible) Tool(if (folded) G.ChevronRight else G.ChevronDown,
                t(if (folded) R.string.list_show_helpers else R.string.list_hide_helpers, info.label),
                Modifier.testTag("fold-helpers-${session.id}"), color = ink.muted, onClick = toggle)
            if (host.interactive && !session.closing) Tool(G.X, t(R.string.list_close, info.label),
                Modifier.testTag("list-close-${session.id}"), color = ink.muted, onClick = close)
        }
    }
}

/** Capture on the user's tap. Another helper can appear before the
 * confirmation window gets its first frame, even on a healthy link. */
internal class CloseIntent(val target: Target) {
    val helpers = target.host.sidebar.helpers(target.id)
    val originals = helpers.map { target.host.sessions[it] }
    val name = visibleText(target.session.tabTitle)
}

private fun Session.unwrittenFiles(untitled: String): Set<String> = buildSet {
    for (tab in documents) if (tab.dirty || tab.saving) add(tab.path)
    for (editor in projectDrafts) if (editor.dirty || editor.requiresCheck) add(editor.path)
    fileDraft?.let { if (it.changed || it.uncertain) add(it.name.ifBlank { untitled }) }
}

@Composable
internal fun TerminalClosePrompt(fleet: Fleet, intent: CloseIntent, cancel: () -> Unit) {
    val context = LocalContext.current
    val target = intent.target
    val host = target.host
    val helpers = intent.helpers
    val originals = intent.originals
    var include by remember(intent) { mutableStateOf(false) }
    var foreground by remember(intent) { mutableStateOf<Reply.Foreground?>(null) }
    LaunchedEffect(intent) {
        if (!target.valid || !host.profile.isBridge) return@LaunchedEffect
        try {
            val status = host.request(Request.foreground(target.id)) as? Reply.Foreground
            if (target.valid) foreground = status
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // Keep the conservative warning when a process name is unavailable.
        }
    }
    val label = t(R.string.list_label, "#${target.id} " + intent.name, host.profile.name)
    val untitled = t(R.string.file_new)
    val sessions = if (include) listOf(target.session) + originals.filterNotNull() else listOf(target.session)
    val drafts = sessions.flatMap { session ->
        session.unwrittenFiles(untitled).map { name -> "#${session.id} · " + visibleText(name) }
    }
    fun confirm() {
        val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
        cancel()
        if (!target.valid || fleet.lookup(host.id) !== host || fleet.locked || helpers != host.sidebar.helpers(target.id) ||
            helpers.indices.any { originals[it] == null || originals[it] !== host.sessions[helpers[it]] }
        ) fleet.notice = R.string.target_changed
        else {
            val owner = fleet.panel
            fleet.cancelPendingClose()
            if (owner == null && fleet.selected === host && host.overview) host.overview(false)
            val scheduled = host.scheduleClose(target.id, helpers, accessible, includeHelpers = include) {
                fleet.panel === owner && !fleet.locked && fleet.lookup(host.id) === host &&
                    (owner is Panel.Terminals || owner == null && fleet.selected === host) &&
                    fleet.notice == null && host.notice == null && !host.overview
            }
            if (!scheduled) fleet.notice = R.string.target_changed
        }
    }
    AlertDialog(
        onDismissRequest = cancel,
        title = { Text(t(R.string.terminal_close)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(t(R.string.terminal_close_question, label), fontWeight = FontWeight.SemiBold)
                foreground?.program?.filterNot(Char::isISOControl)?.take(160)?.takeIf(String::isNotBlank)?.let {
                    CopyText(t(R.string.close_program, it), Modifier.testTag("close-program"))
                }
                if (foreground?.running != false && !target.session.ended) {
                    CopyText(t(R.string.close_busy), color = ink.warning)
                }
                if (drafts.isNotEmpty()) {
                    CopyText(t(R.string.close_unsaved_files, drafts.joinToString("\n")),
                        Modifier.testTag("close-unsaved-files"), color = ink.warning)
                }
                Text(if (include) pluralStringResource(R.plurals.terminal_close_helpers, helpers.size, helpers.size)
                    else t(R.string.terminal_close_warn))
                if (helpers.isNotEmpty()) {
                    Toggle(t(R.string.close_helpers, helpers.size), include, Modifier.testTag("close-helpers"),
                        subtitle = if (!include) t(R.string.close_keep_helpers) else null) { include = it }
                    if (include) originals.filterNotNull().forEach { helper ->
                        CopyText(helper.paneLabel, Modifier.testTag("close-helper-${helper.id}"))
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = ::confirm, modifier = Modifier.testTag("confirm-action")) {
                Text(t(if (include) R.string.close_group else R.string.close),
                    color = ink.danger, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = { TextButton(onClick = cancel) { Text(t(R.string.cancel)) } },
        containerColor = ink.layer,
    )
}
