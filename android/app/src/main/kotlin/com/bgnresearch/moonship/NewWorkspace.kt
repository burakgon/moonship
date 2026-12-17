package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Where a new workspace's work goes, as the desktop's card says it. */
internal sealed interface Place {
    /** A branch of its own, from the newest of the project's default branch. */
    data object Fresh : Place
    /** Going on from what its source row has committed. */
    data object Here : Place
    data class From(val name: String, val detail: String) : Place
    /** No branch: the project's own files. */
    data object Folder : Place

    fun find(list: BaseList): BranchBase? = when (this) {
        Fresh -> list.default
        Here -> list.bases.firstOrNull()
        is From -> list.bases.filter { it.name == name }.let { same -> same.firstOrNull { it.detail == detail } ?: same.singleOrNull() }
        Folder -> null
    }
}

/** What is to be started. */
internal data class Order(
    val host: Computer, val source: WorkspaceInfo, val words: String, val agent: String, val place: Place, val task: Boolean,
    /** The agent as a chat drawn by the app, in place of its own program in a Terminal. */
    val chat: Boolean = false,
    val isSession: Boolean = false,
)

/** The default branch goes by its own name, wherever its newest commit is. */
private fun plain(name: String) = name.removePrefix("origin/")

/** Words that only lead on to the next one (the host's `leads_on`). */
private val leadsOn = setOf("a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so",
    "that", "is", "as", "if", "ve", "ile", "için", "bir", "bu")

/** The computer's rule for a name from a task's first line, for showing it before the answer. */
internal fun firstLine(task: String): String {
    val line = task.split('\r', '\n', ' ', ' ').firstOrNull { it.isNotBlank() }.orEmpty()
        .filter { it.isWhitespace() || !it.isISOControl() && it !in '‪'..'‮' && it !in '⁦'..'⁩' }
    val title = StringBuilder()
    for (word in line.trim().split(Regex("\\s+"))) {
        val next = if (title.isEmpty()) word else "$title $word"
        if (next.codePointCount(0, next.length) > 36 || next.encodeToByteArray().size > 58) {
            if (title.isEmpty()) title.append(word.take(36))
            // A name cut after "for the" reads as if it went on.
            while (true) {
                val cut = title.lastIndexOf(' ')
                if (cut < 0 || !title.substring(0, cut).contains(' ') || title.substring(cut + 1).lowercase() !in leadsOn) break
                title.setLength(cut)
            }
            break
        }
        title.setLength(0)
        title.append(next)
    }
    return title.toString().takeIf { text -> text.any { it.isLetterOrDigit() } } ?: "Task"
}

/** The sheet for a new workspace. What was typed lives in the fleet, so it is
 * there again after the sheet was closed or a start failed. */
internal class StartForm(val fleet: Fleet, host: Computer, source: WorkspaceInfo, here: Boolean) : Panel, Overlay {
    var host by mutableStateOf(host)
        private set
    var source by mutableStateOf(source)
        private set
    /** Opened from a row with a branch of its own. */
    var fromRow by mutableStateOf(here)
        private set
    var agent by mutableStateOf(fleet.lastAgent(host))
    var place by mutableStateOf<Place>(if (here && source.branch.isNotEmpty() && source.folder != source.root) Place.Here else Place.Fresh)
    var bases by mutableStateOf<BaseList?>(null)
        private set
    var reading by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
    var says by mutableStateOf<String?>(null)
    var picking by mutableStateOf(false)
    private var serial = 0

    init { read() }

    val words get() = fleet.startWords
    val listing get() = host.projects.listing
    val tasks get() = listing.workspaceTasks
    val agents get() = (if (tasks) listing.taskAgents else listing.agents).filter { AgentProgram.named(it) != null }
    /** Chat or Terminal, for an agent this computer holds chats of: on a phone a chat, until its Terminal is chosen here. */
    var chosen by mutableStateOf<Boolean?>(null)
    val chat get() = chosen ?: fleet.settings.file.getBoolean("starts-chats." + host.id, true)
    val chats get() = AgentProgram.named(agent)?.chatName?.let { it in listing.chatAgents } == true
    val asChat get() = chat && chats
    val takesTask get() = tasks && agent.isNotEmpty()
    val branching get() = source.git && bases?.bases?.isEmpty() != true
    val folderAllowed get() = listing.sharedWorkspaces || !source.git

    fun read() {
        val ticket = ++serial
        bases = null
        problem = null
        if (!source.git || !host.interactive) return
        reading = true
        val target = host
        val id = source.id
        target.scope.launch {
            try {
                val list = ProjectDirectory(target::request).bases(id)
                if (ticket == serial) bases = list
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (ticket == serial) problem = error.explanation()
            } finally {
                if (ticket == serial) reading = false
            }
        }
    }

    fun project(computer: Computer, row: WorkspaceInfo) {
        says = null
        if (computer === host && row.root == source.root) return
        host = computer
        source = row
        fromRow = false
        place = Place.Fresh
        if (agent.isNotEmpty() && agent !in agents) agent = fleet.lastAgent(computer)
        read()
    }

    fun whereTo(context: (Int, String) -> String, folder: String, fresh: String): String {
        if (!branching || place == Place.Folder) return folder
        val base = bases?.let(place::find)
        return when (val at = place) {
            is Place.From -> context(R.string.start_from, at.name)
            Place.Here -> if (source.branch.isNotEmpty()) context(R.string.start_from, source.branch)
                else base?.let { context(R.string.start_from, plain(it.name)) } ?: fresh
            else -> base?.let { context(R.string.start_from, if (it.name == "HEAD") it.short else plain(it.name)) } ?: fresh
        }
    }

    fun order() = Order(host, source, words.text.toString().trim(), agent,
        if (branching) place else Place.Folder, takesTask && words.text.isNotBlank(), asChat,
        source.isSession(listing.sessions))

    val ready get() = host.interactive && host.projects.available && words.text.toString().toByteArray().size <= TASK_LIMIT
}

/** A sheet drawn over the screen it was opened from. */
internal interface Overlay : Panel

internal fun Fleet.lastAgent(host: Computer): String {
    val listing = host.projects.listing
    val known = (if (listing.workspaceTasks) listing.taskAgents else listing.agents).filter { AgentProgram.named(it) != null }
    val saved = settings.file.getString("agent." + host.id, null)
    return saved?.takeIf { it.isEmpty() || it in known } ?: known.firstOrNull().orEmpty()
}

internal fun Fleet.newSession(computer: Computer? = null) {
    val host = computer ?: selected?.takeIf { it.interactive } ?: saved.firstOrNull { it.interactive }
    if (host == null) {
        open(Panel.Computers)
        return
    }
    val liveCwd = if (host === selected) host.selectedSession?.facts?.folder?.takeIf { it.isNotEmpty() } else null
    if (host.profile.isBridge) {
        if (host.projects.available || host.projects.changing) {
            host.projects.newSession(this, liveCwd)
        } else {
            host.newTerminal(liveCwd.orEmpty())
        }
    } else {
        host.openShell()
    }
}

internal fun Fleet.newWorkspace(computer: Computer? = null, row: WorkspaceInfo? = null) {
    val host = computer ?: selected?.takeIf { it.projects.available } ?: saved.firstOrNull { it.projects.available }
    if (host == null) {
        open(Panel.Computers)
        return
    }
    val active = if (computer == null && host === selected) host.projects.active else null
    val liveCwd = if (host === selected) host.selectedSession?.facts?.folder?.takeIf { it.isNotEmpty() } else null
    val listing = host.projects.listing
    val all = listing.workspaces.filter { it.id.isNotEmpty() }
    val lastUsed: (WorkspaceInfo) -> Long = { ws ->
        ws.terminals.mapNotNull(host.sessions::get).maxOfOrNull { it.lastUsed } ?: 0L
    }
    val source = row ?: pickWorkspaceTarget(all, active, liveCwd, listing.sessions, lastUsed)?.let { mainOf(host, it) }
    if (source == null) open(AddProject(host))
    else open(StartForm(this, host, source, here = row != null))
}

internal fun pickWorkspaceTarget(
    workspaces: List<WorkspaceInfo>,
    active: WorkspaceInfo?,
    liveCwd: String?,
    hostSessions: Boolean,
    lastUsed: (WorkspaceInfo) -> Long = { 0L },
): WorkspaceInfo? {
    if (active != null && !active.isSession(hostSessions)) return active
    val projects = workspaces.filter { !it.isSession(hostSessions) }
    val byCwd = liveCwd?.takeIf { it.startsWith('/') }?.let { dir ->
        projects
            .filter { it.folder.isNotEmpty() && (dir == it.folder || if (it.folder == "/") dir.startsWith("/") else dir.startsWith(it.folder + "/")) }
            .maxWithOrNull(compareBy<WorkspaceInfo> { it.folder.length }.thenBy { it.folder == it.root && !it.additional })
    }
    val recent = projects.filter { lastUsed(it) > 0L }.maxByOrNull(lastUsed)
    return byCwd
        ?: recent
        ?: projects.firstOrNull { it.folder == it.root }
        ?: projects.firstOrNull()
        ?: active
        ?: workspaces.firstOrNull()
}

/** The project's own row for any workspace of it. */
private fun mainOf(host: Computer, row: WorkspaceInfo) =
    host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.root == row.root && it.folder == it.root && !it.additional }
        ?: host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.root == row.root && it.folder == it.root }
        ?: row

/** One workspace on its way: asked for on the sheet and made while the user goes on. */
internal class Starting(val id: Long, val order: Order, private val before: Set<String>, val moves: Long) {
    sealed interface State {
        data object Underway : State
        data class Made(val terminal: Int) : State
        data class Failed(val reason: String) : State
    }
    var state by mutableStateOf<State>(State.Underway)
    val host get() = order.host
    val name get() = when {
        order.words.isBlank() && order.isSession -> "Session"
        order.words.isBlank() -> host.app.getString(R.string.start_default_name)
        else -> firstLine(order.words)
    }

    /** Whether the list shows it by itself now. */
    fun listed(listing: ProjectListing): Boolean = when (val now = state) {
        is State.Made -> listing.workspace(now.terminal) != null
        is State.Failed -> false
        State.Underway -> listing.workspaces.any { it.root == order.source.root && it.id !in before && it.name.startsWith(name) }
    }
}

private const val NAME_USED = "That name is already in use here. Choose another workspace name."
private const val CONFLICT = "This branch or folder already exists. Choose another name."

/** Asks the computer for it once. Only a name that is taken is tried again
 * with the next number: nothing was made then. */
internal fun Fleet.start(form: StartForm) {
    val order = form.order()
    val host = order.host
    if (!form.ready) return
    host.app.settings.file.edit { putString("agent." + host.id, order.agent); form.chosen?.let { putBoolean("starts-chats." + host.id, it) } }
    val before = host.projects.listing.workspaces.filter { it.root == order.source.root }.map { it.id }.toSet()
    val item = Starting(System.nanoTime(), order, before, moves)
    starts.add(item)
    form.words.clearText()
    back()
    host.scope.launch {
        val api = ProjectDirectory(host::request)
        try {
            val base = if (order.place == Place.Folder) null else {
                val list = form.bases ?: api.bases(order.source.id)
                order.place.find(list) ?: throw StartProblem(host.app.getString(R.string.start_branch_gone))
            }
            val used = host.projects.listing.workspaces.filter { it.root == order.source.root }.map { it.name.lowercase() }.toSet()
            val isSession = order.source.isSession(host.projects.listing.sessions)
            val names = if (order.task) listOf("") else if (order.words.isBlank() && isSession) {
                (1..60).map { "Session $it" }.filter { it.lowercase() !in used }.take(20)
            } else {
                val first = if (order.words.isBlank()) host.app.getString(R.string.start_default_name) else firstLine(order.words)
                (0 until 60).map { if (it == 0) first else "$first ${it + 1}" }.filter { it.lowercase() !in used }.take(20)
            }
            val tasks = host.projects.listing.workspaceTasks
            var made: Started? = null
            var reason = NAME_USED
            for (name in names) {
                try {
                    made = if (!order.source.git && !host.projects.listing.sharedWorkspaces) {
                        Started(api.open(order.source.id), "", "")
                    } else api.start(order.source.id, name, base?.key, tasks,
                        // As a chat: `chat:claude`, its first words the chat's first message.
                        order.agent.ifEmpty { null }?.let { if (order.chat) AgentProgram.named(it)?.chat ?: it else it },
                        order.words.takeIf { order.task })
                    break
                } catch (error: LinkException) {
                    val detail = error.detail
                    if (error.failure == Failure.Remote && (detail == NAME_USED || detail == CONFLICT)) reason = detail
                    else throw error
                }
            }
            val result = made ?: throw StartProblem(reason)
            item.state = Starting.State.Made(result.terminal)
            if (result.warning.isNotBlank()) host.notice = R.string.start_warning
            host.projects.refresh()
            // Into the new workspace only when the user did nothing else since.
            if (moves == item.moves && !locked) {
                withTimeoutOrNull(8_000) { snapshotFlow { host.sessions[result.terminal] }.first { it != null } }
                if (moves == item.moves && host.sessions[result.terminal] != null) show(host, result.terminal)
            }
            withTimeoutOrNull(15_000) { snapshotFlow { item.listed(host.projects.listing) }.first { it } }
            starts.remove(item)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val reason = (error as? StartProblem)?.message ?: error.explanation()
                ?: host.app.getString((error as? ProjectException)?.let { error.projectMessage() } ?: error.failure().message())
            item.state = Starting.State.Failed(reason)
            host.scope.launch { host.projects.refresh() }
        }
    }
}

private class StartProblem(message: String) : Exception(message)

/** A failed start opened again, with everything as it was and the reason. */
internal fun Fleet.again(item: Starting) {
    val order = item.order
    val host = order.host
    if (host !in saved) return
    starts.remove(item)
    val form = StartForm(this, host, order.source, order.place == Place.Here)
    form.agent = order.agent
    if (form.chats) form.chosen = order.chat
    form.place = order.place
    form.says = (item.state as? Starting.State.Failed)?.reason
    if (startWords.text.isBlank()) startWords.setTextAndPlaceCursorAtEnd(order.words)
    open(form)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun StartSheet(fleet: Fleet, form: StartForm) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val card = ink.card
    ModalBottomSheet(onDismissRequest = { if (fleet.panel === form) fleet.back() }, sheetState = sheet, containerColor = card,
        contentColor = ink.text, modifier = Modifier.testTag("new-workspace-sheet")) {
        Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, bottom = 18.dp).imePadding()) {
            if (form.picking) BranchList(form) else Form(fleet, form)
        }
    }
}

@Composable
private fun Form(fleet: Fleet, form: StartForm) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(form) { focus.requestFocus() }
    val host = form.host
    val hint = if (form.takesTask) t(R.string.start_hint, AgentProgram.named(form.agent)?.label ?: form.agent) else t(R.string.start_name)
    BasicTextField(form.words, Modifier.fillMaxWidth().heightIn(min = 150.dp, max = 320.dp).focusRequester(focus)
        .testTag("new-words").semantics { contentDescription = hint }.padding(horizontal = 4.dp),
        textStyle = TextStyle(color = ink.text, fontSize = 19.sp, lineHeight = 26.sp), cursorBrush = SolidColor(ink.tint),
        decorator = { field ->
            Box {
                if (form.words.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 19.sp, lineHeight = 26.sp)
                field()
            }
        })
    Spacer(Modifier.height(8.dp))
    @OptIn(ExperimentalLayoutApi::class)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        ProjectChip(fleet, form)
        AgentChip(form)
        PlaceChip(form)
    }
    val note = form.says?.let { it to true }
        ?: if (!host.interactive) t(R.string.start_offline, host.profile.name) to true
        else form.problem?.takeIf { form.place != Place.Folder }?.let { it to true }
        ?: if (!form.tasks && form.agent.isNotEmpty()) t(R.string.start_update, host.profile.name) to false else null
    if (note != null) Text(note.first, Modifier.padding(top = 12.dp, start = 4.dp, end = 4.dp).testTag("new-note"),
        color = if (note.second) ink.danger else ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
    Spacer(Modifier.height(14.dp))
    val start = t(R.string.start)
    Box(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(17.dp))
        .background(if (form.ready) ink.text else ink.text.copy(alpha = .2f))
        .clickable(enabled = form.ready, role = Role.Button) { fleet.start(form) }
        .semantics { contentDescription = start }.testTag("new-start"), contentAlignment = Alignment.Center) {
        Text(start, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
    }
}

@Composable
private fun Chip(label: String, tag: String, opens: Boolean, leading: @Composable () -> Unit, menu: @Composable (() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    Box {
        // The keyboard goes first, so that the sheet keeps its place under the menu.
        Row(Modifier.height(38.dp).clip(RoundedCornerShape(13.dp)).background(ink.text.copy(alpha = .07f))
            .clickable(enabled = opens, role = Role.Button) { keyboard?.hide(); focus.clearFocus(); open = true }
            .testTag(tag).padding(horizontal = 13.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            leading()
            Text(label, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp))
            if (opens) Sign(S.Down, tint = ink.quiet, size = 12.dp)
        }
        if (opens) DropdownMenu(open, { open = false }) { menu { open = false } }
    }
}

@Composable
private fun ProjectChip(fleet: Fleet, form: StartForm) {
    val several = fleet.saved.count { it.profile.isBridge && it.interactive } > 1
    val label = if (several) form.source.project + " · " + form.host.profile.name else form.source.project
    Chip(visibleText(label), "new-project", true, { Tile(form.source.project, form.host.hueOf(form.source.root), 18.dp) }) { close ->
        for (computer in fleet.saved.filter { it.profile.isBridge && it.projects.available }) {
            if (several) Text(computer.profile.name, Modifier.padding(horizontal = 16.dp, vertical = 6.dp), color = ink.muted,
                fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            for (row in computer.projects.listing.workspaces.filter { it.id.isNotEmpty() && it.folder == it.root }.distinctBy { it.root }) {
                DropdownMenuItem(text = { Text(visibleText(row.project)) },
                    leadingIcon = { Tile(row.project, computer.hueOf(row.root), 20.dp) },
                    trailingIcon = { if (computer === form.host && row.root == form.source.root) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                    onClick = { close(); form.project(computer, row) })
            }
        }
        HorizontalDivider(color = ink.hairline)
        DropdownMenuItem(text = { Text(t(R.string.open_folder_here)) }, leadingIcon = { Glyph(G.FolderOpen, tint = ink.muted, size = 20.dp) },
            onClick = { close(); fleet.back(); fleet.open(AddProject(form.host)) })
    }
}

@Composable
private fun AgentChip(form: StartForm) {
    @Composable fun name(program: String) = if (program.isEmpty()) t(R.string.terminal) else AgentProgram.named(program)?.label ?: program
    Chip(if (form.asChat) t(R.string.chat_as, name(form.agent)) else name(form.agent), "new-agent", true, {
        if (form.agent.isEmpty()) Sign(S.Prompt, tint = ink.muted, size = 15.dp) else Sign(S.Star, tint = ink.muted, size = 15.dp)
    }) { close ->
        for (program in form.agents) DropdownMenuItem(text = { Text(name(program)) },
            leadingIcon = { Sign(S.Star, tint = ink.muted, size = 18.dp) },
            trailingIcon = { if (form.agent == program) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
            modifier = Modifier.testTag("agent-$program"), onClick = { close(); form.says = null; form.agent = program })
        if (form.agents.isNotEmpty()) HorizontalDivider(color = ink.hairline)
        DropdownMenuItem(text = { Text(t(R.string.terminal)) }, leadingIcon = { Sign(S.Prompt, tint = ink.muted, size = 18.dp) },
            trailingIcon = { if (form.agent.isEmpty()) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
            modifier = Modifier.testTag("agent-terminal"), onClick = { close(); form.says = null; form.agent = "" })
        // How the agent is shown: a chat drawn here, or its own program in a Terminal.
        if (form.chats) {
            HorizontalDivider(color = ink.hairline)
            for ((chat, label) in listOf(true to R.string.chat_form_chat, false to R.string.chat_form_terminal))
                DropdownMenuItem(text = { Text(t(label)) },
                    leadingIcon = { Glyph(if (chat) G.MessagesSquare else G.SquareTerminal, tint = ink.muted, size = 18.dp) },
                    trailingIcon = { if (form.chat == chat) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                    modifier = Modifier.testTag(if (chat) "agent-as-chat" else "agent-as-terminal"), onClick = { close(); form.chosen = chat })
        }
    }
}

@Composable
private fun PlaceChip(form: StartForm) {
    val folder = t(R.string.start_folder)
    val fresh = t(R.string.start_new_branch)
    val from = @Composable { name: String -> t(R.string.start_from, name) }
    val label = form.whereTo({ id, name -> form.fleet.app.getString(id, name) }, folder, fresh)
    Chip(visibleText(label), "new-place", form.branching, { Sign(S.Branch, tint = ink.muted, size = 15.dp) }) { close ->
        val list = form.bases
        val named = mutableListOf<String>()
        fun pick(place: Place) { close(); form.says = null; form.place = place }
        val default = list?.default
        if (default != null) {
            named += plain(default.name)
            DropdownMenuItem(text = { Text(from(plain(default.name))) }, trailingIcon = { if (form.place == Place.Fresh) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                modifier = Modifier.testTag("place-fresh"), onClick = { pick(Place.Fresh) })
        }
        if (form.fromRow && form.source.branch.isNotEmpty() && form.source.branch !in named) {
            named += form.source.branch
            DropdownMenuItem(text = { Text(from(form.source.branch)) }, trailingIcon = { if (form.place == Place.Here) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                modifier = Modifier.testTag("place-here"), onClick = { pick(Place.Here) })
        }
        (form.place as? Place.From)?.let { at ->
            DropdownMenuItem(text = { Text(from(at.name)) }, trailingIcon = { Glyph(G.Check, tint = ink.tint, size = 18.dp) }, onClick = { close() })
        }
        if (list != null && list.bases.size > named.size) DropdownMenuItem(text = { Text(t(R.string.start_other)) },
            modifier = Modifier.testTag("place-other"), onClick = { close(); form.picking = true })
        if (form.folderAllowed) {
            HorizontalDivider(color = ink.hairline)
            DropdownMenuItem(text = { Text(t(R.string.start_in_folder)) },
                trailingIcon = { if (form.place == Place.Folder) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                modifier = Modifier.testTag("place-folder"), onClick = { pick(Place.Folder) })
        }
    }
}

/** "Other branch…": every branch the computer lists, found by any words. */
@Composable
private fun ColumnScope.BranchList(form: StartForm) {
    var query by remember { mutableStateOf("") }
    val all = form.bases?.bases.orEmpty()
    val words = query.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    val found = all.filter { base -> "${base.name} ${base.detail} ${base.short}".lowercase().let { text -> words.all { it in text } } }
    Text(t(R.string.start_which), fontWeight = FontWeight.SemiBold, fontSize = 17.sp, modifier = Modifier.padding(4.dp))
    Field(query, t(R.string.search), Modifier.testTag("branch-search"), G.Search, focus = true) { query = it.take(200) }
    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
        if (found.isEmpty()) item { CopyText(t(R.string.start_no_branch), Modifier.padding(16.dp)) }
        items(found, key = { it.key }) { base ->
            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(10.dp)).clickable {
                form.place = Place.From(if (base.name == "HEAD") base.short else base.name, base.detail)
                form.picking = false
            }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Sign(S.Branch, tint = ink.muted, size = 16.dp)
                Text(visibleText(if (base.name == "HEAD") t(R.string.start_current_commit) else base.name), Modifier.weight(1f),
                    maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                if (base.detail != "Local branch") Text(base.detail, color = ink.quiet, fontSize = 13.sp, maxLines = 1)
            }
        }
    }
    TextButton({ form.picking = false }, Modifier.align(Alignment.End)) { Text(t(R.string.back)) }
}

/** The colour a project has in the list of its computer. */
internal fun Computer.hueOf(root: String): Int =
    entries(projects.listing.workspaces).firstOrNull { it.workspace.root == root }?.hue ?: 0
