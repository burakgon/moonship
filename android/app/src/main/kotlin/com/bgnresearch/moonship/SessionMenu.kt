package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.RepositoryLook
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.PageMenu
import kotlinx.coroutines.launch

/** What a row of the session's menu does. */
internal enum class SessionAct {
    Changes, Files, Pull, Turn, Find, About, Account, Browser, Screens, Devices, Full, AsChat, Rename, Number, Sleep, Close,
}

/** What the tab in front, its workspace and its computer can do now, and what stands beside a word of the menu. */
internal class SessionOffers(
    /** What is seen: a file, or a conversation as a chat; else a Terminal. */
    val file: Boolean = false, val chat: Boolean = false,
    /** The chat's program finds words in it (0.49). */
    val finds: Boolean = false,
    /** Which account it answers with. */
    val account: ChatAccount? = null,
    /** A Moonship's tab and not a shell over plain SSH: it has a name, and its folder may have changes. */
    val named: Boolean = true,
    val changed: String? = null, val files: Boolean = true,
    /** The branch its folder is on; none where that is on none. */
    val branch: String? = null,
    /** The pull request in a few words; none where there is none. */
    val pull: String? = null,
    val screens: Boolean = false,
    /** Whether its computer has simulators or emulators to look at (0.61). */
    val devices: Boolean = false,
    /** Whether what goes on in it has no project and can go on in one, on the [computer] of that name. */
    val turn: TurnOffer? = null, val computer: String = "",
    /** An agent whose computer can only put a chat in its Terminal's place. A conversation that has both forms changes them at the session's
     * foot, and the menu does not say it once more. */
    val asChat: Boolean = false,
    val saving: Boolean = false,
    /** Whether its agent can be put to sleep or woken; and how its computer's words for why not are said here. */
    val sleep: SleepOffer? = null, val say: (String) -> String = { it },
    /** Where all of the conversation can go on: under other accounts, on other computers. */
    val elsewhere: (MenuRows.() -> Unit)? = null,
)

/** "…" of a session, one menu for a chat, a Terminal and a file: the workspace's places, what belongs to what is in front, and its name
 * and its end. A chat has About, where all of it stands that its agent tells. [actions] are the project's own, where there are any. */
internal fun MenuRows.sessionRows(can: SessionOffers, actions: (MenuRows.() -> Unit)?, act: (SessionAct) -> Unit) {
    trio(can.branch, G.GitBranch) {
        if (can.named) item(t(R.string.changes), G.Diff, "workspace-changes", can.changed) { act(SessionAct.Changes) }
        if (can.files) item(t(R.string.files), G.Folder, "workspace-files") { act(SessionAct.Files) }
        if (can.pull != null) item(t(R.string.pull_menu), G.GitPullRequest, "workspace-pull", can.pull) { act(SessionAct.Pull) }
    }
    can.account?.let { account -> group { accountRow(account) { act(SessionAct.Account) } } }
    turnRows(can.turn, can.computer) { act(SessionAct.Turn) }
    can.elsewhere?.invoke(this)
    group {
        if (if (can.chat) can.finds else !can.file) item(t(R.string.space_find), G.Search, if (can.chat) "chat-find" else "terminal-find") { act(SessionAct.Find) }
        if (can.asChat) item(t(R.string.chat_continue_chat), G.MessagesSquare, "as-chat") { act(SessionAct.AsChat) }
        if (can.chat) item(t(R.string.session_about), G.Info, "chat-status") { act(SessionAct.About) }
        item(t(R.string.browser), G.Globe, "workspace-browser") { act(SessionAct.Browser) }
        if (can.screens) item(t(R.string.space_screens), G.Monitor, "workspace-screens") { act(SessionAct.Screens) }
        if (can.devices) item(t(R.string.dev_title), G.Smartphone, "workspace-devices") { act(SessionAct.Devices) }
        item(t(R.string.session_full), G.Maximize, "workspace-full") { act(SessionAct.Full) }
        if (actions != null) more(t(R.string.actions_title), G.Zap, "workspace-actions", rows = actions)
    }
    if (can.file) fileRows(!can.saving) { act(SessionAct.Close) }
    else tabRows(can.named, { act(SessionAct.Rename) }, { act(SessionAct.Number) }, { sleepRow(it, can.sleep, can.say) { act(SessionAct.Sleep) } }) { act(SessionAct.Close) }
}

/** What belongs to a tab itself, in "…" and at a long press on it: its name and its [number], which a Terminal over plain SSH has neither of, whether its agent
 * sleeps ([asleep]), its end. */
internal fun MenuRows.tabRows(named: Boolean, rename: () -> Unit, number: () -> Unit, asleep: MenuRows.(MenuGroup) -> Unit = {}, close: () -> Unit) = group {
    if (named) {
        item(t(R.string.session_rename), G.Pencil, "tab-rename", onClick = rename)
        item(t(R.string.session_copy_number), G.Copy, "tab-number", onClick = number)
    }
    asleep(this)
    item(t(R.string.session_close_tab), G.X, "tab-close", danger = true, onClick = close)
}

/** The number of this Terminal, which an agent is told to ask or to read it by. */
internal fun Session.copyNumber() = host.app.copy(id.toString())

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
    val session = target.session
    val room = host.chatShown(session)
    val ws = host.projects.active?.takeIf { it.id.isNotEmpty() && host.board.able }
    val can = offers(state, session, room, ws)
    // Whether the project has actions is known as the menu opens, or it is not said: no row comes while a finger is on its way.
    var offered by remember(ws?.folder) { mutableStateOf(false) }
    val trouble = ws?.let(actions::trouble)?.let { said(it) }
    PageMenu("workspace-tools", opening = {
        focus.clearFocus()
        offered = ws != null && actions.offers(ws)
        if (room != null) host.scope.launch { host.readPlans() }
        // For the next time it is opened, where none was there yet.
        host.scope.launch { host.lookForDevices() }
        if (ws != null) actions.read(ws)
    }) {
        sessionRows(can, if (ws != null && offered) ({ projectRows(actions, ws, trouble) }) else null) { act -> state.act(act, target, room, ws, can.sleep) }
    }
    ActionQuestion(fleet, actions)
}

/** What the menu can offer of [session] now. */
@Composable
private fun offers(state: WorkspaceState, session: Session, room: ChatRoom?, ws: WorkspaceInfo?): SessionOffers {
    val host = state.host
    val document = session.document
    return SessionOffers(
        file = document != null, chat = document == null && room != null, finds = room?.hello?.find == true, named = !session.raw,
        changed = host.projects.active?.let { changedWords(host.ships.looksOf(it).values) },
        branch = ws?.branchOn?.let(::visibleText)?.ifEmpty { null },
        files = host.canUseFiles || !session.raw, pull = ws?.let { row -> host.request(row)?.let { pullWords(it, row.called(it.number, it.of), watched = host.board.pulls[it.of] != null) } },
        screens = host.canReadVideo, devices = host.hasDevices,
        turn = if (document == null) state.fleet.turnOffer(host, session.id) else null, computer = host.profile.name,
        // Before 0.19 a computer can show no conversation that goes on in its Terminal: there a chat takes its place.
        asChat = document == null && state.otherForm(session) == null && !host.sidebar.follows && AgentProgram.Claude.chatName in host.projects.listing.chatAgents &&
            session.facts.let { AgentProgram.told(it.app, it.program) } == AgentProgram.Claude,
        saving = document?.saving == true,
        sleep = if (document == null) host.sleeping.offer(listOf(session.id)) else null, say = host.sleeping::say,
        elsewhere = if (document == null && room != null) listOfNotNull(agentHereRows(state.fleet, room), carryRows(state.fleet, room)).let { rows -> { for (one in rows) one() } } else null,
        account = if (document == null && room != null) host.accountOf(room, appWords()) else null,
    )
}

/** What changed in the workspace, in all its repositories together, as short as it can be said: the conflicts first, for Git waits for them, else the
 * lines. */
@Composable
private fun changedWords(looks: Collection<RepositoryLook>): String? {
    val conflicts = looks.sumOf { it.conflicts }
    val added = looks.sumOf { it.added }
    val removed = looks.sumOf { it.removed }
    val files = looks.sumOf { it.files }
    return when {
        conflicts > 0 -> t(R.string.git_conflicts_mark, conflicts)
        added > 0 || removed > 0 -> lineWords(added, removed)
        files > 0 -> pluralStringResource(R.plurals.file_count, files, files)
        else -> null
    }
}

/** A pull request: what it is [called], and how it stands where that is [watched] and to be said. */
@Composable
private fun pullWords(pull: PullNote, called: String, watched: Boolean): String {
    val state = when {
        !watched -> null
        pull.state == "merged" -> R.string.pull_merged
        pull.state == "closed" -> R.string.pull_closed
        pull.conflict -> R.string.pull_conflict
        else -> when (pull.checks) {
            "failing" -> R.string.pull_failing
            "running" -> R.string.pull_running
            "passing" -> R.string.pull_passing
            else -> null
        }
    }
    return if (state == null) called else called + " · " + t(state)
}

/** Does what a row says, for the tab the menu was opened on. Where the window has a third column, its pages open there. */
private fun WorkspaceState.act(act: SessionAct, target: Target, room: ChatRoom?, ws: WorkspaceInfo?, sleep: SleepOffer?) {
    val session = target.session
    val document = session.document
    // The menu still has the window's focus: whether the tab is the one in front says the computer and not the focus.
    fun open(page: () -> Panel) { if (target.selected) fleet.open(page()) }
    when (act) {
        SessionAct.Changes -> openChanges()
        SessionAct.Files -> if (!target.selected || !fleet.beside("files")) open { if (host.canUseFiles) FileBrowser(host, session) else ProjectFilesPage(session) }
        SessionAct.Pull -> if (ws != null && (!target.selected || !fleet.beside("pull"))) open { PullPage(host, ws, of = host.request(ws)?.of ?: host.ships.stands(ws)) }
        SessionAct.Turn -> fleet.turnInto(host, session.id)
        SessionAct.Find -> host.find(target.session)
        SessionAct.About -> if (target.selected && room != null) fleet.about(session, room)
        SessionAct.Account -> if (target.selected && room != null) fleet.about(session, room, AboutPart.Agent)
        SessionAct.Browser -> open { BrowserPage(host) }
        SessionAct.Screens -> open { LivePage(host) }
        SessionAct.Devices -> if (target.selected) fleet.openDevices(host, terminal = session.id)
        SessionAct.Full -> host.full()
        SessionAct.AsChat -> continueAsChat(target)
        SessionAct.Rename -> rename = target
        SessionAct.Number -> {
            session.copyNumber()
            host.notice = R.string.copied
        }
        SessionAct.Sleep -> if (sleep != null) host.sleeping.act(fleet, sleep, ofList = false)
        SessionAct.Close -> if (document != null) document.close() else close(session)
    }
}
