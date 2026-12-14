package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.core.net.toUri
import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import java.net.URI

internal fun Facts.searchable(): String {
    val activity = when (status) {
        "working" -> "working running çalışıyor"
        "blocked" -> "blocked waiting question bekliyor soru"
        "error" -> "error failure hata"
        "done" -> "done finished bitti tamamlandı"
        "idle" -> "idle boşta"
        else -> ""
    }
    return listOf(label, folder, program, name, title, kind, app, status, message, activity,
        if (needsAttention) "attention dikkat" else "").joinToString(" ")
}

@Composable
internal fun Terminals(fleet: Fleet, host: Computer) {
    var query by remember { mutableStateOf("") }
    val filter = query.trim()
    val number = filter.removePrefix("#").toIntOrNull()
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.start_sessions), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(G.LayoutGrid, t(R.string.terminal_overview)) { fleet.show(host); host.overview(true) }
            Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { fleet.show(host); host.newTerminal() }
        }
        Destinations(fleet, host, LaunchPoint.Sessions)
        Field(query, t(R.string.terminal_filter), Modifier.padding(horizontal = 14.dp, vertical = 6.dp), icon = G.Search) {
            query = it
        }
        val computers = fleet.saved.sortedBy { it !== host }
        val matches = computers.mapNotNull { computer ->
            val list = computer.sidebar.ordered.mapNotNull { computer.sessions[it] }.filter {
                when {
                    filter.isEmpty() -> true
                    number != null -> it.id == number
                    else -> (it.facts.searchable() + " " + computer.profile.name).contains(filter, ignoreCase = true)
                }
            }
            if (computer !== host && list.isEmpty()) null else computer to list
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 10.dp, vertical = 12.dp)) {
            matches.forEach { (computer, sessions) ->
                item("host-" + computer.id) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(computer.profile.name, Modifier.weight(1f), color = ink.muted, fontWeight = FontWeight.Medium)
                        Tool(G.Settings, t(R.string.manage_computers)) { fleet.open(Panel.Manage(computer)) }
                    }
                    if (sessions.isEmpty()) CopyText(t(R.string.no_results), Modifier.padding(16.dp))
                }
                items(sessions, key = { computer.id + "/" + it.id }) { session ->
                    val info = session.facts
                    val folder = info.folder.ifEmpty { info.app.ifEmpty { info.program } }
                    val helper = computer.sidebar.parents[session.id]
                    val icon = when {
                        info.needsAttention -> G.Bell
                        session.id in computer.sidebar.pins -> G.Pin
                        helper != null -> G.Bot
                        else -> G.Terminal
                    }
                    val tone = when {
                        info.needsAttention -> ink.warning
                        session.active -> ink.tint
                        else -> ink.quiet
                    }
                    Detail(
                        "${session.id}  ${info.label}", subtitle = folder.ifEmpty { null }, icon = icon,
                        modifier = Modifier.padding(start = if (helper == null) 0.dp else 24.dp).testTag("select-${session.id}"),
                        tone = tone, hint = false,
                        end = {
                            if (session.active) Glyph(G.Check, tint = ink.good)
                            else if (session.id in computer.sidebar.unseen) Glyph(G.CircleDot, tint = ink.tint, size = 14.dp)
                        },
                    ) { fleet.show(computer, session.id) }
                    Rule()
                }
            }
        }
    }
}

@Composable
internal fun Tools(fleet: Fleet) {
    val host = fleet.selected ?: return
    Page(t(R.string.workspace_tools), fleet::back, host.profile.name) {
        QuickTools(fleet, host)
        if (host.profile.isBridge) host.selectedSession?.let { session ->
            Group {
                OpenProjectFile(fleet, session)
                Rule()
                NewAgentTab(fleet, session)
                Rule()
                DesktopTabsLink(fleet, session)
            }
        }
        Group {
            LiveLink(fleet, host)
            Rule()
            SimulatorLink(fleet, host)
        }
        ToolLinks(fleet, host)
    }
}

@Composable
internal fun ToolLinks(fleet: Fleet, host: Computer) {
    Group {
        Detail(t(R.string.all_terminals), icon = G.List) { fleet.open(Panel.Terminals(host)) }
        Rule()
        Detail(t(R.string.manage_computers), icon = G.Laptop) { fleet.open(Panel.Manage(host)) }
        Rule()
        Detail(t(R.string.diagnostics), icon = G.Activity) { fleet.open(Panel.Diagnostics(host)) }
        Rule()
        Detail(t(R.string.settings), icon = G.Settings) { fleet.open(Panel.Settings) }
    }
}

@Composable
internal fun NewAgentTab(fleet: Fleet, source: Session, dismiss: () -> Unit = {}) {
    Detail(t(R.string.agent_tab_new), Modifier.testTag("agent-tab-new"), icon = G.PanelsTopLeft,
        enabled = Target(source).selected && source.facts.exitStatus == null && source.facts.folder.isNotBlank()) {
        dismiss()
        fleet.open(AgentTabPage(source))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Sheet(title: String, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = dismiss, sheetState = rememberBottomSheetState(
            SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded),
        ),
        containerColor = ink.base, contentColor = ink.text,
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 26.dp),
            verticalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), fontWeight = FontWeight.SemiBold, fontSize = 20.sp,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
                Tool(G.X, t(R.string.close), onClick = dismiss)
            }
            content()
        }
    }
}

@Composable
private fun ActionSheet(state: WorkspaceState, target: Target) {
    val context = LocalContext.current
    val terminal = target.session
    val host = target.host
    val id = target.id
    val canEdit = target.selected && host.profile.isBridge
    val row = host.sidebar.rows.indexOfFirst { id in it.ids }
    val split = host.sidebar.rows.getOrNull(row)?.ids?.size?.let { it > 1 } == true
    val pinned = id in host.sidebar.pins
    val title = terminal.facts.label
    val dismiss = { state.actions = null }
    fun perform(request: Request) {
        dismiss()
        if (canEdit) host.perform(request) else host.notice = R.string.target_changed
    }
    Sheet(title, dismiss) {
        QuickTools(state.fleet, host, terminal, dismiss)
        Group {
            LiveLink(state.fleet, host, dismiss = dismiss)
            Rule()
            SimulatorLink(state.fleet, host, dismiss)
        }
        if (host.profile.isBridge) Group {
            OpenProjectFile(state.fleet, terminal, dismiss)
            Rule()
            NewAgentTab(state.fleet, terminal, dismiss)
            Rule()
            DesktopTabsLink(state.fleet, terminal, dismiss)
        }
        Group {
            Detail(t(R.string.compose), Modifier.testTag("compose-command"), icon = G.SquarePen) { dismiss(); state.composing = target }
            Rule()
            Detail(t(R.string.terminal_find), icon = G.Search) { dismiss(); state.finding = target }
            Rule()
            Detail(t(R.string.paste), icon = G.ClipboardPaste, enabled = terminal.acceptsInput) {
                dismiss(); state.paste(terminal, context.pasted())
            }
            Rule()
            Detail(t(R.string.terminal_copy), icon = G.Copy) {
                val text = terminal.view?.visibleText ?: terminal.screen?.text
                if (text != null) { context.copy(text); host.notice = R.string.copied }
                dismiss()
            }
            Rule()
            Detail(t(R.string.terminal_select), icon = G.TextCursorInput) { dismiss(); terminal.view?.selectAll() }
            Rule()
            Detail(t(R.string.bar_title), Modifier.testTag("edit-key-bar"), icon = G.Keyboard) {
                dismiss()
                state.fleet.open(Panel.KeyBar)
            }
        }
        Section(t(R.string.workspace_tools))
        Group {
            Detail(t(R.string.new_terminal), subtitle = terminal.facts.folder, icon = G.Plus, enabled = target.valid) {
                dismiss(); host.newTerminal(terminal.facts.folder)
            }
            if (host.profile.isBridge) {
                Rule()
                Detail(t(R.string.split_right), icon = G.Columns2, enabled = canEdit) {
                    perform(Request.beside(id, Side.Right, terminal.facts.folder))
                }
                Rule()
                Detail(t(R.string.split_below), icon = G.Rows2, enabled = canEdit) {
                    perform(Request.beside(id, Side.Down, terminal.facts.folder))
                }
                if (split) {
                    Rule()
                    Detail(t(R.string.balance_panes), icon = G.LayoutGrid, enabled = canEdit) {
                        perform(Request.balance(id))
                    }
                    Rule()
                    Detail(t(R.string.detach_pane), icon = G.PanelsTopLeft, enabled = canEdit) {
                        perform(Request.tab(id, row + 1))
                    }
                }
            }
            if (split && host.expanded) {
                Rule()
                Detail(t(if (host.zoomed) R.string.terminal_restore else R.string.terminal_zoom), icon = G.Expand) {
                    dismiss(); host.zoom()
                }
            }
            Rule()
            Detail(t(if (host.fullScreen) R.string.exit_full_screen else R.string.full_screen), icon = G.Maximize) {
                dismiss(); host.full()
            }
            if (host.sidebar.ordered.size > 1) {
                Rule()
                Detail(t(R.string.float_terminal), icon = G.PictureInPicture2) {
                    dismiss()
                    state.selectPreview = true
                    host.overview(true)
                }
            }
        }
        if (host.profile.isBridge) Group {
            Detail(t(R.string.rename), icon = G.Pencil, enabled = canEdit) {
                dismiss(); state.rename = target
            }
            Rule()
            Detail(t(if (pinned) R.string.unpin else R.string.pin), icon = if (pinned) G.PinOff else G.Pin,
                enabled = canEdit) { perform(Request.pin(id, !pinned)) }
            if (row > 0) {
                Rule()
                Detail(t(R.string.move_earlier), icon = G.ArrowUp, enabled = canEdit) {
                    perform(Request.move(id, row - 1))
                }
            }
            if (row >= 0 && row < host.sidebar.rows.lastIndex) {
                Rule()
                Detail(t(R.string.move_later), icon = G.ArrowDown, enabled = canEdit) {
                    perform(Request.move(id, row + 1))
                }
            }
        }
        Section(t(R.string.terminal_history))
        Group {
            Detail(t(R.string.terminal_top), icon = G.ChevronsUp) { dismiss(); terminal.view?.scrollToTop() }
            Rule()
            Detail(t(R.string.terminal_prompt_prev), icon = G.ArrowUp) { dismiss(); terminal.view?.jumpPrompt(false) }
            Rule()
            Detail(t(R.string.terminal_prompt_next), icon = G.ArrowDown) { dismiss(); terminal.view?.jumpPrompt(true) }
            Rule()
            Detail(t(R.string.terminal_live), icon = G.ChevronsDown) { dismiss(); terminal.view?.scrollToBottom() }
            Rule()
            Detail(t(R.string.terminal_clear), icon = G.Trash, enabled = target.valid) { dismiss(); state.clear = target }
        }
        ToolLinks(state.fleet, host)
        Action(t(R.string.terminal_close), icon = G.X, danger = true, enabled = target.valid) {
            dismiss(); state.closing = target
        }
    }
}

@Composable
internal fun WorkspaceDialogs(state: WorkspaceState) {
    val host = state.host
    val context = LocalContext.current
    state.actions?.let { ActionSheet(state, it) }
    state.rename?.let { target ->
        var text by remember(target) { mutableStateOf(target.session.facts.name) }
        val cancel = { state.rename = null }
        AlertDialog(
            onDismissRequest = cancel, title = { Text(t(R.string.rename)) },
            text = { Field(text, t(R.string.terminal_name), focus = true) { text = it.take(256) } },
            confirmButton = {
                TextButton(onClick = {
                    if (target.valid) host.perform(Request.rename(target.id, text.trim()))
                    cancel()
                }, enabled = target.valid && text.none(Char::isISOControl)) { Text(t(R.string.save)) }
            },
            dismissButton = { TextButton(onClick = cancel) { Text(t(R.string.cancel)) } },
        )
    }
    state.closing?.let { target ->
        val helpers = remember(target) { host.sidebar.helpers(target.id) }
        val body = if (helpers.isEmpty()) t(R.string.terminal_close_warn) else androidx.compose.ui.res.pluralStringResource(R.plurals.terminal_close_helpers, helpers.size, helpers.size)
        Confirm(t(R.string.terminal_close_question, target.session.facts.label), body, t(R.string.close),
            { state.closing = null }, danger = true) {
            val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
            state.closing = null
            if (!target.valid || helpers != host.sidebar.helpers(target.id)) host.notice = R.string.target_changed
            else host.scheduleClose(target.id, helpers, accessible)
        }
    }
    state.clear?.let { target ->
        Confirm(t(R.string.terminal_clear), t(R.string.terminal_clear_warn, target.session.facts.label), t(R.string.clear),
            { state.clear = null }, danger = true) {
            state.clear = null
            if (target.valid) {
                fun clear() {
                    target.session.view?.scrollToBottom()
                    target.session.screen?.clearHistory()
                    target.session.screen?.clearPrompts()
                }
                if (target.session.raw) clear()
                else host.perform(Request.clear(target.id)) { if (target.valid) clear() }
            } else host.notice = R.string.target_changed
        }
    }
    state.link?.let { link -> LinkReview(link) { state.link = null } }
    state.paste?.let { paste ->
        val session = paste.target.session
        val cancel = { state.paste = null }
        Sheet(t(R.string.terminal_paste), cancel) {
            CopyText(t(R.string.terminal_paste_hint, session.facts.label))
            SelectionContainer {
                Text(paste.text, fontSize = 14.sp, fontFamily = FontFamily.Monospace)
            }
            if (!paste.target.selected) ErrorNote(t(R.string.target_changed))
            Action(t(R.string.compose_insert), icon = G.ClipboardPaste, enabled = paste.target.selected && session.acceptsInput) {
                if (paste.target.selected && session.paste(paste.text)) cancel()
            }
        }
    }
    state.composing?.let { target -> Composer(target) { state.composing = null } }
    val terminal = host.selectedSession
    if (state.actions == null && state.composing == null) terminal?.clipboard?.let { text ->
        Confirm(t(R.string.terminal_clipboard), text.take(1_024), t(R.string.copy),
            { terminal.clipboard = null }) { context.copy(text); terminal.clipboard = null }
    }
}

internal fun webLink(text: String): Boolean {
    if (text.length !in 1..8192 || text.any { it.isISOControl() || it == '\\' }) return false
    return try {
        val parsed = URI(text)
        parsed.scheme?.lowercase() in listOf("http", "https") &&
            parsed.host != null && parsed.userInfo == null && (parsed.port == -1 || parsed.port in 1..65535)
    } catch (_: Exception) { false }
}

@Composable
private fun LinkReview(link: LinkTarget, close: () -> Unit) = WebReview(link.target.host, link.url, close)

@Composable
internal fun WebReview(host: Computer, url: String, close: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val site = remember(url) { WebAddress.parse(url, typed = false) }
    Sheet(t(R.string.terminal_link), close) {
        CopyText(t(R.string.terminal_link_review))
        SelectionContainer { Text(url, fontFamily = FontFamily.Monospace, color = ink.tint) }
        if (site != null && (site.local || site.tls)) Action(t(R.string.web_in_app), Modifier.testTag("web-in-app"), G.Globe) {
            close()
            if (host in fleet.saved) {
                val page = BrowserPage(host)
                fleet.open(page)
                page.visit(site.url)
            }
        }
        if (webLink(url) && site?.local == false) Action(t(R.string.terminal_link_here), icon = G.ExternalLink, secondary = true) {
            val intent = Intent(Intent.ACTION_VIEW, url.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)
            try {
                context.startActivity(intent)
                close()
            } catch (_: ActivityNotFoundException) {
                host.notice = R.string.terminal_link_unavailable
            }
        }
        Action(t(R.string.copy), icon = G.Copy, secondary = true) { context.copy(url); close() }
    }
}

@Composable
internal fun Composer(target: Target, cancel: () -> Unit) {
    val session = target.session
    val host = target.host
    val ready = target.selected && session.acceptsInput && session.draft.isNotEmpty()
    var send by remember { mutableStateOf(false) }
    var voice by remember(target) { mutableStateOf(false) }
    var attach by remember(target) { mutableStateOf(false) }
    val title = t(R.string.compose_target, session.facts.label, host.profile.name)
    fun insert(enter: Boolean) {
        if (target.selected && session.paste(session.draft, enter)) {
            session.draft = ""
            cancel()
        } else host.notice = R.string.target_changed
    }
    DisposableEffect(session) { onDispose { session.recovery.flush() } }
    Sheet(t(R.string.compose), cancel) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            CopyText(title, Modifier.weight(1f))
            Tool(G.Mic, t(R.string.voice), Modifier.testTag("compose-voice"), enabled = target.selected) { voice = true }
            Tool(G.Paperclip, t(R.string.agent_attach), Modifier.testTag("compose-add"), enabled = target.selected) { attach = true }
            DraftReview(session.recovery, session.draft.isEmpty() && target.selected) {
                if (target.selected && session.draft.isEmpty()) {
                    session.draft = it.text
                    true
                } else false
            }
        }
        Field(
            session.draft, t(R.string.compose_message), Modifier.testTag("draft"), single = false,
            minLines = 5, maxLines = 12, focus = true,
        ) { if (it.length <= 1_048_576) session.draft = it }
        References(session.references, session.draft, target.selected) { session.draft = it }
        if (voice) VoiceDialog(remember(target) { DraftDestination.command(target) }, { voice = false })
        if (attach) AttachmentPicker(remember(target) { DraftDestination.command(target) }, { attach = false })
        if (!target.selected) ErrorNote(t(R.string.target_changed))
        Action(t(R.string.compose_insert), icon = G.ClipboardPaste, enabled = ready) { insert(false) }
        Action(t(R.string.compose_send), icon = G.Send, enabled = ready, secondary = true) { send = true }
        if (send) Confirm(t(R.string.compose_confirm, session.facts.label), t(R.string.compose_enter_hint),
            t(R.string.compose_send), { send = false }) { send = false; insert(true) }
    }
}
