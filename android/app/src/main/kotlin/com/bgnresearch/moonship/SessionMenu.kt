package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.PageMenu
import org.json.JSONObject

/** What a row of the session's menu does. */
internal enum class SessionAct {
    Changes, Files, Pull, Issues, Find, About, Browser, Screens, Full, Form, AsChat, Side, Context, Todos, Mcp, Fork, Continue, Rename, Close,
}

/** What the tab in front, its workspace and its computer can do now, and what stands beside a word of the menu. */
internal class SessionOffers(
    /** What is seen: a file, or a conversation as a chat; else a Terminal. */
    val file: Boolean = false, val chat: Boolean = false,
    /** A Moonship's tab and not a shell over plain SSH: it has a name, and its folder may have changes. */
    val named: Boolean = true,
    val changed: String? = null, val files: Boolean = true,
    /** The pull request in a few words; none where there is none. */
    val pull: String? = null,
    val issues: Boolean = false, val screens: Boolean = false,
    /** The other form of the conversation: true for the chat, false for its Terminal. */
    val form: Boolean? = null,
    /** An agent whose computer can only put a chat in its Terminal's place. */
    val asChat: Boolean = false,
    /** Whether the third column is open, where the window has room for one. */
    val side: Boolean? = null,
    /** The chat's own: what its agent can tell of it, and going on from it elsewhere. */
    val panels: Set<String> = emptySet(), val forks: Boolean = false, val continues: Boolean = false,
    /** How much of the work every chat on this phone shows. */
    val shows: String = Shows.EVERYTHING,
    val saving: Boolean = false,
)

/** "…" of a session, one menu for a chat, a Terminal and a file: the workspace's places, what belongs to what is in front, and its name
 * and its end. A chat has no Find, for the app finds nothing in one. [actions] are the project's own, where there are any. */
internal fun MenuRows.sessionRows(can: SessionOffers, actions: (MenuRows.() -> Unit)?, shows: (String) -> Unit, act: (SessionAct) -> Unit) {
    trio {
        if (can.named) item(t(R.string.changes), G.Diff, "workspace-changes", can.changed) { act(SessionAct.Changes) }
        if (can.files) item(t(R.string.files), G.Folder, "workspace-files") { act(SessionAct.Files) }
        if (can.pull != null) item(t(R.string.pull_menu), G.GitPullRequest, "workspace-pull", can.pull) { act(SessionAct.Pull) }
    }
    if (can.issues) group { item(t(R.string.issues_title), G.CircleDot, "workspace-issues") { act(SessionAct.Issues) } }
    group {
        if (!can.chat && !can.file) item(t(R.string.space_find), G.Search, "terminal-find") { act(SessionAct.Find) }
        if (can.form != null) item(t(can.form.formName), if (can.form) G.MessagesSquare else G.SquareTerminal, "chat-form") { act(SessionAct.Form) }
        else if (can.asChat) item(t(R.string.chat_continue_chat), G.MessagesSquare, "as-chat") { act(SessionAct.AsChat) }
        if (can.chat) {
            more(t(R.string.actions_title), G.Zap, "workspace-actions") {
                chatRows(can, shows, act)
                actions?.invoke(this)
            }
            if (can.panels.isNotEmpty()) item(t(R.string.session_about), G.Info, "chat-status") { act(SessionAct.About) }
        }
        item(t(R.string.browser), G.Globe, "workspace-browser") { act(SessionAct.Browser) }
        if (can.screens) item(t(R.string.space_screens), G.Monitor, "workspace-screens") { act(SessionAct.Screens) }
        item(t(R.string.session_full), G.Maximize, "workspace-full") { act(SessionAct.Full) }
        if (!can.chat && actions != null) more(t(R.string.actions_title), G.Zap, "workspace-actions", rows = actions)
        if (can.side != null) item(t(if (can.side) R.string.session_hide_side else R.string.session_show_side), G.PanelRight, "panel-toggle") { act(SessionAct.Side) }
    }
    if (can.file) fileRows(!can.saving) { act(SessionAct.Close) } else tabRows(can.named, { act(SessionAct.Rename) }) { act(SessionAct.Close) }
}

/** What a conversation can do besides being written in. */
private fun MenuRows.chatRows(can: SessionOffers, shows: (String) -> Unit, act: (SessionAct) -> Unit) = group {
    if ("context" in can.panels) item(t(R.string.panel_context), G.ChartNoAxesCombined, "chat-context") { act(SessionAct.Context) }
    if ("todos" in can.panels) item(t(R.string.panel_todos), G.ListChecks, "chat-todos") { act(SessionAct.Todos) }
    if ("mcp" in can.panels) item(t(R.string.panel_mcp), G.Plug, "chat-mcp") { act(SessionAct.Mcp) }
    if (can.forks) item(t(R.string.fork_conversation), G.GitFork, "chat-fork") { act(SessionAct.Fork) }
    if (can.continues) item(t(R.string.continue_with), G.Bot, "chat-continue") { act(SessionAct.Continue) }
    more(t(R.string.session_shows), G.Eye, "chat-shows", note = SHOWS.firstOrNull { it.first == can.shows }?.let { t(it.second) }) {
        group { for ((value, words) in SHOWS) item(t(words), tag = "shows-$value", chosen = value == can.shows) { shows(value) } }
    }
}

private val SHOWS = listOf(Shows.EVERYTHING to R.string.shows_everything, Shows.HIDE to R.string.shows_hide, Shows.MESSAGES to R.string.shows_messages)

/** What belongs to a tab itself, in "…" and at a long press on it. */
internal fun MenuRows.tabRows(named: Boolean, rename: () -> Unit, close: () -> Unit) = group {
    if (named) item(t(R.string.session_rename), G.Pencil, "tab-rename", onClick = rename)
    item(t(R.string.session_close_tab), G.X, "tab-close", danger = true, onClick = close)
}

/** The same for a file's tab. While the file is being saved it stays. */
internal fun MenuRows.fileRows(enabled: Boolean, close: () -> Unit) = group {
    item(t(R.string.session_close_file), G.X, "file-tab-close", enabled = enabled, onClick = close)
}

/** "…" of the tab in front. */
@Composable
internal fun SessionMenu(state: WorkspaceState, target: Target, actions: ProjectActions) {
    val host = state.host
    val fleet = state.fleet
    val focus = LocalFocusManager.current
    val prefs = prefs
    val session = target.session
    val room = host.chat(target.id)?.takeIf { it.state?.form != "terminal" } ?: session.takeIf { it.talk.chat }?.let { host.talk(it.id) }
    val ws = host.projects.active?.takeIf { it.id.isNotEmpty() && host.board.able }
    val can = offers(state, session, room, ws)
    // Whether the project has actions is known as the menu opens, or it is not said: no row comes while a finger is on its way.
    var offered by remember(ws?.folder) { mutableStateOf(false) }
    val trouble = ws?.let(actions::trouble)?.let { said(it) }
    PageMenu("workspace-tools", opening = {
        focus.clearFocus()
        offered = ws != null && actions.offers(ws)
        if (ws != null) actions.read(ws)
    }) {
        sessionRows(can, if (ws != null && (offered || can.chat)) ({ projectRows(actions, ws, trouble) }) else null, { prefs.chatSteps(it) }) { act ->
            state.act(act, target, room, ws)
        }
    }
    ActionQuestion(fleet, actions)
}

/** What the menu can offer of [session] now. */
@Composable
private fun offers(state: WorkspaceState, session: Session, room: ChatRoom?, ws: WorkspaceInfo?): SessionOffers {
    val host = state.host
    val document = session.document
    val chat = room?.takeIf { document == null }
    // The list of what was said is another one at each piece an agent writes; the row waits for this one answer and not for all of them.
    val turned = remember(chat) { derivedStateOf { chat != null && chat.items.any { it.kind == "turn" && it.json.has("end") } } }.value
    val form = if (document == null) state.otherForm(session) else null
    return SessionOffers(
        file = document != null, chat = chat != null, named = !session.raw,
        changed = host.projects.active?.id?.let { host.ships.answers[it] }?.let { changedWords(it.paused?.unresolved?.size ?: 0, it.files, it.added, it.removed) },
        files = host.canUseFiles || !session.raw, pull = ws?.let { host.board.pulls[it.id] }?.let { pullWords(it) } ?: ws?.let { host.ships.answers[it.id]?.pr }?.let { "#${it.number}" },
        issues = ws != null && ws.git, screens = host.canReadVideo, form = form,
        // Before 0.19 a computer can show no conversation that goes on in its Terminal: there a chat takes its place.
        asChat = document == null && form == null && !host.sidebar.follows && AgentProgram.Claude.chatName in host.projects.listing.chatAgents &&
            session.facts.let { AgentProgram.told(it.app, it.program) } == AgentProgram.Claude,
        side = if (LocalFrame.current.third) state.fleet.panelOpen else null,
        panels = chat?.state?.can.orEmpty().filter { it in PANELS }.toSet(),
        forks = turned && chat?.forks == true, continues = turned && chat?.hello?.chat?.isNotEmpty() == true,
        shows = prefs.chatSteps, saving = document?.saving == true,
    )
}

/** What an agent can tell of a conversation, each a page of its own; the first of them is what About opens. */
private val PANELS = listOf("status", "context", "todos", "mcp")

/** What changed in the workspace, as short as it can be said: the conflicts first, for Git waits for them, else the lines. */
@Composable
private fun changedWords(conflicts: Int, files: Int, added: Int, removed: Int): String? = when {
    conflicts > 0 -> t(R.string.git_conflicts_mark, conflicts)
    added > 0 || removed > 0 -> "+$added −$removed"
    files > 0 -> pluralStringResource(R.plurals.file_count, files, files)
    else -> null
}

/** A watched pull request: its number, and how it stands where that is to be said. */
@Composable
private fun pullWords(pull: JSONObject): String? {
    val number = (pull.opt("number") as? Number)?.toLong() ?: return null
    val state = when {
        pull.text("state").equals("merged", ignoreCase = true) -> R.string.pull_merged
        pull.text("state").equals("closed", ignoreCase = true) -> R.string.pull_closed
        pull.optBoolean("conflict") -> R.string.pull_conflict
        else -> when (pull.text("checks")) {
            "failing" -> R.string.pull_failing
            "running" -> R.string.pull_running
            "passing" -> R.string.pull_passing
            else -> null
        }
    }
    return if (state == null) "#$number" else "#$number · " + t(state)
}

/** Does what a row says, for the tab the menu was opened on. Where the window has a third column, its pages open there. */
private fun WorkspaceState.act(act: SessionAct, target: Target, room: ChatRoom?, ws: WorkspaceInfo?) {
    val session = target.session
    val document = session.document
    // The menu still has the window's focus: whether the tab is the one in front says the computer and not the focus.
    fun open(page: () -> Panel) { if (target.selected) fleet.open(page()) }
    fun panel(name: String) { room?.panel = name }
    when (act) {
        // Where the column shows them already, the row puts them away.
        SessionAct.Changes -> if (fleet.frame.third && fleet.panelOpen && fleet.panelOf == "changes" && !session.raw) fleet.panelOpen = false else openChanges()
        SessionAct.Files -> if (!target.selected || !fleet.beside("files")) open { if (host.canUseFiles) FileBrowser(host, session) else ProjectFilesPage(session) }
        SessionAct.Pull -> if (ws != null && (!target.selected || !fleet.beside("pull"))) open { PullPage(host, ws) }
        SessionAct.Issues -> if (ws != null) open { IssuesPage(fleet, host, ws.root) }
        SessionAct.Find -> finding = target
        SessionAct.About -> if (!target.selected || !fleet.beside("about")) PANELS.firstOrNull { it in room?.state?.can.orEmpty() }?.let(::panel)
        SessionAct.Browser -> open { BrowserPage(host) }
        SessionAct.Screens -> open { LivePage(host) }
        SessionAct.Full -> host.full()
        SessionAct.Form -> otherForm(session)?.let { showForm(target, it) }
        SessionAct.AsChat -> continueAsChat(target)
        SessionAct.Side -> fleet.panelOpen = !fleet.panelOpen
        SessionAct.Context -> panel("context")
        SessionAct.Todos -> panel("todos")
        SessionAct.Mcp -> panel("mcp")
        SessionAct.Fork -> if (room != null) host.goOnFrom(room, null, GoOn.Fork)
        SessionAct.Continue -> room?.continuing = true
        SessionAct.Rename -> rename = target
        SessionAct.Close -> if (document != null) document.leave() else closing = CloseIntent(target)
    }
}
