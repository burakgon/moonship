package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The bar of a workspace: back with the number of other workspaces that
 * wait, its name and branch, the changes, and "…"; then its tabs. */
@Composable
internal fun WorkspaceHeader(state: WorkspaceState, back: Boolean = true) {
    val host = state.host
    val current = host.selectedSession
    val row = host.projects.active
    var more by remember { mutableStateOf(false) }
    // On a wide screen the list names the workspace: the card has only its strip.
    if (!back) {
        TabStrip(state, wide = true)
        return
    }
    Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 12.dp).testTag("workspace-heading"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (back) {
            val waiting = state.fleet.waiting().size
            val label = if (waiting > 0) pluralStringResource(R.plurals.back_waiting, waiting, waiting) else t(R.string.back)
            Row(Modifier.height(44.dp).widthIn(min = 44.dp).clip(CircleShape).background(ink.text.copy(alpha = .09f))
                .clickable(role = Role.Button) { state.fleet.home() }.semantics { contentDescription = label }
                .testTag("workspace-back").padding(start = 11.dp, end = if (waiting > 0) 14.dp else 11.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                Sign(S.Back, tint = ink.text, size = 22.dp)
                if (waiting > 0) Text(waiting.toString(), fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = ink.warning)
            }
        } else Spacer(Modifier.width(4.dp))
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            val title = row?.displayName ?: host.profile.name
            Text(visibleText(title), maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold, lineHeight = 20.sp, modifier = Modifier.semantics { heading() })
            val under = row?.branch?.takeIf { it.isNotEmpty() && it != title }
                ?: if (row == null) "" else host.profile.name.takeIf { !host.profile.isBridge }.orEmpty()
            if (under.isNotEmpty()) Text(visibleText(under), maxLines = 1, fontSize = 12.5.sp, lineHeight = 16.sp,
                color = ink.muted, overflow = TextOverflow.MiddleEllipsis)
        }
        val ship = row?.id?.let { host.ships.answers[it] }
        // The pill stands when there is something: changes, commits to push, or a pull request.
        if (ship != null && (ship.files > 0 || ship.ahead > 0 || ship.pr != null) && current != null) {
            val label = t(R.string.changes)
            Row(Modifier.height(44.dp).clip(CircleShape).background(ink.text.copy(alpha = .09f))
                .clickable(role = Role.Button) { state.openChanges() }
                .semantics(mergeDescendants = true) { contentDescription = label }
                .testTag("workspace-changes").padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                val pr = ship.pr
                when {
                    ship.files > 0 && ship.linesComplete && ship.added + ship.removed > 0 -> {
                        // Zero is never shown: "+2", not "+2 −0".
                        if (ship.added > 0) Text("+${ship.added}", color = ink.good, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                        if (ship.removed > 0) Text("−${ship.removed}", color = ink.danger, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                    }
                    ship.files > 0 -> Text(pluralStringResource(R.plurals.file_count, ship.files, ship.files), fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold)
                    pr != null -> {
                        Sign(S.PullRequest, tint = ink.muted, size = 16.dp)
                        Text("#${pr.number}", fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                    }
                    else -> {
                        Sign(S.Commit, tint = ink.muted, size = 16.dp)
                        Text(ship.ahead.toString(), fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }
        if (current != null) Row(Modifier.height(44.dp).clip(CircleShape).background(ink.text.copy(alpha = .09f))) {
            state.otherForm(current)?.let { asChat ->
                Round(asChat.formSign, t(asChat.formName), Modifier.testTag("workspace-form")) { state.showForm(Target(current), asChat) }
            }
            Box(Modifier.testTag("workspace-tools")) {
                Round(S.More, t(R.string.more)) { more = true }
                MoreMenu(state, Target(current), more) { more = false }
            }
        }
    }
    TabStrip(state)
}

/** What the strip of a wide screen ends with: "…", the changes when the panel
 * is put away, and the panel's switch. */
@Composable
private fun RowScope.WideTools(state: WorkspaceState) {
    val host = state.host
    val fleet = state.fleet
    val current = host.selectedSession ?: return
    var more by remember { mutableStateOf(false) }
    val ship = host.projects.active?.id?.let { host.ships.answers[it] }
    val room = LocalPanelRoom.current
    val pr = ship?.pr
    if ((!fleet.panelOpen || !room) && ship != null && (ship.files > 0 || ship.ahead > 0 || pr != null)) {
        Row(Modifier.height(32.dp).clip(RoundedCornerShape(9.dp)).clickable {
            // Without room for the panel, Changes opens over the card.
            if (room) { fleet.panelOpen = true; fleet.panelFiles = false } else state.openChanges()
        }.testTag("workspace-changes")
            .padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            when {
                ship.files > 0 && ship.linesComplete && ship.added + ship.removed > 0 -> {
                    if (ship.added > 0) Text("+${ship.added}", color = ink.good, fontSize = 13.sp)
                    if (ship.removed > 0) Text("−${ship.removed}", color = ink.danger, fontSize = 13.sp)
                }
                ship.files > 0 -> Text(pluralStringResource(R.plurals.file_count, ship.files, ship.files), color = ink.muted, fontSize = 13.sp)
                pr != null -> {
                    Sign(S.PullRequest, tint = ink.muted, size = 15.dp)
                    Text("#${pr.number}", color = ink.muted, fontSize = 13.sp)
                }
                else -> {
                    Sign(S.Commit, tint = ink.muted, size = 15.dp)
                    Text(ship.ahead.toString(), color = ink.muted, fontSize = 13.sp)
                }
            }
        }
    }
    state.otherForm(current)?.let { asChat ->
        val label = t(asChat.formName)
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { state.showForm(Target(current), asChat) }
            .semantics { contentDescription = label }.testTag("workspace-form"), contentAlignment = Alignment.Center) {
            Sign(asChat.formSign, tint = ink.muted, size = 20.dp)
        }
    }
    Box {
        Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("workspace-tools"), color = ink.muted) { more = true }
        MoreMenu(state, Target(current), more) { more = false }
    }
    if (!room) return
    val panel = t(if (fleet.panelOpen) R.string.project_hide_tools else R.string.project_show_tools)
    Box(Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { fleet.panelOpen = !fleet.panelOpen }
        .semantics { contentDescription = panel }.testTag("panel-toggle"), contentAlignment = Alignment.Center) {
        Sign(S.Panel, tint = if (fleet.panelOpen) ink.text else ink.muted, size = 20.dp)
    }
}

internal val activeTab: Color @Composable get() = when {
    !ink.dark -> ink.text.copy(alpha = .07f)
    ink.base == Color.Black -> Color(0xFF1C1C1E)
    else -> ink.layer
}

@Composable
private fun TabStrip(state: WorkspaceState, wide: Boolean = false) {
    val host = state.host
    val focus = LocalFocusManager.current
    val scroll = rememberLazyListState()
    val ids = host.projects.tabs
    val current = host.selected
    val documents = host.projects.documents
    val document = host.selectedSession?.document
    var adding by remember { mutableStateOf(false) }
    var options by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(current, ids, documents, document, host.selectedSession?.tabTitle) {
        val at = if (document == null) ids.indexOf(current) else ids.size + documents.indexOf(document)
        if (at < 0) return@LaunchedEffect
        // Once it is laid out: one that got another name can have grown out of sight.
        withFrameNanos { }
        val visible = scroll.layoutInfo.visibleItemsInfo.firstOrNull { it.index == at }
        if (visible == null || visible.offset < 0 || visible.offset + visible.size > scroll.layoutInfo.viewportEndOffset)
            scroll.animateScrollToItem(at)
    }
    Row(Modifier.fillMaxWidth().height(if (wide) 52.dp else 44.dp).padding(end = if (wide) 6.dp else 0.dp),
        verticalAlignment = Alignment.CenterVertically) {
    Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
    // No wider than its tabs: "+" follows them, and stays in sight however many there are.
    LazyRow(Modifier.weight(1f, fill = false).height(44.dp).testTag("workspace-tabs"), state = scroll,
        contentPadding = PaddingValues(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        items(ids, key = { it }) { id ->
            val session = host.sessions[id] ?: return@items
            val active = current == id && document == null
            val title = visibleText(session.tabTitle)
            Box {
                Row(Modifier.height(34.dp).clip(RoundedCornerShape(11.dp)).background(if (active) activeTab else Color.Transparent)
                    .testTag("workspace-tab-$id").semantics { selected = active }
                    .combinedClickable(enabled = !session.closing, role = Role.Tab,
                        onLongClickLabel = t(R.string.pane_options, title), onLongClick = { focus.clearFocus(); options = id },
                        onClick = {
                            if (host.sessions[id] !== session || session.closing) return@combinedClickable
                            focus.clearFocus()
                            host.select(id)
                        })
                    .padding(horizontal = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    TabSign(session, active)
                    Text(title, Modifier.widthIn(max = 170.dp), fontSize = 14.sp, lineHeight = 18.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis, color = if (active) ink.text else ink.muted,
                        fontWeight = if (active) FontWeight.Medium else FontWeight.Normal)
                }
                Menu(options == id, { options = null }) {
                    val target = Target(session)
                    Offers(tabOffers({ state.rename = target }) { if (target.valid) state.closing = CloseIntent(target) }) { options = null }
                }
            }
        }
        items(documents, key = { "document/" + it.absolute }) { tab ->
            val active = document === tab
            val label = remember(tab, documents) { visibleText(tab.title(documents)) }
            Row(Modifier.height(34.dp).clip(RoundedCornerShape(11.dp)).background(if (active) activeTab else Color.Transparent)
                .testTag("file-tab-${tab.path}").semantics { selected = active; contentDescription = visibleText(tab.path) }
                .clickable(role = Role.Tab) { focus.clearFocus(); tab.select() }.padding(start = 12.dp, end = if (active) 2.dp else 12.dp),
                horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.FileCode, tint = ink.muted, size = 15.dp)
                Text(label, Modifier.widthIn(max = 150.dp), color = if (active) ink.text else ink.muted, fontSize = 14.sp,
                    maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                if (tab.dirty) Box(Modifier.size(6.dp).background(ink.tint, CircleShape))
                if (active) Box(Modifier.size(30.dp).clip(CircleShape).clickable(enabled = !tab.saving, role = Role.Button) { tab.leaving = true }
                    .semantics { contentDescription = label }.testTag("file-tab-close"), contentAlignment = Alignment.Center) {
                    Glyph(G.X, tint = ink.muted, size = 14.dp)
                }
            }
        }
    }
    Box(Modifier.padding(top = 4.dp, bottom = 6.dp, end = 8.dp)) {
        val label = t(R.string.new_tab_here)
        Box(Modifier.size(34.dp).clip(RoundedCornerShape(11.dp)).clickable(enabled = host.interactive, role = Role.Button) { adding = true }
            .semantics { contentDescription = label }.testTag("workspace-new-tab"), contentAlignment = Alignment.Center) {
            Sign(S.Plus, tint = ink.muted, size = 18.dp)
        }
        NewTabMenu(state, adding) { adding = false }
    }
    }
    if (wide) WideTools(state)
    }
}

/** A tab's sign: what its agent is doing, else what kind of program it is. */
@Composable
private fun TabSign(session: Session, active: Boolean) {
    val signal = session.signal
    if (signal != Signal.None) {
        SessionMark(session, 15.dp)
        return
    }
    val tint = if (active) ink.text else ink.muted
    val agent = session.facts.status.isNotEmpty() || session.facts.conversation || session.facts.app.isNotEmpty()
    Sign(if (agent) S.Star else S.Prompt, tint = tint, size = 15.dp)
}

/** One thing a long press offers: in its menu, and to TalkBack as an action of what was pressed. */
internal class Offer(val text: Int, val tag: String, val icon: G? = null, val danger: Boolean = false, val run: () -> Unit)

/** A tab's own menu, wherever it is pressed long: on the tab, and on its row in the list. */
internal fun tabOffers(rename: () -> Unit, close: () -> Unit) = listOf(
    Offer(R.string.tab_rename_now, "tab-rename", G.Pencil, run = rename),
    Offer(R.string.tab_close_now, "tab-close", G.X, danger = true, run = close),
)

@Composable
internal fun Offers(offers: List<Offer>, dismiss: () -> Unit) {
    for (offer in offers) {
        val icon = offer.icon
        if (icon != null) Choice(icon, offer.text, offer.tag, offer.danger) { dismiss(); offer.run() }
        else MenuChoice(offer.text, offer.tag, offer.danger) { dismiss(); offer.run() }
    }
}

@Composable
internal fun Choice(icon: G, text: Int, tag: String = "", danger: Boolean = false, enabled: Boolean = true, choose: () -> Unit) {
    DropdownMenuItem(
        text = { Text(t(text), color = if (danger) ink.danger else ink.text) },
        leadingIcon = { Glyph(icon, tint = if (danger) ink.danger else ink.muted, size = 20.dp) },
        modifier = if (tag.isBlank()) Modifier else Modifier.testTag(tag), enabled = enabled, onClick = choose,
    )
}

/** "+" at the end of the tabs: a shell, the installed agents by name, a browser. */
@Composable
private fun NewTabMenu(state: WorkspaceState, open: Boolean, dismiss: () -> Unit) {
    val host = state.host
    Menu(open, dismiss) {
        Choice(G.SquareTerminal, R.string.terminal, "launch-shell") { dismiss(); state.stateNewTab() }
        val session = host.selectedSession
        if (host.profile.isBridge && session != null) {
            val names = (host.projects.listing.agents + host.projects.listing.taskAgents).ifEmpty { host.programs }.distinct()
            val chats = host.projects.listing.chatAgents
            for (command in names) {
                val program = AgentProgram.named(command) ?: continue
                // Chat or Terminal, where this computer offers the agent as a chat.
                val chat = program.chatName in chats
                if (chat) DropdownMenuItem(text = { Text(t(R.string.chat_as, program.label)) },
                    leadingIcon = { Glyph(G.MessagesSquare, tint = ink.muted, size = 18.dp) },
                    modifier = Modifier.testTag("launch-chat-$command"), onClick = { dismiss(); state.launchChat(program) })
                DropdownMenuItem(text = { Text(if (chat) t(R.string.terminal_as, program.label) else program.label) },
                    leadingIcon = { Sign(S.Star, tint = ink.muted, size = 18.dp) },
                    modifier = Modifier.testTag("launch-$command"), onClick = { dismiss(); state.launch(program) })
            }
        }
        if (host.conversations.able) Choice(G.RotateCcwClock, R.string.resume_menu, "launch-resume") { dismiss(); state.fleet.resume(host) }
        Choice(G.Globe, R.string.browser, "launch-browser") { dismiss(); state.fleet.open(BrowserPage(host)) }
    }
}

/** "…": Find, Files, Browser, Screens, Full screen, then the tab's own two. */
@Composable
private fun MoreMenu(state: WorkspaceState, target: Target, open: Boolean, dismiss: () -> Unit) {
    val host = target.host
    fun go(page: Panel) { dismiss(); if (target.selected) state.fleet.open(page) }
    Menu(open, dismiss) {
        Choice(G.Search, R.string.space_find, "terminal-find") { dismiss(); state.finding = target }
        if (host.canUseFiles || !target.session.raw) Choice(G.Folder, R.string.files, "workspace-files") {
            if (host.canUseFiles) go(FileBrowser(host, target.session)) else go(ProjectFilesPage(target.session))
        }
        Choice(G.Globe, R.string.browser, "workspace-browser") { go(BrowserPage(host)) }
        if (host.canReadVideo) Choice(G.Monitor, R.string.space_screens, "workspace-screens") { go(LivePage(host)) }
        if (host.ships.supported != true && !target.session.raw) Choice(G.Diff, R.string.changes, "workspace-review") {
            dismiss(); state.openChanges()
        }
        Choice(G.Fullscreen, R.string.space_full, "workspace-full") { dismiss(); host.full() }
        val form = state.otherForm(target.session)
        if (form != null) Choice(if (form) G.MessagesSquare else G.SquareTerminal, form.formName, "chat-form") {
            dismiss(); state.showForm(target, form)
        }
        // Before 0.19 a computer can show no conversation that goes on in its Terminal: there a chat takes its place.
        else if (!host.sidebar.follows && AgentProgram.Claude.chatName in host.projects.listing.chatAgents &&
            target.session.facts.let { AgentProgram.told(it.app, it.program) } == AgentProgram.Claude)
            Choice(G.MessagesSquare, R.string.chat_continue_chat, "as-chat") { dismiss(); state.continueAsChat(target) }
        HorizontalDivider(color = ink.hairline)
        if (!target.session.raw) Choice(G.Pencil, R.string.tab_rename_now, "tab-rename") { dismiss(); state.rename = target }
        Choice(G.X, R.string.tab_close_now, "tab-close", danger = true) { dismiss(); state.closing = CloseIntent(target) }
    }
}

/** The form the conversation in [session]'s tab is not shown in: true, as a chat; false, in its Terminal. None where
 * the tab has no conversation with two. */
internal fun WorkspaceState.otherForm(session: Session): Boolean? {
    if (session.raw || session.ended || session.document != null) return null
    host.chat(session.id)?.let { return it.state?.form == "terminal" }
    return if (session.id in host.sidebar.talks) !session.talk.chat else null
}

private val Boolean.formName get() = if (this) R.string.chat_show else R.string.chat_show_terminal
private val Boolean.formSign get() = if (this) S.Chat else S.Prompt

/** One that goes on in its Terminal only looks different, at once. For a chat its program gives way to the agent's own,
 * or the other way, so one at work is asked about first; one whose turn goes on through it changes at once. */
internal fun WorkspaceState.showForm(target: Target, asChat: Boolean) {
    val room = host.chat(target.id)
    when {
        room == null -> host.showTalk(target.session, asChat)
        asChat && room.keepsItsTurn -> room.form("chat")
        asChat -> continueAsChat(target)
        else -> room.changeForm("terminal")
    }
}

internal fun WorkspaceState.launch(program: AgentProgram) = newTab { session ->
    if (program.tab) AgentTab(session.id, session.workspaceFolder, program).attempt().open(host::request)
    else openNamed(program.command, session)
}

/** A new tab of the workspace whose program is the agent as a chat: an argv of one word, `chat:claude`. */
internal fun WorkspaceState.launchChat(program: AgentProgram) = newTab { session -> openNamed(program.chat, session) }

/** Opens [program] in the workspace of [session], as the computer knows it by that name. */
private suspend fun WorkspaceState.openNamed(program: String, session: Session): Int {
    val workspace = host.projects.listing.workspace(session.id)?.takeIf { it.id.isNotEmpty() }
    val reply = host.request(workspace?.let { Request.workspaceProgram(it.id, listOf(program), it.folder) }
        ?: Request.open(listOf(program), session.workspaceFolder))
    return (reply as Reply.Opened).id
}

/** Goes to the tab [open] gives, or tells why there is none. */
private fun WorkspaceState.newTab(open: suspend (Session) -> Int) {
    val session = host.selectedSession ?: return
    val opening = host.beginOpening() ?: return
    host.scope.launch {
        try {
            host.selectOpened(open(session), opening)
        } catch (error: Exception) {
            opening.finish()
            host.notice = error.projectMessage()
        }
    }
}

/** An agent in a Terminal that goes on as a chat: asked about first while it works or waits for an answer, and why it did
 * not go on, in the engine's words. */
internal class ChatIntent(val target: Target) {
    var problem by mutableStateOf<String?>(null)
    var stopping by mutableStateOf(false)
}

private val Session.atWork get() = signal == Signal.Working || signal == Signal.Waiting

internal fun WorkspaceState.continueAsChat(target: Target) {
    if (!target.valid) return
    val intent = ChatIntent(target)
    if (target.session.atWork) asChat = intent else continueAsChat(intent)
}

/** The Core puts a chat in the Terminal's place that goes on with its Claude Code conversation (tag 60); one that was a
 * chat before comes back. What still works is stopped first, by one Esc as at its own keys: a second would open Claude
 * Code's list of messages. */
internal fun WorkspaceState.continueAsChat(intent: ChatIntent) {
    val target = intent.target
    host.scope.launch {
        intent.problem = null
        intent.stopping = true
        try {
            target.check()
            if (target.session.atWork) {
                target.session.write(byteArrayOf(0x1b))
                withTimeoutOrNull(8_000) { snapshotFlow { target.session.atWork }.first { !it } }
                    ?: throw LinkException(Failure.Remote, "Claude Code is working: stop it first.")
            }
            target.check()
            val room = host.chat(target.id)
            if (room != null) room.form("chat")
            else {
                val opening = host.beginOpening() ?: throw LinkException(Failure.Conflict)
                // The computer closes this Terminal once the chat is in its place.
                target.session.closing = true
                try {
                    host.selectOpened((host.request(Request.asChat(target.id)) as Reply.Opened).id, opening)
                } catch (error: Exception) {
                    target.session.closing = false
                    opening.finish()
                    throw error
                }
            }
            asChat = null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val words = (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
            intent.problem = words
            asChat = intent.takeIf { words != null }
            if (words == null) host.notice = error.projectMessage()
        } finally {
            intent.stopping = false
        }
    }
}

internal fun WorkspaceState.openChanges() {
    val current = host.selectedSession ?: return
    fleet.open(ReviewPage(current))
}
