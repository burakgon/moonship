package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram

/** "Changes 2" in words (0.31): the file's sign, the word, how many files changed; a merge that waits says its conflicts. One
 * button on every size: it opens the workspace's Changes. */
@Composable
internal fun ChangesWord(state: WorkspaceState, height: androidx.compose.ui.unit.Dp = 40.dp, open: () -> Unit = { state.openChanges() }) {
    val host = state.host
    val ship = host.projects.active?.id?.let { host.ships.answers[it] } ?: return
    val conflicts = ship.paused?.unresolved?.size ?: 0
    val label = t(R.string.changes)
    Row(Modifier.heightIn(min = height).clip(CircleShape).background(ink.text.copy(alpha = .09f)).clickable(role = Role.Button, onClick = open)
        .semantics(mergeDescendants = true) {}.testTag("workspace-changes").padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (conflicts > 0) {
            Sign(S.Failed, tint = ink.danger, size = 15.dp)
            Text(t(R.string.git_conflicts_mark, conflicts), color = ink.danger, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        } else {
            Glyph(G.FileText, tint = ink.text, size = 15.dp)
            Text(label, color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            if (ship.files > 0) Text(ship.files.toString(), color = ink.muted, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
}

/** "Terminal" in a chat, "Chat" in its Terminal: the other form of the same conversation, in words. */
@Composable
internal fun FormWord(state: WorkspaceState, height: androidx.compose.ui.unit.Dp = 40.dp) {
    val current = state.host.selectedSession ?: return
    val asChat = state.otherForm(current) ?: return
    Row(Modifier.heightIn(min = height).clip(CircleShape).background(ink.text.copy(alpha = .09f))
        .clickable(role = Role.Button) { state.showForm(Target(current), asChat) }.testTag("workspace-form").padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Glyph(if (asChat) G.MessagesSquare else G.SquareTerminal, tint = ink.text, size = 15.dp)
        Text(t(if (asChat) R.string.workspace_chat_word else R.string.workspace_terminal_word), color = ink.text, fontSize = 14.sp,
            fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

/** The tab in front as one chip with its whole name, cut at its end only; "3 tabs" opens them all with the workspace's places;
 * "…" holds what belongs to the tab and its conversation. */
@Composable
internal fun TabLine(state: WorkspaceState) {
    val host = state.host
    val focus = LocalFocusManager.current
    val current = host.selectedSession
    val document = current?.document
    var sheet by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    val count = host.projects.tabs.size + host.projects.documents.size
    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(start = 10.dp, end = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (current != null) Row(Modifier.weight(1f, fill = false).heightIn(min = 36.dp).clip(RoundedCornerShape(11.dp)).background(activeTab)
            .clickable(role = Role.Button) { focus.clearFocus(); sheet = true }.testTag("workspace-tab-chip").padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (document != null) Glyph(G.FileCode, tint = ink.muted, size = 15.dp) else TabMark(current)
            Text(visibleText(document?.title(host.projects.documents) ?: current.tabTitle), color = ink.text, fontSize = 14.5.sp,
                fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(11.dp)).clickable(role = Role.Button) { focus.clearFocus(); sheet = true }
            .testTag("workspace-tabs-count").padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(pluralStringResource(R.plurals.workspace_tabs, count, count), color = ink.muted, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
        Spacer(Modifier.weight(1f))
        // "Terminal" or "Chat" here, so that the workspace's name keeps its line above.
        FormWord(state, 36.dp)
        if (current != null) Box(Modifier.testTag("workspace-tools")) {
            Tool(G.Ellipsis, t(R.string.more), color = ink.muted) { focus.clearFocus(); more = true }
            ChatMoreMenu(state, Target(current), more) { more = false }
        }
    }
    if (sheet) TabsSheet(state) { sheet = false }
}

/** A tab's sign: what its agent is doing, else what kind of program it is. */
@Composable
private fun TabMark(session: Session) {
    if (session.signal != Signal.None) {
        SessionMark(session, 15.dp)
        return
    }
    val agent = session.facts.status.isNotEmpty() || session.facts.conversation || session.facts.app.isNotEmpty()
    Sign(if (agent) S.Star else S.Prompt, tint = ink.muted, size = 15.dp)
}

/** Every tab of the workspace by what it does (Needs you, Working, Idle), New Tab, and under them the workspace's places:
 * Changes, Pull Request, Files, Actions, Browser, Issues. As Orca's session sheet. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun TabsSheet(state: WorkspaceState, dismiss: () -> Unit) {
    val host = state.host
    val fleet = state.fleet
    val row = host.projects.active
    val sessions = host.projects.tabs.mapNotNull { host.sessions[it] }.filterNot { it.closing }
    val groups = listOf(
        R.string.tabs_needs_you to sessions.filter { it.signal in setOf(Signal.Waiting, Signal.Failed, Signal.PlanNeedsYou) },
        R.string.tabs_working to sessions.filter { it.signal == Signal.Working },
        R.string.tabs_idle to sessions.filter { it.signal !in setOf(Signal.Waiting, Signal.Failed, Signal.PlanNeedsYou, Signal.Working) },
    )
    var options by remember { mutableStateOf<Int?>(null) }
    Sheet(visibleText(listOfNotNull(row?.project, row?.branch?.takeIf { it.isNotEmpty() }).joinToString(" · ").ifEmpty { host.profile.name }), dismiss) {
        Column(Modifier.fillMaxWidth().heightIn(max = 620.dp).verticalScroll(rememberScrollState()).padding(bottom = 16.dp).testTag("tabs-sheet")) {
            for ((title, list) in groups) if (list.isNotEmpty()) {
                SheetHeading(t(title))
                for (session in list) Box {
                    val chosen = host.selected == session.id && session.document == null
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).background(if (chosen) activeTab else Color.Transparent)
                        .combinedClickable(role = Role.Tab, onLongClick = { options = session.id }) { host.select(session.id); dismiss() }
                        .semantics { selected = chosen }.testTag("tabs-${session.id}").padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        TabMark(session)
                        Text(visibleText(session.tabTitle), Modifier.weight(1f), color = ink.text, fontSize = 15.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    Menu(options == session.id, { options = null }) {
                        val target = Target(session)
                        Offers(tabOffers({ dismiss(); state.rename = target }) { dismiss(); if (target.valid) state.closing = CloseIntent(target) }) { options = null }
                    }
                }
            }
            for (tab in host.projects.documents) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp))
                .clickable(role = Role.Tab) { tab.select(); dismiss() }.padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Glyph(G.FileCode, tint = ink.muted, size = 15.dp)
                Text(visibleText(tab.title(host.projects.documents)), Modifier.weight(1f), color = ink.text, fontSize = 15.5.sp, maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis)
            }
            Place(G.Plus, t(R.string.new_tab_here), "tabs-new", tone = ink.tint, enabled = host.interactive) {
                dismiss()
                if (host.profile.isBridge) fleet.open(NewTab(host)) else state.stateNewTab()
            }
            HorizontalDivider(Modifier.padding(vertical = 8.dp), color = ink.hairline)
            SheetHeading(t(R.string.tabs_this_workspace))
            val current = host.selectedSession
            val target = current?.let { Target(it) }
            val ship = row?.id?.let { host.ships.answers[it] }
            if (current != null && !current.raw) Place(G.FileText, t(R.string.changes), "tabs-changes",
                end = ship?.files?.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.file_count, it, it) }) { dismiss(); state.openChanges() }
            val ws = row?.takeIf { it.id.isNotEmpty() && host.board.able }
            if (ws != null) {
                val pull = host.board.pulls[ws.id]
                val number = (pull?.opt("number") as? Number)?.toLong()
                Place(G.GitPullRequest, if (number != null) t(R.string.tabs_pull_number, number) else t(R.string.pull_menu), "tabs-pull",
                    end = pull?.let { pullWords(it) }) { dismiss(); if (!fleet.beside("pull")) fleet.open(PullPage(host, ws)) }
            }
            if (current != null && (host.canUseFiles || !current.raw)) Place(G.Folder, t(R.string.files), "tabs-files") {
                dismiss()
                fleet.open(if (host.canUseFiles) FileBrowser(host, current) else ProjectFilesPage(current))
            }
            if (ws != null) Place(G.Play, t(R.string.actions_menu), "tabs-actions") { dismiss(); state.actions = ws }
            Place(G.Globe, t(R.string.browser), "tabs-browser") { dismiss(); fleet.open(BrowserPage(host)) }
            if (ws != null && ws.git) Place(G.CircleDot, t(R.string.issues_title), "tabs-issues") { dismiss(); fleet.open(IssuesPage(fleet, host, ws.root)) }
            if (host.canReadVideo) Place(G.Monitor, t(R.string.space_screens), "tabs-screens") { dismiss(); fleet.open(LivePage(host)) }
        }
    }
}

/** A watched pull request's state in a few words: "1 check failed" is said as the window's list says it. */
@Composable
private fun pullWords(pull: org.json.JSONObject): String = when {
    pull.optString("state").lowercase() == "merged" -> t(R.string.pull_merged)
    pull.optString("state").lowercase() == "closed" -> t(R.string.pull_closed)
    pull.optBoolean("conflict") -> t(R.string.pull_conflict)
    pull.optString("checks") == "failing" -> t(R.string.pull_failing)
    pull.optString("checks") == "running" -> t(R.string.pull_running)
    pull.optString("checks") == "passing" -> t(R.string.pull_passing)
    else -> ""
}

@Composable
private fun SheetHeading(words: String) =
    Text(words, Modifier.padding(start = 12.dp, top = 10.dp, bottom = 4.dp), color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)

@Composable
private fun Place(glyph: G, words: String, tag: String, end: String? = null, tone: Color = ink.text, enabled: Boolean = true, press: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(enabled = enabled, role = Role.Button, onClick = press)
        .semantics(mergeDescendants = true) {}.testTag(tag).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Glyph(glyph, tint = if (tone == ink.text) ink.muted else tone, size = 17.dp)
        Text(words, Modifier.weight(1f), color = tone, fontSize = 15.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (!end.isNullOrEmpty()) Text(end, Modifier.widthIn(max = 180.dp), color = ink.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** "…" of a tab (0.31): the conversation's own (About This Conversation, its panels, Fork, Continue With…), how much of the
 * work a chat shows, then the tab's (Find, Full Screen, Rename, Close). The workspace's places are in the tabs' sheet. */
@Composable
internal fun ChatMoreMenu(state: WorkspaceState, target: Target, open: Boolean, dismiss: () -> Unit) {
    val host = target.host
    Menu(open, dismiss) {
        val room = host.chat(target.id)?.takeIf { it.state?.form != "terminal" }
        if (room != null) {
            val can = room.state?.can.orEmpty()
            if ("status" in can) Choice(G.Info, R.string.chat_about_conversation, "chat-status") { dismiss(); room.panel = "status" }
            if ("context" in can) Choice(G.ChartNoAxesCombined, R.string.panel_context, "chat-context") { dismiss(); room.panel = "context" }
            if ("todos" in can) Choice(G.ListChecks, R.string.panel_todos, "chat-todos") { dismiss(); room.panel = "todos" }
            if ("mcp" in can) Choice(G.Plug, R.string.panel_mcp, "chat-mcp") { dismiss(); room.panel = "mcp" }
            if (room.forks && room.items.any { it.kind == "turn" && it.json.has("end") }) Choice(G.GitBranch, R.string.fork_conversation, "chat-fork") {
                dismiss(); host.goOnFrom(room, null, GoOn.Fork)
            }
            if (room.hello?.chat?.isNotEmpty() == true && room.items.any { it.kind == "turn" && it.json.has("end") })
                Choice(G.Bot, R.string.continue_with, "chat-continue") { dismiss(); room.continuing = true }
            HorizontalDivider(color = ink.hairline)
            ShowsChoices(dismiss)
            HorizontalDivider(color = ink.hairline)
        }
        // Before 0.19 a computer can show no conversation that goes on in its Terminal: there a chat takes its place.
        if (state.otherForm(target.session) == null && !host.sidebar.follows && AgentProgram.Claude.chatName in host.projects.listing.chatAgents &&
            target.session.facts.let { AgentProgram.told(it.app, it.program) } == AgentProgram.Claude)
            Choice(G.MessagesSquare, R.string.chat_continue_chat, "as-chat") { dismiss(); state.continueAsChat(target) }
        Choice(G.Search, R.string.space_find, "terminal-find") { dismiss(); state.finding = target }
        Choice(G.Fullscreen, R.string.space_full, "workspace-full") { dismiss(); host.full() }
        if (!target.session.raw) Choice(G.Pencil, R.string.tab_rename_now, "tab-rename") { dismiss(); state.rename = target }
        Choice(G.X, R.string.tab_close_now, "tab-close", danger = true) { dismiss(); state.closing = CloseIntent(target) }
    }
}
