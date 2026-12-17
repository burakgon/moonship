package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.launch

/** What a row says of its agents, in the desktop's order: the one that asks
 * most speaks for the workspace. */
internal enum class Signal(val label: Int) {
    None(0), Done(R.string.space_done), Working(R.string.space_working),
    Waiting(R.string.space_waiting), Failed(R.string.space_failed),
}

internal val Session.signal: Signal
    get() {
        val f = facts
        if (f.exitStatus != null || ended) return Signal.None
        val turn = latestTurn
        return when {
            f.status == "error" || turn?.state == Turn.State.Failed -> Signal.Failed
            turn?.waiting == true || f.status == "blocked" || f.openAsyncQuestions > 0 -> Signal.Waiting
            turn?.pending == true || f.status == "working" -> Signal.Working
            turn?.unread == true || f.status == "done" && id in host.sidebar.unseen -> Signal.Done
            else -> Signal.None
        }
    }

/** A wait status as a shell says it: the exit code, or 128 and the signal. */
internal val Facts.exitCode: Int?
    get() = exitStatus?.let { if (it and 0x7f == 0) (it shr 8) and 0xff else 128 + (it and 0x7f) }

private val shells = setOf("sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "pwsh")

/** A folder as its owner reads it: the home folder as `~`. The phone is not
 * told the computer's home, so the usual places stand for it. */
internal fun abbreviate(path: String): String {
    val home = Regex("^(/Users/[^/]+|/home/[^/]+|/root)(?=/|$)").find(path)?.value ?: return path
    val tail = path.removePrefix(home)
    return if (tail.isEmpty()) "~" else "~$tail"
}

/** What a Terminal last said: an agent's message or question, else a
 * program's title, else the folder a shell is in. */
@Composable
internal fun Session.says(): String {
    val f = facts
    val turn = latestTurn
    if (f.status.isEmpty() && turn == null && !f.conversation) {
        val shell = f.title.isEmpty() || f.title == f.program
        return if (shell && f.program in shells || f.program.isEmpty()) abbreviate(f.folder) else visibleText(tabTitle)
    }
    if (f.exitStatus != null) return t(R.string.space_ended)
    val text = turn?.let { it.question.takeIf { _ -> it.waiting }.orEmpty().ifBlank { it.answer.ifBlank { it.question } } }
        .orEmpty().ifBlank { f.message }
    val line = text.summaryLine()
    // A chat asks in the engine's own words.
    return visibleText(if (id in host.sidebar.chats) said(line) else line).ifBlank {
        if (f.openAsyncQuestions > 0 || f.kind == "question") t(R.string.space_question) else ""
    }
}

internal fun Computer.speaker(row: WorkspaceInfo): Session? {
    val open = row.terminals.mapNotNull(sessions::get).filterNot { it.closing }
    val last = projects.destination(row)
    return open.maxWithOrNull(compareBy<Session> { it.signal }.thenBy { it === last })
}

internal fun Fleet.waiting() = saved.filter { it.interactive }.flatMap { computer ->
    computer.projects.listing.workspaces.mapNotNull { row ->
        computer.speaker(row)?.takeIf { it.signal == Signal.Waiting && (computer !== selected || row != computer.projects.active) }
    }
}

internal fun Fleet.nextWaiting() {
    waiting().firstOrNull()?.let { show(it.host, it.id) }
}

internal fun isHomeFolder(path: String): Boolean =
    path == "/root" ||
        path.removePrefix("/Users/").let { it != path && it.isNotEmpty() && it != "Shared" && '/' !in it } ||
        path.removePrefix("/home/").let { it != path && it.isNotEmpty() && it != "Shared" && '/' !in it }

/** Whether [this] is a home-anchored Session, trusting the host flag when advertised. */
internal fun WorkspaceInfo.isSession(hostSessions: Boolean): Boolean =
    session || (!hostSessions && isHomeFolder(folder) && (!git || additional))

private fun WorkspaceInfo.hasCustomMainName(): Boolean {
    val leaf = folder.substringAfterLast('/').ifEmpty { project }
    return name.isNotEmpty() && name != project && name != leaf && name != branch
}

/** A workspace's title outside the list: `"Home"` for an unnamed base Session,
 * its custom name or project for the project's own folder, else its own name. */
internal fun WorkspaceInfo.displayName(hostSessions: Boolean = false): String {
    val leaf = folder.substringAfterLast('/').ifEmpty { project }
    return when {
        isSession(hostSessions) -> if (name.isEmpty() || (!additional && (name == project || name == leaf))) "Home" else name
        folder == root && !additional && !shared && !hasCustomMainName() -> project
        else -> name
    }
}

internal val WorkspaceInfo.displayName get() = displayName(false)

/** One row of the list, as the desktop draws it (`app/sidebar/list.rs`). */
internal class Entry(val workspace: WorkspaceInfo, val hue: Int, val main: Boolean, val isSession: Boolean = false) {
    private val customMain get() = main && workspace.hasCustomMainName()
    val tile get() = if (isSession) "~" else letters(workspace.project)
    val name get() = when {
        isSession -> {
            val leaf = workspace.folder.substringAfterLast('/').ifEmpty { workspace.project }
            if (workspace.name.isEmpty() || (main && (workspace.name == workspace.project || workspace.name == leaf))) "Home" else workspace.name
        }
        main && !customMain -> workspace.project
        else -> workspace.name
    }
    val aside get() = when {
        isSession -> ""
        main && !customMain -> workspace.branch
        else -> workspace.project
    }
}

/** Pinned rows come first, then Sessions, then projects grouped in computer order.
 * Each project keeps its colour, the next free one where two would match. */
internal fun Computer.entries(rows: List<WorkspaceInfo>): List<Entry> =
    entries(rows, projects.listing.workspaces, sidebar.pins, projects.listing.sessions)

/** Pure for tests: [all] gives each project its colour, so a search never recolours one. */
internal fun entries(
    rows: List<WorkspaceInfo>,
    all: List<WorkspaceInfo>,
    pins: Set<Int>,
    hostSessions: Boolean = false,
): List<Entry> {
    val hues = hues(all)
    val roots = linkedMapOf<String, MutableList<WorkspaceInfo>>()
    for (row in rows) roots.getOrPut(row.root) { mutableListOf() }.add(row)
    val folders = mutableSetOf<String>()
    val own = all.associateWith { !it.additional && folders.add(it.folder) }
    val ordered = roots.values.flatten()
    return ordered
        .sortedWith(compareBy({ row -> if (row.terminals.any { it in pins }) 0 else 1 }, { row -> if (row.isSession(hostSessions)) 0 else 1 }))
        .map { row ->
            val session = row.isSession(hostSessions)
            val main = own[row] != false && row.folder == row.root
            Entry(row, hues[row.root] ?: 0, main, session)
        }
}

/** A colour for each project that stays with its name, the next free one where two would look the same. */
internal fun hues(all: List<WorkspaceInfo>): Map<String, Int> {
    val taken = mutableListOf<Int>()
    val roots = linkedMapOf<String, String>()
    for (row in all) roots.getOrPut(row.root) { row.project }
    return roots.mapValues { (_, project) ->
        val first = ((fnv(project) shr 8) % 8u).toInt()
        (0 until 8).map { (first + it) % 8 }.minBy { hue -> taken.count { it == hue } }.also(taken::add)
    }
}

internal fun fnv(text: String): UInt = text.encodeToByteArray().fold(2166136261u) { hash, byte ->
    (hash xor byte.toUByte().toUInt()) * 16777619u
}

private val hueColors = listOf(
    Triple(0xFF7AA2FF, 0xFF2F62F0, 0xFF4F7DFF), Triple(0xFFFFB86B, 0xFFA35A00, 0xFFFF9F0A),
    Triple(0xFFD7A6FF, 0xFF7A4FC0, 0xFFBF5AF2), Triple(0xFF8FE0FF, 0xFF0B6F96, 0xFF4CBEF0),
    Triple(0xFFFF9D95, 0xFFC4382F, 0xFFFF453A), Triple(0xFF8BE3A4, 0xFF1C7539, 0xFF30D158),
    Triple(0xFFFF9CCF, 0xFFB22E6B, 0xFFFF5FA8), Triple(0xFFEED472, 0xFF785F00, 0xFFFFCC00),
)

/** The first letters of a project's name: of its first two words, or the
 * first two of its only one. */
internal fun letters(name: String): String {
    val words = name.substringAfterLast('/').split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
    val first = words.firstOrNull() ?: return "·"
    fun cut(word: String, count: Int) = word.take(word.offsetByCodePoints(0, minOf(count, word.codePointCount(0, word.length))))
    val one = cut(first, 1)
    return if (words.size > 1) one.uppercase() + cut(words[1], 1).uppercase()
        else one.uppercase() + cut(first, 2).drop(one.length)
}

@Composable
internal fun Tile(project: String, hue: Int, size: Dp = 38.dp, raw: Boolean = false) {
    val (dark, light, base) = hueColors[hue % hueColors.size]
    val text = Color(if (ink.dark) dark else light)
    val fill = Color(base).copy(alpha = if (ink.dark) 0x2b / 255f else 0x22 / 255f)
    Box(Modifier.size(size).background(fill, RoundedCornerShape(size * 0.29f)).clearAndSetSemantics {},
        contentAlignment = Alignment.Center) {
        Text(if (raw) project else letters(project), color = text, maxLines = 1, fontSize = (size.value * 0.4f).sp,
            fontWeight = FontWeight.SemiBold, letterSpacing = (-.3).sp)
    }
}

@Composable
internal fun SessionMark(session: Session, size: Dp = 20.dp, quiet: Boolean = false) {
    val signal = session.signal
    val description = if (signal == Signal.None) null else t(signal.label)
    val mark = Modifier.semantics { if (description != null) contentDescription = description }
    when (signal) {
        Signal.Failed -> Sign(S.Failed, mark, ink.danger, size)
        Signal.Working -> WorkSign(mark, size)
        Signal.Waiting -> AskSign(mark, size)
        Signal.Done -> Sign(S.Check, mark, ink.good, size)
        Signal.None -> if (quiet) Spacer(Modifier.size(size))
    }
}

/** Sizes of the list: the phone's own page, or the column of a wide screen. */
internal class ListSize(val row: Dp, val tile: Dp, val name: Int, val line: Int, val side: Dp, val radius: Dp, val helper: Dp)
private val phoneList = ListSize(64.dp, 38.dp, 16, 14, 12.dp, 18.dp, 34.dp)
private val columnList = ListSize(56.dp, 32.dp, 15, 13, 10.dp, 12.dp, 30.dp)

@Composable
internal fun Home(fleet: Fleet, compact: Boolean = false) {
    if (fleet.saved.isEmpty()) {
        Welcome(fleet)
        return
    }
    val size = if (compact) columnList else phoneList
    Column(Modifier.fillMaxSize().testTag("home")) {
        if (!compact) {
            Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.End) {
                Row(Modifier.clip(CircleShape).background(ink.text.copy(alpha = .09f))) {
                    Round(S.Devices, t(R.string.computers), Modifier.testTag("computers")) { fleet.open(Panel.Computers) }
                    Round(S.Gear, t(R.string.settings), Modifier.testTag("settings")) { fleet.open(Panel.Settings) }
                }
            }
            Text(t(R.string.workspaces), Modifier.padding(start = 20.dp, end = 20.dp, top = 2.dp, bottom = 4.dp).semantics { heading() },
                fontSize = 32.sp, fontWeight = FontWeight.Bold, letterSpacing = (-.64).sp, lineHeight = 38.sp)
        } else {
            NewAction(fleet, compact = true)
            SearchField(fleet, true)
        }
        WorkspaceList(fleet, size, Modifier.weight(1f))
        if (compact) Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            ColumnAction(S.Devices, t(R.string.computers), Modifier.weight(1f).testTag("computers")) { fleet.open(Panel.Computers) }
            Round(S.Gear, t(R.string.settings), Modifier.testTag("settings"), tint = ink.muted) { fleet.open(Panel.Settings) }
        } else Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            SearchField(fleet, false, Modifier.weight(1f))
            NewAction(fleet, compact = false)
        }
    }
}

@Composable
private fun WorkspaceList(fleet: Fleet, size: ListSize, modifier: Modifier) {
    val query = fleet.search.trim()
    LazyColumn(modifier.fillMaxWidth().testTag("workspace-list"), contentPadding = PaddingValues(bottom = 12.dp)) {
        var any = false
        for (host in fleet.saved) {
            val all = query.isEmpty() || host.profile.name.contains(query, true)
            val rows = if (host.profile.isBridge) host.entries(host.projects.search(if (all) "" else query)) else emptyList()
            if (rows.isEmpty() && !all) continue
            any = true
            item("header/" + host.id) { ComputerHeading(fleet, host, size) }
            if (!host.profile.isBridge) item(host.id) {
                val row = WorkspaceInfo("", host.profile.name, "", host.profile.name, "", "", host.sidebar.ordered)
                WorkspaceRow(fleet, host, Entry(row, 0, false), size)
            } else {
                if (host.interactive && host.projects.failure != null) item("problem/" + host.id) {
                    val scope = rememberCoroutineScope()
                    ErrorNote(host.projects.detail ?: host.projects.failure?.let { t(it) }) {
                        scope.launch { host.projects.refresh(explicit = true) }
                    }
                }
                if (rows.isEmpty() && host.projects.available) item("empty/" + host.id) {
                    TextButton({ fleet.open(AddProject(host)) }, Modifier.padding(horizontal = 10.dp).testTag("open-folder")) {
                        Text(t(R.string.space_empty))
                    }
                }
                val pending = fleet.starts.filter { it.host === host && !it.listed(host.projects.listing) }
                val last = rows.indices.associateBy { rows[it].workspace.root }
                rows.forEachIndexed { index, entry ->
                    item(host.id + "/" + entry.workspace.id.ifBlank { entry.workspace.folder }) { WorkspaceRow(fleet, host, entry, size) }
                    // A workspace on its way stands last of its project.
                    if (last[entry.workspace.root] == index) for (start in pending.filter { it.order.source.root == entry.workspace.root }) {
                        item("start/" + start.id) { StartRow(fleet, start, entry.hue, size) }
                    }
                }
                for (start in pending.filter { started -> rows.none { it.workspace.root == started.order.source.root } }) {
                    item("start/" + start.id) { StartRow(fleet, start, host.hueOf(start.order.source.root), size) }
                }
            }
        }
        if (!any) item("none") { CopyText(t(R.string.no_results), Modifier.padding(20.dp)) }
    }
}

@Composable
internal fun Round(sign: S, label: String, modifier: Modifier = Modifier, tint: Color = ink.text, onClick: () -> Unit) {
    Box(modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick)
        .semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Sign(sign, tint = tint, size = 22.dp)
    }
}

@Composable
private fun ColumnAction(sign: S, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Row(modifier.fillMaxWidth().padding(horizontal = 6.dp).heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
        .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Sign(sign, tint = ink.muted, size = 18.dp)
        Text(label, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun NewAction(fleet: Fleet, compact: Boolean) {
    var menu by remember { mutableStateOf(false) }
    val label = t(R.string.new_session)
    val newWorkspace = t(R.string.new_space)
    val openFolder = t(R.string.open_folder_here)
    fun addFolder() {
        val host = fleet.selected?.takeIf { it.profile.isBridge && it.projects.available }
            ?: fleet.saved.firstOrNull { it.profile.isBridge && it.projects.available }
        fleet.open(if (host != null) AddProject(host) else Panel.Computers)
    }
    val actions = listOf(
        CustomAccessibilityAction(newWorkspace) { fleet.newWorkspace(); true },
        CustomAccessibilityAction(openFolder) { addFolder(); true },
    )
    Box {
        if (compact) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp).heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
                .combinedClickable(role = Role.Button, onClickLabel = label, onClick = { fleet.newSession() }, onLongClick = { menu = true })
                .semantics { contentDescription = label; customActions = actions }
                .testTag("new-session").padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Sign(S.Plus, tint = ink.muted, size = 18.dp)
                Text(label, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        } else {
            Box(Modifier.size(48.dp).shadow(if (ink.dark) 0.dp else 6.dp, CircleShape).clip(CircleShape).background(ink.text)
                .combinedClickable(role = Role.Button, onClickLabel = label, onClick = { fleet.newSession() }, onLongClick = { menu = true })
                .semantics { contentDescription = label; customActions = actions }
                .testTag("new-session"), contentAlignment = Alignment.Center) {
                Sign(S.Plus, tint = ink.base, size = 22.dp)
            }
        }
        DropdownMenu(menu, { menu = false }) {
            MenuChoice(R.string.new_space_menu, "new-workspace-menu") { menu = false; fleet.newWorkspace() }
            MenuChoice(R.string.open_folder_here, "open-folder-menu") { menu = false; addFolder() }
        }
    }
}

@Composable
private fun SearchField(fleet: Fleet, compact: Boolean, modifier: Modifier = Modifier) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(fleet.searchFocus) {
        if (fleet.searchFocus) { focus.requestFocus(); fleet.searchFocus = false }
    }
    val height = if (compact) 40.dp else 48.dp
    val label = t(R.string.search)
    val textSize = if (compact) 15.sp else 17.sp
    BasicTextField(fleet.search, { fleet.search = it }, modifier.then(if (compact) Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp) else Modifier)
        .heightIn(min = height).testTag("workspace-search").focusRequester(focus)
        .background(ink.text.copy(alpha = if (ink.dark) .12f else .07f), CircleShape)
        .semantics { contentDescription = label }, singleLine = true,
        textStyle = TextStyle(color = ink.text, fontSize = textSize), cursorBrush = SolidColor(ink.tint)) { input ->
        Row(Modifier.padding(start = 16.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Sign(S.Search, tint = ink.muted, size = if (compact) 17.dp else 20.dp)
            Box(Modifier.weight(1f).padding(start = 9.dp)) {
                if (fleet.search.isEmpty()) Text(label, color = ink.muted, fontSize = textSize, maxLines = 1)
                input()
            }
            if (fleet.search.isNotEmpty()) Tool(G.X, t(R.string.clear), color = ink.muted) { fleet.search = "" }
        }
    }
}

@Composable
private fun ComputerHeading(fleet: Fleet, host: Computer, size: ListSize) {
    var menu by remember { mutableStateOf(false) }
    val allow = localNetwork()
    fun connect() {
        if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
    }
    val compact = size === columnList
    Box(Modifier.padding(top = 10.dp)) {
        Row(Modifier.fillMaxWidth().combinedClickable(onClick = { menu = true }, onLongClick = { menu = true })
            .heightIn(min = 34.dp).padding(start = 20.dp, end = if (host.interactive || host.connecting) 20.dp else 8.dp)
            .testTag("computer-" + host.id),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(host.profile.name, Modifier.widthIn(max = 220.dp).semantics { heading() }, fontWeight = FontWeight.SemiBold,
                fontSize = if (compact) 13.sp else 14.sp, color = ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            when {
                host.interactive -> {
                    val online = t(R.string.online)
                    Box(Modifier.size(7.dp).background(ink.good, CircleShape).semantics { contentDescription = online })
                    Spacer(Modifier.weight(1f))
                }
                host.connecting -> {
                    CircularProgressIndicator(Modifier.size(13.dp), strokeWidth = 1.5.dp, color = ink.muted)
                    Spacer(Modifier.weight(1f))
                }
                else -> {
                    Text(t(R.string.space_offline), color = ink.quiet, fontSize = 14.sp, maxLines = 1)
                    Spacer(Modifier.weight(1f))
                    TextButton(::connect, Modifier.testTag("connect-" + host.id)) { Text(t(R.string.connect)) }
                }
            }
        }
        DropdownMenu(menu, { menu = false }) {
            if (host.profile.isBridge && host.projects.available) {
                MenuChoice(R.string.new_session) { menu = false; fleet.newSession(host) }
                MenuChoice(R.string.new_space_menu) { menu = false; fleet.newWorkspace(host) }
                MenuChoice(R.string.open_folder_here) { menu = false; fleet.open(AddProject(host)) }
            }
            MenuChoice(if (host.online || host.connecting) R.string.disconnect else R.string.connect) {
                menu = false
                if (host.online || host.connecting) host.disconnect() else connect()
            }
            MenuChoice(R.string.computer_details) { menu = false; fleet.open(Panel.Manage(host)) }
        }
    }
}

@Composable
internal fun MenuChoice(text: Int, tag: String = "", danger: Boolean = false, choose: () -> Unit) {
    DropdownMenuItem(text = { Text(t(text), color = if (danger) ink.danger else ink.text) },
        modifier = if (tag.isBlank()) Modifier else Modifier.testTag(tag), onClick = choose)
}

@Composable
private fun WorkspaceRow(fleet: Fleet, host: Computer, entry: Entry, size: ListSize) {
    val row = entry.workspace
    val live = host.interactive
    val selected = fleet.selected === host && row == host.projects.active
    val speaker = host.speaker(row)
    val signal = speaker?.signal ?: Signal.None
    val line = speaker?.says().orEmpty().ifBlank { abbreviate(row.folder.ifBlank { host.profile.endpoint.account }) }
    var menu by remember { mutableStateOf(false) }
    var rename by remember { mutableStateOf(false) }
    val usable = live && host.projects.available && row.id.isNotEmpty()
    val id = row.id.ifBlank { row.folder }
    val pull = host.ships.pull(row.id)?.number
    val allow = localNetwork()
    val description = listOfNotNull(visibleText(entry.name), visibleText(entry.aside).takeIf { it.isNotEmpty() }, line,
        if (signal != Signal.None) t(signal.label) else null, pull?.let { "#$it" }).joinToString(", ")
    Box(Modifier.padding(horizontal = 8.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = size.row).testTag("workspace-$id")
            .then(if (selected && !ink.dark) Modifier.shadow(2.dp, RoundedCornerShape(size.radius)) else Modifier)
            .clip(RoundedCornerShape(size.radius))
            .background(if (!selected) Color.Transparent else if (ink.dark) ink.layer else Color.White)
            .combinedClickable(onLongClick = { if (live) menu = true }, onClick = {
                if (!live) {
                    if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
                    return@combinedClickable
                }
                val term = fleet.search.trim()
                val hit = host.projects.matchingTabs(row, term).mapNotNull(host.sessions::get).firstOrNull()
                val doc = if (term.isEmpty()) null else hit?.documents?.firstOrNull { it.path.contains(term, true) }
                when {
                    !host.profile.isBridge -> fleet.show(host)
                    term.isNotEmpty() && hit != null -> { fleet.show(host, hit.id); doc?.select() }
                    // An agent that waits: straight to its question.
                    speaker != null && signal == Signal.Waiting -> fleet.show(host, speaker.id)
                    else -> host.projects.activate(fleet, row)
                }
                fleet.search = ""
            }).clearAndSetSemantics {
                contentDescription = description
                role = Role.Button
                this.selected = selected
            }.alpha(if (live) 1f else .55f).padding(horizontal = size.side, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
            Tile(entry.tile, entry.hue, size.tile, raw = true)
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    Text(visibleText(entry.name), Modifier.weight(1f, false), fontWeight = FontWeight.SemiBold, maxLines = 1,
                        fontSize = size.name.sp, lineHeight = (size.name + 5).sp, overflow = TextOverflow.Ellipsis)
                    if (entry.aside.isNotEmpty()) Text(visibleText(entry.aside), Modifier.widthIn(max = 132.dp),
                        fontSize = size.line.sp, color = ink.quiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(line, color = if (signal == Signal.Waiting && live) ink.warning else ink.muted,
                    fontSize = size.line.sp, lineHeight = (size.line + 5).sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (pull != null) Text("#$pull", color = ink.muted, fontSize = size.line.sp, maxLines = 1)
            if (live && speaker != null) SessionMark(speaker)
        }
        DropdownMenu(menu, { menu = false }) {
            if (usable || !host.profile.isBridge) MenuChoice(R.string.new_tab_here, "row-new-tab") {
                menu = false
                if (usable) host.projects.open(fleet, row) else { fleet.show(host); host.openShell() }
            }
            if (usable) {
                MenuChoice(R.string.from_here, "row-from-here") { menu = false; fleet.newWorkspace(host, row) }
                if (host.projects.listing.workspaceTasks) MenuChoice(R.string.rename_space, "row-rename") { menu = false; rename = true }
            }
            val pinned = row.terminals.firstOrNull { it in host.sidebar.pins }
            val pinTarget = pinned ?: host.projects.destination(row)?.id
            if (host.profile.isBridge && pinTarget != null) MenuChoice(if (pinned != null) R.string.unpin else R.string.pin, "row-pin") {
                menu = false
                if (pinTarget in host.sessions) host.perform(Request.pin(pinTarget, pinned == null))
            }
            // The same command: a folder Moonship made goes, any other stays.
            if (usable) MenuChoice(if (row.deletable) R.string.delete_space else R.string.remove_space, "row-delete", danger = true) {
                menu = false
                fleet.open(DeleteWorkspace(host, row))
            }
        }
    }
    for (session in row.terminals.flatMap { host.sidebar.helpers(it) }.distinct().mapNotNull(host.sessions::get)) {
        if (session.signal == Signal.None && session.facts.exitStatus != null) continue
        HelperRow(fleet, host, session, size, live)
    }
    if (rename) {
        var name by remember { mutableStateOf(entry.name) }
        AlertDialog(onDismissRequest = { rename = false }, title = { Text(t(if (entry.isSession) R.string.rename_session_title else R.string.rename_title)) },
            text = { Field(name, t(R.string.space_name), Modifier.testTag("rename-field"), focus = true) { name = it } },
            confirmButton = { TextButton({
                host.projects.rename(fleet, row, name.trim())
                rename = false
            }, Modifier.testTag("rename-save"), enabled = usable && name.isNotBlank() && name.trim().toByteArray().size <= 512) {
                Text(t(R.string.save))
            } },
            dismissButton = { TextButton({ rename = false }) { Text(t(R.string.cancel)) } })
    }
}

/** A Helper an agent opened hangs under its opener in a slim row. */
@Composable
private fun HelperRow(fleet: Fleet, host: Computer, session: Session, size: ListSize, live: Boolean) {
    val name = session.latestTurn?.agent?.agentTitle() ?: AgentProgram.told(session.facts.app, "")?.label
        ?: session.facts.app.ifBlank { session.tabTitle }
    val line = session.says().takeIf { it != name }.orEmpty()
    Row(Modifier.fillMaxWidth().padding(start = if (size === phoneList) 38.dp else 32.dp, end = 8.dp + size.side)
        .heightIn(min = size.helper).clickable(live) { fleet.show(host, session.id) }.testTag("helper-${session.id}")
        .alpha(if (live) 1f else .55f),
        verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(1.5.dp).height(size.helper).background(ink.hairline))
        Spacer(Modifier.width(22.dp))
        Sign(S.Star, tint = ink.muted, size = 13.dp)
        Spacer(Modifier.width(9.dp))
        Text(visibleText(name), fontSize = (size.line).sp, maxLines = 1, fontWeight = FontWeight.Medium, color = ink.text)
        Spacer(Modifier.width(9.dp))
        Text(line, Modifier.weight(1f), color = ink.muted, fontSize = size.line.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        // The mark stands on the same line as the rows' marks above it.
        if (live && session.signal != Signal.None) Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
            SessionMark(session, 16.dp)
        }
    }
}

/** A workspace on its way: "Starting…" with a turning ring, or why it was
 * not made. A tap on a failed one opens the sheet again as it was. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun StartRow(fleet: Fleet, start: Starting, hue: Int, size: ListSize) {
    val failed = (start.state as? Starting.State.Failed)?.reason
    var menu by remember { mutableStateOf(false) }
    val swipe = rememberSwipeToDismissBoxState()
    LaunchedEffect(swipe.currentValue) {
        if (swipe.currentValue != SwipeToDismissBoxValue.Settled && failed != null) fleet.starts.remove(start)
    }
    SwipeToDismissBox(swipe, backgroundContent = {}, enableDismissFromStartToEnd = failed != null,
        enableDismissFromEndToStart = failed != null, modifier = Modifier.padding(horizontal = 8.dp)) {
        Box {
            Row(Modifier.fillMaxWidth().heightIn(min = size.row).clip(RoundedCornerShape(size.radius))
                .combinedClickable(onLongClick = { if (failed != null) menu = true }, onClick = { if (failed != null) fleet.again(start) })
                .testTag("start-row").padding(horizontal = size.side, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
                Tile(start.order.source.project, hue, size.tile)
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                        Text(visibleText(start.name), Modifier.weight(1f, false), fontWeight = FontWeight.SemiBold, maxLines = 1,
                            fontSize = size.name.sp, overflow = TextOverflow.Ellipsis)
                        Text(visibleText(start.order.source.project), fontSize = size.line.sp, color = ink.quiet, maxLines = 1)
                    }
                    Text(failed ?: t(R.string.start_starting), color = if (failed != null) ink.danger else ink.muted,
                        fontSize = size.line.sp, lineHeight = (size.line + 5).sp, maxLines = if (failed != null) 2 else 1,
                        overflow = TextOverflow.Ellipsis)
                }
                if (failed != null) Sign(S.Failed, tint = ink.danger, size = 20.dp) else WorkSign(size = 20.dp)
            }
            DropdownMenu(menu, { menu = false }) {
                MenuChoice(R.string.start_again) { menu = false; fleet.again(start) }
                MenuChoice(R.string.start_dismiss, "start-dismiss") { menu = false; fleet.starts.remove(start) }
            }
        }
    }
}
