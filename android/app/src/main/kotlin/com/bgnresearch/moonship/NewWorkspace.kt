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
    /** The profile [agent] names, on a computer of profiles (0.25), and what its start says of the model and effort. */
    val profile: AgentProfile? = null,
    val choice: List<String> = emptyList(),
) {
    /** What the computer is told to start: `chat:claude`, `agent:claude@work`; none for a Terminal. */
    val program: String? get() = profile?.let { AgentStarts.program(it, chat) }
        ?: agent.ifEmpty { null }?.let { if (chat) AgentProgram.named(it)?.chat ?: it else it }
}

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
internal class StartForm(val fleet: Fleet, host: Computer, source: WorkspaceInfo, here: Boolean) : Panel, Overlay, java.io.Closeable {
    /** What was written here before an issue's words filled the sheet: it comes back once this one is started or left. */
    var aside: String? = null

    override fun close() {
        aside?.let { fleet.startWords.setTextAndPlaceCursorAtEnd(it) }
        aside = null
    }

    var host by mutableStateOf(host)
        private set
    var source by mutableStateOf(source)
        private set
    /** Opened from a row with a branch of its own. */
    var fromRow by mutableStateOf(here)
        private set
    /** The agent chosen here; none: what the project was last started with. */
    private var picked by mutableStateOf<String?>(null)
    /** A profile's id where the computer has profiles, an agent's name on one of before, "" for a Terminal only: as chosen
     * here, else what the project or the computer was last started with where it is still offered (0.27), else what this
     * phone last made a workspace with there. */
    var agent: String
        get() = picked ?: host.lastStarted(source.root).profile?.takeIf { it.isEmpty() || it in agents } ?: fleet.lastAgent(host)
        set(value) { picked = value }
    private var placed by mutableStateOf<Place?>(null)
    /** As chosen here, else the row's own branch where it was opened from one, else where the project's last new workspace
     * was made, else a new branch from the default one. */
    var place: Place
        get() = placed ?: if (fromRow && source.branch.isNotEmpty() && source.folder != source.root) Place.Here
            else opensAt(host.lastStarted(source.root).place, folderAllowed) ?: Place.Fresh
        set(value) { placed = value }
    /** The picker of who starts it is open over the sheet. */
    var choosing by mutableStateOf(false)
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
    /** The agents it offers: by their profiles' ids where the computer has profiles. */
    val agents get() = startAgents(host)
    /** The profile chosen, on a computer of profiles. */
    val profile get() = host.agentProfiles?.firstOrNull { it.id == agent }
    /** The agent's program, chosen by itself or through a profile. */
    val program get() = profile?.program ?: AgentProgram.named(agent)
    /** The model and effort chosen for a profile's start; none: its own. The app keeps none of its own for such a computer. */
    var model by mutableStateOf<ModelPick?>(null)
    /** Chat or Terminal, for an agent this computer holds chats of: on a phone a chat, until its Terminal is chosen here. */
    var chosen by mutableStateOf<Boolean?>(null)
    val chat get() = chosen ?: fleet.settings.file.getBoolean("starts-chats." + host.id, true)
    val chats get() = program?.let { host.canChat(it) } == true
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
        placed = null
        if (picked?.let { it.isNotEmpty() && it !in agents } == true) picked = null
        model = null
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

    /** The model and effort a profile starts with here: its own, until one is chosen. */
    val choice get() = model ?: profile?.let { AgentStarts.own(it, host.modelLists[it.agent]?.isNotEmpty() ?: true) } ?: ModelPick()

    fun order(): Order {
        val profile = profile
        // Through the profile: the model and effort only where they were changed here, as the options of "+" say them.
        val choice = profile?.let { AgentStarts.choice(it, choice, host.modelLists[it.agent]?.isNotEmpty() ?: true) }.orEmpty()
        return Order(host, source, words.text.toString().trim(), agent,
            if (branching) place else Place.Folder, takesTask && words.text.isNotBlank(), asChat, profile, choice)
    }

    val ready get() = host.interactive && host.projects.available && words.text.toString().toByteArray().size <= TASK_LIMIT
}

/** Where the project's last new workspace was made, as a place of this sheet: in its folder where that may be, else a new
 * branch. */
internal fun opensAt(last: LastStart.Place?, folderAllowed: Boolean): Place? = when (last) {
    LastStart.Place.Folder -> if (folderAllowed) Place.Folder else Place.Fresh
    LastStart.Place.Branch -> Place.Fresh
    null -> null
}

/** A sheet drawn over the screen it was opened from. */
internal interface Overlay : Panel

/** The agents a new workspace can start on [host]: by their profiles' ids where it has profiles. */
internal fun startAgents(host: Computer): List<String> {
    val listing = host.projects.listing
    val known = (if (listing.workspaceTasks) listing.taskAgents else listing.agents).filter { AgentProgram.named(it) != null }
    return host.agentProfiles?.filter { it.agent in known }?.map { it.id } ?: known
}

internal fun Fleet.lastAgent(host: Computer): String {
    val known = startAgents(host)
    val saved = settings.file.getString("agent." + host.id, null)
    return saved?.takeIf { it.isEmpty() || it in known } ?: known.firstOrNull().orEmpty()
}

internal fun Fleet.newWorkspace(computer: Computer? = null, row: WorkspaceInfo? = null) {
    val host = computer ?: selected?.takeIf { it.projects.available } ?: saved.firstOrNull { it.projects.available }
    if (host == null) {
        open(Panel.Computers)
        return
    }
    val active = if (computer == null && host === selected) host.projects.active else null
    val source = row ?: active?.let { mainOf(host, it) } ?: host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.folder == it.root }
        ?: host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() }
    if (source == null) open(AddProject(host))
    else open(StartForm(this, host, source, here = row != null))
}

/** The project's own row for any workspace of it. */
private fun mainOf(host: Computer, row: WorkspaceInfo) =
    host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.root == row.root && it.folder == it.root } ?: row

/** One workspace on its way: asked for on the sheet and made while the user goes on. */
internal class Starting(val id: Long, val order: Order, private val before: Set<String>, val moves: Long) {
    sealed interface State {
        data object Underway : State
        data class Made(val terminal: Int) : State
        data class Failed(val reason: String) : State
    }
    var state by mutableStateOf<State>(State.Underway)
    val host get() = order.host
    val name get() = if (order.words.isBlank()) host.app.getString(R.string.start_default_name) else firstLine(order.words)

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
            val names = if (order.task) listOf("") else {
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
                        // As a chat: `chat:claude`, its first words the chat's first message; a profile's with what was chosen.
                        order.program, order.words.takeIf { order.task }, order.choice)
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
    order.profile?.let { profile ->
        val models = host.modelLists[profile.agent]
        fun said(word: String) = order.choice.indexOf(word).takeIf { it >= 0 }?.let { order.choice.getOrNull(it + 1) }
        if (order.choice.isNotEmpty()) form.model = ModelPick(said("--model") ?: profile.model, said("--effort").orEmpty())
            .let { if (models != null && it.id.isNotEmpty()) it.validate(models).takeIf { pick -> pick.id.isNotEmpty() } ?: it else it }
    }
    form.place = order.place
    form.says = (item.state as? Starting.State.Failed)?.reason
    if (startWords.text.isBlank()) startWords.setTextAndPlaceCursorAtEnd(order.words)
    open(form)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun StartSheet(fleet: Fleet, form: StartForm) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    // On a phone held sideways the keyboard leaves the sheet a strip: no handle, and what is under the words scrolls up to Start.
    val crowded = crowdedWhileWriting()
    ModalBottomSheet(onDismissRequest = { if (fleet.panel === form) fleet.back() }, sheetState = sheet, containerColor = ink.sheet,
        contentColor = ink.text, sheetMaxWidth = 560.dp, modifier = Modifier.sheetEdge().testTag("new-workspace-sheet"),
        dragHandle = if (crowded) null else ({ BottomSheetDefaults.DragHandle() })) {
        Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, bottom = 18.dp).imePadding()
            .then(if (crowded) Modifier.padding(top = 12.dp).verticalScroll(rememberScrollState()) else Modifier)) {
            // 0.31: what the sheet is, in words, with Cancel.
            if (!form.picking && !crowded) Row(Modifier.fillMaxWidth().padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(t(R.string.new_workspace_title), Modifier.weight(1f).semantics { heading() }, color = ink.text, fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold, maxLines = 1)
                TextButton({ if (fleet.panel === form) fleet.back() }, Modifier.testTag("start-cancel")) { Text(t(R.string.cancel), color = ink.tint) }
            }
            if (form.picking) BranchList(form) else Form(fleet, form)
        }
    }
    if (form.choosing && form.host.agentProfiles != null) StartPicker(form)
}

/** New Workspace beside the work on a wide screen (0.31): its name and Cancel at its head, then the form. */
@Composable
internal fun StartColumn(fleet: Fleet, form: StartForm) {
    androidx.activity.compose.BackHandler { if (fleet.panel === form) fleet.back() }
    Column(Modifier.fillMaxSize().imePadding().testTag("new-workspace-sheet")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ if (fleet.panel === form) fleet.back() }, Modifier.testTag("start-cancel")) { Text(t(R.string.cancel), color = ink.tint) }
            Text(t(R.string.new_workspace_title), Modifier.weight(1f).semantics { heading() }, color = ink.text, fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, bottom = 18.dp)) {
            if (form.picking) BranchList(form) else Form(fleet, form)
        }
    }
    if (form.choosing && form.host.agentProfiles != null) StartPicker(form)
}

@Composable
private fun Form(fleet: Fleet, form: StartForm) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(form) { focus.requestFocus() }
    val host = form.host
    val hint = if (form.takesTask) t(R.string.start_hint, form.profile?.title ?: AgentProgram.named(form.agent)?.label ?: form.agent)
        else t(R.string.start_name)
    // Asked while it is seen: what each plan has left, and the chosen agent's models.
    if (host.agentProfiles != null) {
        LaunchedEffect(host) { host.readPlans() }
        val program = form.program
        LaunchedEffect(host, program) { if (program != null) host.readModels(program) }
    }
    val crowded = crowdedWhileWriting()
    BasicTextField(form.words, Modifier.fillMaxWidth().heightIn(min = if (crowded) 26.dp else 150.dp, max = if (crowded) 104.dp else 320.dp)
        .focusRequester(focus)
        .testTag("new-words").semantics { contentDescription = hint }.padding(horizontal = 4.dp),
        textStyle = TextStyle(color = ink.text, fontSize = 19.sp, lineHeight = 26.sp), cursorBrush = SolidColor(ink.tint),
        decorator = { field ->
            Box {
                if (form.words.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 19.sp, lineHeight = 26.sp)
                field()
            }
        })
    Spacer(Modifier.height(8.dp))
    // Who does it and with what first, then where; on a computer of before profiles as it was.
    val profiles = host.agentProfiles != null
    @OptIn(ExperimentalLayoutApi::class)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (profiles) StartChipButton(form)
        ProjectChip(fleet, form)
        if (!profiles) AgentChip(form)
        PlaceChip(form)
    }
    // Chat or Terminal, where the computer can talk with this agent; remembered.
    if (profiles && form.chats) FormControl(t(R.string.new_tab_open_as), "new-form", form.chat, Modifier.padding(top = 14.dp), wide = true) {
        form.chosen = it
    }
    val note = form.says?.let { it to true } ?: form.aside?.let { t(R.string.start_aside) to false }
        ?: if (!host.interactive) t(R.string.start_offline, host.profile.name) to true
        else form.problem?.takeIf { form.place != Place.Folder }?.let { it to true }
        ?: if (!form.tasks && form.agent.isNotEmpty()) t(R.string.start_update, host.profile.name) to false else null
    if (note != null) Text(note.first, Modifier.padding(top = 12.dp, start = 4.dp, end = 4.dp).testTag("new-note"),
        color = if (note.second) ink.danger else ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
    Spacer(Modifier.height(14.dp))
    val start = t(R.string.start)
    MainButton(start, "new-start", form.ready) { fleet.start(form) }
    // Under it, the way to what was said before (0.31).
    if (host.conversations.able) TextButton({ if (fleet.panel === form) fleet.back(); fleet.resume(host) }, Modifier.fillMaxWidth().padding(top = 4.dp)
        .testTag("start-recent")) { Text(t(R.string.start_recent)) }
}

@Composable
private fun Chip(label: String, tag: String, opens: Boolean, leading: @Composable () -> Unit, menu: @Composable (() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    Box {
        // The keyboard goes first, so that the sheet keeps its place under the menu.
        Row(Modifier.heightIn(min = 42.dp).clip(RoundedCornerShape(14.dp)).background(ink.group)
            .clickable(enabled = opens, role = Role.Button) { keyboard?.hide(); focus.clearFocus(); open = true }
            .testTag(tag).padding(start = 10.dp, end = 13.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            leading()
            Text(label, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp))
            if (opens) Sign(S.Down, tint = ink.quiet, size = 13.dp)
        }
        if (opens) Menu(open, { open = false }) { menu { open = false } }
    }
}

@Composable
private fun ProjectChip(fleet: Fleet, form: StartForm) {
    val several = fleet.saved.count { it.profile.isBridge && it.interactive } > 1
    val label = if (several) form.source.project + " · " + form.host.profile.name else form.source.project
    Chip(visibleText(label), "new-project", true, { Tile(form.source.project, form.host.hueOf(form.source.root), 18.dp, form.source.mark) }) { close ->
        for (computer in fleet.saved.filter { it.profile.isBridge && it.projects.available }) {
            if (several) Text(computer.profile.name, Modifier.padding(horizontal = 16.dp, vertical = 6.dp), color = ink.muted,
                fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            for (row in computer.projects.listing.workspaces.filter { it.id.isNotEmpty() && it.folder == it.root }.distinctBy { it.root }) {
                DropdownMenuItem(text = { Text(visibleText(row.project)) },
                    leadingIcon = { Tile(row.project, computer.hueOf(row.root), 20.dp, row.mark) },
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
    val profiles = form.host.agentProfiles
    @Composable fun name(program: String) = if (program.isEmpty()) t(R.string.terminal)
        else profiles?.firstOrNull { it.id == program }?.title ?: AgentProgram.named(program)?.label ?: program
    val resources = androidx.compose.ui.platform.LocalResources.current
    val words: Words = { id, values -> resources.getString(id, *values) }
    Chip(if (form.asChat) t(R.string.chat_as, name(form.agent)) else name(form.agent), "new-agent", true, {
        if (form.agent.isEmpty()) Sign(S.Prompt, tint = ink.muted, size = 15.dp) else Sign(S.Star, tint = ink.muted, size = 15.dp)
    }) { close ->
        for (program in form.agents) DropdownMenuItem(text = {
            // A profile with what its plan has left under its name.
            val plan = PlanWords.row(form.host.plans[program].takeIf { profiles != null }, words)
            Column {
                Text(name(program))
                if (plan != null) Text(plan.first, color = ink.muted, fontSize = 13.sp, lineHeight = 17.sp)
            }
        },
            leadingIcon = { Sign(S.Star, tint = ink.muted, size = 18.dp) },
            trailingIcon = { if (form.agent == program) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
            modifier = Modifier.testTag("agent-$program"), onClick = { close(); form.says = null; form.agent = program; form.model = null })
        if (form.agents.isNotEmpty()) HorizontalDivider(color = ink.hairline)
        DropdownMenuItem(text = { Text(t(R.string.terminal)) }, leadingIcon = { Sign(S.Prompt, tint = ink.muted, size = 18.dp) },
            trailingIcon = { if (form.agent.isEmpty()) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
            modifier = Modifier.testTag("agent-terminal"), onClick = { close(); form.says = null; form.agent = ""; form.model = null })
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
internal fun Computer.hueOf(root: String): Int = hues(projects.listing.workspaces)[root] ?: 0
