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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What a row says of its agents, in the desktop's order: the one that asks
 * most speaks for the workspace. */
internal enum class Signal(val label: Int) {
    None(0),
    /** Its conversation waits for its plan, which goes on by itself or could once the person sets it to (0.29). */
    Plan(R.string.space_plan),
    Done(R.string.space_done), Working(R.string.space_working),
    /** Its conversation waits for its plan, and nothing goes on without the person (0.29). */
    PlanNeedsYou(R.string.space_plan_needs),
    Waiting(R.string.space_waiting), Failed(R.string.space_failed),
}

/** What its computer told of its conversation waiting for its plan (0.29): only while its program runs with the Status
 * `error`, which a computer or a phone of before shows as the failure. */
internal val Session.plan: PlanStop?
    get() = host.sidebar.list?.plans?.get(id)?.takeIf { facts.status == "error" && facts.exitStatus == null && !ended }

/** What the list, the tabs and a pane's title show of its facts: a Status of `error` waits as it was before for the Sidebar
 * answer that may name its plan's stop ([StatusHold]). */
internal val Session.shownFacts: Facts get() = host.hold.shown(facts, android.os.SystemClock.elapsedRealtime())

internal val Session.signal: Signal
    get() {
        val told = facts
        val shown = host.hold.shown(told, android.os.SystemClock.elapsedRealtime())
        // While it waits, no failure of its turn is told either.
        val turn = latestTurn?.takeUnless { shown !== told && it.state == Turn.State.Failed }
        return signal(shown, turn, id in host.sidebar.unseen, ended, plan, System.currentTimeMillis() / 1000)
    }

/** A wait status as a shell says it: the exit code, or 128 and the signal. */
internal val Facts.exitCode: Int?
    get() = exitStatus?.let { if (it and 0x7f == 0) (it shr 8) and 0xff else 128 + (it and 0x7f) }

internal val shells = setOf("sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "pwsh")

/** A folder as its owner reads it: the home folder as `~`. The phone is not
 * told the computer's home, so the usual places stand for it. */
internal fun abbreviate(path: String): String {
    val home = Regex("^(/Users/[^/]+|/home/[^/]+|/root)(?=/|$)").find(path)?.value ?: return path
    val tail = path.removePrefix(home)
    return if (tail.isEmpty()) "~" else "~$tail"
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

/** A workspace's title outside the list: its project for the project's own
 * folder, else its own name. */
internal val WorkspaceInfo.displayName get() =
    if (folder == root && !shared && (name == branch || name == project || branch.isEmpty())) project else name

/** A colour for each project that stays with its name, the next free one where two would look the same. */
internal fun hues(all: List<WorkspaceInfo>): Map<String, Int> {
    val taken = mutableListOf<Int>()
    val roots = linkedMapOf<String, String>()
    for (row in all) roots.getOrPut(row.root) { row.project }
    val chosen = all.mapNotNull { row -> row.color?.let { row.root to it } }.toMap()
    // As the window: each project's own by its name, the next free where two would look the same; the colour a project chose
    // (0.29) in its place.
    return roots.mapValues { (root, project) ->
        val first = ((fnv(project) shr 8) % 8u).toInt()
        val own = (0 until 8).map { (first + it) % 8 }.minBy { hue -> taken.count { it == hue } }.also(taken::add)
        chosen[root] ?: own
    }
}

/** The mark a project chose for its tile (0.29), "" where it goes by its name's letters. */
internal fun marks(all: List<WorkspaceInfo>): Map<String, String> =
    all.filter { it.mark.isNotEmpty() }.associate { it.root to it.mark }

internal fun fnv(text: String): UInt = text.encodeToByteArray().fold(2166136261u) { hash, byte ->
    (hash xor byte.toUByte().toUInt()) * 16777619u
}

/** The window's eight (`Theme::hue`): its letters in the dark, in the light, and the colour under them. */
private val hueColors = listOf(
    Triple(0xFF91B2FF, 0xFF2452D6, 0xFF4F7DFF), Triple(0xFFFFB86B, 0xFF9D5600, 0xFFFF9F0A),
    Triple(0xFFD7A6FF, 0xFF764BB8, 0xFFBF5AF2), Triple(0xFF8FE0FF, 0xFF0B6F96, 0xFF4CBEF0),
    Triple(0xFFFF9D95, 0xFFB4342B, 0xFFFF453A), Triple(0xFF8BE3A4, 0xFF1C7539, 0xFF30D158),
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
internal fun Tile(project: String, hue: Int, size: Dp = 38.dp, mark: String = "") {
    val (dark, light, base) = hueColors[hue % hueColors.size]
    val text = Color(if (ink.dark) dark else light)
    val fill = Color(base).copy(alpha = if (ink.dark) 0x2b / 255f else 0x22 / 255f)
    // The tile keeps its size at any size of text, and so do its letters: the name beside it says them.
    val small = (size.value * 0.4f / LocalDensity.current.fontScale).sp
    Box(Modifier.size(size).background(fill, RoundedCornerShape(size * 0.29f)).clearAndSetSemantics {},
        contentAlignment = Alignment.Center) {
        Text(mark.ifEmpty { letters(project) }, color = text, maxLines = 1, fontSize = small, lineHeight = small,
            fontWeight = FontWeight.SemiBold, letterSpacing = (-.3).sp)
    }
}

@Composable
internal fun SessionMark(session: Session, size: Dp = 20.dp, quiet: Boolean = false) = SignalMark(session.signal, size, quiet)

/** The sign of what an agent is doing, as the app has it everywhere. */
@Composable
internal fun SignalMark(signal: Signal, size: Dp = 20.dp, quiet: Boolean = false) {
    val description = if (signal == Signal.None) null else t(signal.label)
    val mark = Modifier.semantics { if (description != null) contentDescription = description }
    when (signal) {
        // A plan's stop is no failure: the clock, in the warning's ink, as the window marks it.
        Signal.Plan, Signal.PlanNeedsYou -> Glyph(G.Clock3, mark, ink.warning, size)
        Signal.Failed -> Sign(S.Failed, mark, ink.danger, size)
        Signal.Working -> WorkSign(mark, size)
        Signal.Waiting -> AskSign(mark, size)
        Signal.Done -> Sign(S.Check, mark, ink.good, size)
        Signal.None -> if (quiet) Spacer(Modifier.size(size))
    }
}

/** An agent's mark, its maker's in one ink; any other program has the app's spark. */
@Composable
internal fun MakerMark(maker: AgentProgram?, size: Dp, tint: Color) {
    val drawable = when (maker) {
        AgentProgram.Claude -> R.drawable.agent_claude
        AgentProgram.Codex -> R.drawable.agent_codex
        AgentProgram.OpenCode -> R.drawable.agent_opencode
        AgentProgram.Pi -> R.drawable.agent_pi
        AgentProgram.Antigravity -> R.drawable.agent_antigravity
        null -> null
    }
    if (drawable == null) Sign(S.Star, tint = tint, size = size)
    else Icon(painterResource(drawable), null, Modifier.size(size), tint = tint)
}

/** Sizes of the list: the phone's own page, or the column beside the work. Every row has a column of signs 30 wide, then 12,
 * then its words. */
internal class ListSize(
    val heading: Dp, val tile: Dp, val title: Int, val branch: Int,
    /** An agent's or a task's row with two lines, and with one. */
    val two: Dp, val one: Dp, val mark: Dp, val name: Int, val line: Int, val age: Int, val sign: Dp,
    val helper: Dp, val helperMark: Dp, val helperText: Int, val helperSign: Dp,
    /** One step further in, and the room between two projects. */
    val step: Dp, val gap: Dp, val radius: Dp,
)
// Two lines as dense as a mail app's; gaps on the 4-point scale.
private val phoneList = ListSize(40.dp, 26.dp, 17, 14, 52.dp, 44.dp, 20.dp, 16, 14, 13, 20.dp, 36.dp, 14.dp, 14, 16.dp, 28.dp, 8.dp, 18.dp)
private val columnList = ListSize(36.dp, 22.dp, 15, 13, 48.dp, 36.dp, 17.dp, 15, 13, 12, 18.dp, 32.dp, 13.dp, 13, 15.dp, 24.dp, 4.dp, 12.dp)

@Composable
internal fun Home(fleet: Fleet, compact: Boolean = false) {
    if (fleet.saved.isEmpty()) {
        Welcome(fleet)
        return
    }
    val size = if (compact) columnList else phoneList
    Column(Modifier.fillMaxSize().testTag("home")) {
        if (!compact) {
            // No large title: the rows have the height. The page's name and its buttons share one line.
            // Issues and Scheduled Tasks beside Computers and Settings, in the window's order, where a computer of 0.29 is
            // connected; where the line is narrow then, the page's name gives way to them and stays its heading for TalkBack.
            val pages = fleet.saved.any { it.board.able }
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth()) {
                val title = t(R.string.workspaces)
                val roomy = !pages || maxWidth >= 400.dp
                Row(Modifier.fillMaxWidth().height(52.dp).padding(start = if (roomy) 20.dp else 8.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (roomy) Text(title, Modifier.weight(1f).semantics { heading() }, fontSize = 17.sp,
                        fontWeight = FontWeight.SemiBold, lineHeight = 22.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    else Spacer(Modifier.weight(1f).semantics { heading(); contentDescription = title })
                    ListFilter(fleet)
                    Bell(fleet)
                    Row(Modifier.clip(CircleShape).background(ink.text.copy(alpha = .09f))) {
                        Round(S.Devices, t(R.string.computers), Modifier.testTag("computers")) { fleet.open(Panel.Computers) }
                        if (pages) {
                            Round(S.Issue, t(R.string.issues_title), Modifier.testTag("issues")) { fleet.open(IssuesPage(fleet)) }
                            Round(S.Clock, t(R.string.tasks_title), Modifier.testTag("tasks")) { fleet.open(TasksPage(fleet)) }
                        }
                        Round(S.Gear, t(R.string.settings), Modifier.testTag("settings")) { fleet.open(Panel.Settings) }
                    }
                }
            }
        } else {
            ColumnAction(S.Plus, t(R.string.new_space), Modifier.testTag("new-workspace")) { fleet.newWorkspace() }
            SearchField(fleet, true)
        }
        WorkspaceList(fleet, size, compact, Modifier.weight(1f))
        ListFootLine()
        if (compact) Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            ColumnAction(S.Devices, t(R.string.computers), Modifier.weight(1f).testTag("computers")) { fleet.open(Panel.Computers) }
            ListFilter(fleet)
            if (fleet.saved.any { it.board.able }) {
                Round(S.Issue, t(R.string.issues_title), Modifier.testTag("issues"), tint = ink.muted) { fleet.open(IssuesPage(fleet)) }
                Round(S.Clock, t(R.string.tasks_title), Modifier.testTag("tasks"), tint = ink.muted) { fleet.open(TasksPage(fleet)) }
            }
            Bell(fleet)
            Round(S.Gear, t(R.string.settings), Modifier.testTag("settings"), tint = ink.muted) { fleet.open(Panel.Settings) }
        } else Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            SearchField(fleet, false, Modifier.weight(1f))
            val label = t(R.string.new_space)
            Box(Modifier.size(48.dp).shadow(if (ink.dark) 0.dp else 6.dp, CircleShape).clip(CircleShape).background(ink.text)
                .clickable(role = Role.Button, onClickLabel = label) { fleet.newWorkspace() }
                .semantics { contentDescription = label }.testTag("new-workspace"), contentAlignment = Alignment.Center) {
                Sign(S.Plus, tint = ink.base, size = 22.dp)
            }
        }
    }
    SnoozeSheet()
}

@Composable
private fun WorkspaceList(fleet: Fleet, size: ListSize, compact: Boolean, modifier: Modifier) {
    val query = fleet.search.trim()
    // The conversations a search finds are read once, and again when it is used anew after a minute or a computer is back.
    val askable = fleet.saved.filter { it.conversations.able }.map { it.connectionId }
    LaunchedEffect(query.isNotEmpty(), askable) {
        if (query.isNotEmpty()) for (host in fleet.saved) if (host.conversations.able) host.conversations.freshen()
    }
    // What each connected computer's plans have left: when the list comes on screen, when the app comes to the front, when a
    // computer connects, and every five minutes while it is seen; never behind, never for a computer that is not connected.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val plannable = fleet.saved.filter { it.interactive && it.agentProfiles != null }.map { it.connectionId }
    LaunchedEffect(plannable) {
        if (plannable.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while (true) {
                kotlinx.coroutines.coroutineScope {
                    for (host in fleet.saved) if (host.interactive && host.agentProfiles != null) launch { host.readPlans() }
                }
                kotlinx.coroutines.delay(300_000)
            }
        }
    }
    // Why a conversation found here did not go on, for as long as the same words are there.
    val refusals = remember { mutableStateMapOf<String, ResumeNote>() }
    LaunchedEffect(query) { refusals.clear() }
    val now = System.currentTimeMillis()
    val clock = minutes()
    val startOfDay = java.util.Calendar.getInstance().apply {
        timeInMillis = now
        set(java.util.Calendar.HOUR_OF_DAY, 0); set(java.util.Calendar.MINUTE, 0); set(java.util.Calendar.SECOND, 0)
    }.timeInMillis / 1000
    // Each workspace's pull request as its watcher saw it: when the list comes on screen and every two minutes while it is seen.
    val boards = fleet.saved.filter { it.board.able }.map { it.connectionId }
    LaunchedEffect(boards) {
        if (boards.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while (true) {
                for (host in fleet.saved) host.board.readPulls(force = true)
                kotlinx.coroutines.delay(120_000)
            }
        }
    }
    val say = engineSays()
    val lists = fleet.saved.map { host ->
        val all = query.isEmpty() || host.profile.name.contains(query, true)
        val tabs = host.sessions.values.filterNot { it.closing }.associate { it.id to it.tab(say) }
        val starts = fleet.starts.filter { it.host === host && !it.listed(host.projects.listing) }
        // While something is typed, nothing is folded.
        val listed = host.listed(tabs, if (query.isEmpty()) host.folded else emptySet(), if (all) "" else query, starts)
        // 0.29's marks: what is archived is out, Done and snoozed rows wait at their project's foot; a search opens them.
        val rows = if (query.isEmpty()) putAway(listed, host.board.marks, now / 1000, prefs.listFilter, prefs.hideDone, prefs.hideEmpty,
            { host.board.open[it] == true }, startOfDay)
            else putAway(listed, host.board.marks, now / 1000, open = { true })
        val talks = if (host.conversations.able) inSearch(host.conversations.rows.orEmpty(), host.projects.listing, query) else emptyList()
        Listed(host, all, rows, talks)
    }
    LazyColumn(modifier.fillMaxWidth().testTag("workspace-list"), contentPadding = PaddingValues(bottom = 12.dp)) {
        var any = false
        for ((host, all, rows, talks) in lists) {
            if (rows.isEmpty() && !all && talks.isEmpty()) continue
            any = true
            item("header/" + host.id) { ComputerHeading(fleet, host, size) }
            if (host.profile.isBridge && host.interactive && host.projects.failure != null) item("problem/" + host.id) {
                val scope = rememberCoroutineScope()
                ErrorNote(host.projects.detail ?: host.projects.failure?.let { t(it) }) {
                    scope.launch { host.projects.refresh(explicit = true) }
                }
            }
            if (host.profile.isBridge && rows.isEmpty() && talks.isEmpty() && host.projects.available) item("empty/" + host.id) {
                Column {
                    TextButton({ fleet.open(AddProject(host)) }, Modifier.padding(horizontal = 10.dp).testTag("open-folder")) {
                        Text(t(R.string.space_empty))
                    }
                    // Whoever closed everything yesterday starts here.
                    if (host.conversations.able) TextButton({ fleet.resume(host) }, Modifier.padding(horizontal = 10.dp).testTag("resume-empty")) {
                        Text(t(R.string.resume_menu))
                    }
                }
            }
            rows.forEachIndexed { at, row ->
                item(host.id + "/" + row.key) {
                    val lit = compact && lit(fleet, host, row)
                    when (row) {
                        is ProjectRow -> Heading(fleet, host, row, size, at == 0, lit, query.isNotEmpty())
                        is TaskRow -> TaskLine(fleet, host, row, size, lit, clock)
                        is AgentRow -> AgentLine(fleet, host, row, size, lit, clock)
                        is HelperRow -> HelperLine(fleet, host, row, size, lit)
                        is StartRow -> StartLine(fleet, row.start, size)
                        is AwayRow -> AwayLine(host, row, size)
                    }
                }
            }
            if (talks.isNotEmpty()) {
                item("talks/" + host.id) { Section(t(R.string.resume_found), Modifier.padding(start = 14.dp, top = 6.dp)) }
                refusals[host.id]?.let { note ->
                    item("talks-note/" + host.id) { Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) { ErrorNote(note.words()) } }
                }
                val belongs = Belongs.of(host.projects.listing, null)
                for (talk in talks) item("talk/" + host.id + "/" + talk.agent + "/" + talk.id) {
                    Box(Modifier.padding(horizontal = 8.dp)) {
                        ConversationRow(fleet, host, talk, talk.program.label + " · " + visibleText(belongs.project(talk.folder)), now) {
                            refusals[host.id] = it
                        }
                    }
                }
            }
        }
        if (!any) item("none") { CopyText(t(R.string.no_results), Modifier.padding(20.dp)) }
    }
}

/** One computer in the list: whether all of it is shown, its rows, and the conversations a search found there. */
private data class Listed(val host: Computer, val all: Boolean, val rows: List<Row>, val talks: List<Conversation>)

/** A computer without projects is one of its own, with all its Terminals. */
private val Computer.alone get() = WorkspaceInfo("", profile.name, "", profile.name, "", "", sidebar.ordered)

private fun Computer.listed(tabs: Map<Int, Tab>, folded: Set<String>, query: String, starts: List<Starting>): List<Row> {
    val workspaces = if (profile.isBridge) projects.listing.workspaces else listOf(alone)
    val last = buildMap { for (ws in workspaces) projects.destination(ws)?.let { put(ws.id, it.id) } }
    val rows = listRows(workspaces, sidebar, tabs, folded, query, selected, last, starts,
        titles = profileTitles(sidebar.profiles, projects.listing.profiles)) { ws ->
        ws.terminals.any { id -> sessions[id]?.documents?.any { it.path.contains(query, true) } == true }
    }
    // Its heading stays while nothing is open there.
    return if (profile.isBridge || rows.isNotEmpty() || query.isNotEmpty()) rows else listOf(ProjectRow("p/", Entry(alone, 0, true), false, null))
}

/** What a Terminal is as the list tells it: what its computer told and what this phone read of its conversation, in this
 * phone's words. */
private fun Session.tab(say: (String) -> String): Tab {
    val turn = latestTurn
    val facts = shownFacts
    val text = turn?.let { it.question.takeIf { _ -> it.waiting }.orEmpty().ifBlank { it.answer.ifBlank { it.question } } }
        .orEmpty().ifBlank { facts.message }
    val line = text.summaryLine()
    // A chat asks in the engine's own words.
    val said = visibleText(if (id in host.sidebar.chats) say(line) else line)
    return Tab(facts, signal, visibleText(tabTitle), said, facts.exitStatus != null || ended, id in host.sidebar.unseen, plan)
}

/** The engine's fixed words as this phone says them. */
@Composable
private fun engineSays(): (String) -> String {
    val language = LocalConfiguration.current.locales[0].language
    val context = LocalContext.current
    return remember(language, context) {
        { text -> if (language != "tr" || text.isEmpty()) text else EngineWords.of(context, language)?.say(text) ?: text }
    }
}

/** This phone's clock, going on once a minute while the list is seen, and not at all while it is not. */
@Composable
private fun minutes(): Long {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                now = System.currentTimeMillis()
                delay(60_000 - now % 60_000)
            }
        }
    }
    return now
}

/** Since when, short: "now", "4m", "2h". */
@Composable
private fun short(since: Long?, clock: Long): String {
    since ?: return ""
    val (unit, count) = ago(clock, since * 1000)
    return if (unit == Ago.Now) t(unit.words) else t(unit.words, count)
}

/** Since when, as TalkBack reads it: "4 minutes". */
@Composable
private fun spoken(since: Long?, clock: Long): String? {
    since ?: return null
    val (unit, count) = ago(clock, since * 1000)
    val n = count.toInt()
    return when (unit) {
        Ago.Now -> t(R.string.ago_now)
        Ago.Minutes -> pluralStringResource(R.plurals.list_minutes, n, n)
        Ago.Hours -> pluralStringResource(R.plurals.list_hours, n, n)
        Ago.Days -> pluralStringResource(R.plurals.list_days, n, n)
        Ago.Weeks -> pluralStringResource(R.plurals.list_weeks, n, n)
        Ago.Years -> pluralStringResource(R.plurals.list_years, n, n)
    }
}

@Composable
private fun Said.words(clock: Long) = when {
    plan != null -> planWords(plan, clock)
    word != 0 -> t(word)
    stopped -> said(text)
    else -> text
}

/** A row read as one: its name, its agent, how it goes, what it says, since when. */
@Composable
private fun told(name: String, maker: String?, signal: Signal, line: String, since: Long?, clock: Long) = listOfNotNull(
    name, maker?.takeIf { it != name }, signal.takeIf { it != Signal.None }?.let { t(it.label) },
    line.takeIf { it.isNotEmpty() && it != maker }, spoken(since, clock),
).joinToString(", ")

/** Whether a row is of what is open beside the list: an agent's or a Helper's row stands for itself, its workspace's for any
 * other Terminal there, a folded project's for all in it (the window's `in_front`). */
private fun lit(fleet: Fleet, host: Computer, row: Row): Boolean {
    if (fleet.selected !== host) return false
    val focus = host.selected ?: return false
    val shown = if (host.profile.isBridge) host.projects.active else host.alone
    fun of(ws: WorkspaceInfo) = shown != null && shown.id == ws.id && shown.folder == ws.folder
    return when (row) {
        is HelperRow -> row.helper.terminal == focus
        is AgentRow -> row.agent.terminal == focus
        is ProjectRow -> if (row.sum != null) shown?.root == row.entry.workspace.root
            else row.entry.own && !row.entry.hasRow(focus) && of(row.entry.workspace)
        is TaskRow -> !row.entry.hasRow(focus) && of(row.entry.workspace)
        is StartRow, is AwayRow -> false
    }
}

/** The soft face of the row that is open beside the list. */
@Composable
private fun Modifier.face(lit: Boolean, radius: Dp): Modifier {
    val shape = RoundedCornerShape(radius)
    return then(if (lit && !ink.dark) Modifier.shadow(2.dp, shape) else Modifier).clip(shape)
        .background(if (!lit) Color.Transparent else if (ink.dark) ink.layer else Color.White)
}

/** A row under a project's heading: its sign in the column of signs, then its words; what its long press offers is in its
 * menu and among its actions. */
@Composable
private fun Line(
    size: ListSize, depth: Int, height: Dp, lit: Boolean, live: Boolean, tag: String, description: String, offers: List<Offer>,
    press: () -> Unit, rule: Boolean = false, swipe: ListSwipe? = null, sign: @Composable () -> Unit, words: @Composable RowScope.() -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    val labels = offers.map { t(it.text) }
    val hairline = ink.hairline
    Swiped(swipe, size.radius) {
    Box(Modifier.padding(horizontal = 8.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = height).testTag(tag).face(lit, size.radius)
            // A Helper hangs from the column of the agent that opened it.
            .then(if (!rule) Modifier else Modifier.drawBehind {
                val x = (12.dp + size.step * (depth - 1) + 15.dp).toPx()
                drawLine(hairline, Offset(x, 0f), Offset(x, this.size.height), 1.5.dp.toPx())
            })
            .combinedClickable(onLongClick = if (offers.isEmpty()) null else ({ menu = true }), onClick = press)
            .clearAndSetSemantics {
                contentDescription = description
                role = Role.Button
                selected = lit
                customActions = offers.mapIndexed { at, offer -> CustomAccessibilityAction(labels[at]) { offer.run(); true } }
            }
            .alpha(if (live) 1f else .55f).padding(start = 12.dp + size.step * depth, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) { sign() }
            Spacer(Modifier.width(12.dp))
            words()
        }
        Menu(menu, { menu = false }) { Offers(offers) { menu = false } }
    }
    }
}

/** A row that a swipe puts away (0.29): toward the end Done, toward the start Snooze; the row comes back to rest either way,
 * and a swipe never deletes. Without [swipe] the row is as it was. */
@Composable
private fun Swiped(swipe: ListSwipe?, radius: Dp, row: @Composable () -> Unit) {
    if (swipe == null) return row()
    val state = rememberSwipeToDismissBoxState()
    LaunchedEffect(state.currentValue) {
        when (state.currentValue) {
            SwipeToDismissBoxValue.StartToEnd -> swipe.done()
            SwipeToDismissBoxValue.EndToStart -> swipe.snooze()
            SwipeToDismissBoxValue.Settled -> return@LaunchedEffect
        }
        state.reset()
    }
    SwipeToDismissBox(state, backgroundContent = {
        val toEnd = state.dismissDirection == SwipeToDismissBoxValue.StartToEnd
        val toStart = state.dismissDirection == SwipeToDismissBoxValue.EndToStart
        if (toEnd || toStart) Row(Modifier.fillMaxSize().padding(horizontal = 8.dp).clip(RoundedCornerShape(radius))
            .background(if (toEnd) ink.good.copy(alpha = .22f) else ink.tint.copy(alpha = .20f)).padding(horizontal = 20.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = if (toEnd) Arrangement.Start else Arrangement.End) {
            Glyph(if (toEnd) G.Check else G.Clock3, tint = if (toEnd) ink.good else ink.tint, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text(t(if (toEnd) R.string.list_done else R.string.list_snooze), color = if (toEnd) ink.good else ink.tint, fontSize = 15.sp,
                fontWeight = FontWeight.Medium)
        }
    }) { Box(Modifier.background(ink.base)) { row() } }
}

/** A name, and at the row's end how it goes; under it what it says, and at its end since when. One at rest steps back behind
 * those with news. */
@Composable
private fun RowScope.Words(name: String, shared: Int, apart: Boolean, signal: Signal, line: String, age: String, two: Boolean, size: ListSize,
    stopped: Boolean = false) {
    val rests = signal == Signal.None
    Column(Modifier.weight(1f)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            // A copy of its own, beside those in the project's folder: its sign right after what is seen of its name.
            val seen = remember { IntArray(1) }
            Layout({
                Name(name, shared, Modifier, size.name, FontWeight.Medium, if (rests) ink.muted else ink.text) {
                    seen[0] = kotlin.math.ceil(it.getLineRight(0) - it.getLineLeft(0)).toInt()
                }
                if (apart) Sign(S.Branch, tint = ink.quiet, size = 12.dp)
            }, Modifier.weight(1f)) { parts, space ->
                val gap = 6.dp.roundToPx()
                val sign = parts.getOrNull(1)?.measure(Constraints())
                val called = parts[0].measure(space.copy(minWidth = 0,
                    maxWidth = (space.maxWidth - (sign?.width?.plus(gap) ?: 0)).coerceAtLeast(0)))
                val height = maxOf(called.height, sign?.height ?: 0, space.minHeight)
                layout(space.maxWidth, height) {
                    called.placeRelative(0, (height - called.height) / 2)
                    sign?.placeRelative(minOf(called.width, seen[0]) + gap, (height - sign.height) / 2)
                }
            }
            if (!rests) Box(Modifier.padding(start = 8.dp)) { SignalMark(signal, size.sign) }
        }
        if (two) Row(verticalAlignment = Alignment.CenterVertically) {
            // Stopped with Ctrl-Z is more than at rest, and no failure, as the window's list has it.
            Text(line, Modifier.weight(1f), color = if (stopped && rests) ink.muted else lineInk(signal), fontSize = size.line.sp, lineHeight = (size.line + 5).sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (age.isNotEmpty()) Text(age, Modifier.padding(start = 8.dp), color = ink.quiet, fontSize = size.age.sp, maxLines = 1)
        }
    }
}

@Composable
private fun lineInk(signal: Signal) = when (signal) {
    Signal.Waiting, Signal.PlanNeedsYou -> ink.warning
    Signal.Failed -> ink.danger
    Signal.None -> ink.quiet
    else -> ink.muted
}

/** A name in one line. Where it shares its beginning with another one's under the same project for so long that both would
 * be cut to the same words, it is cut in its middle instead. */
@Composable
private fun Name(text: String, shared: Int, modifier: Modifier, size: Int, weight: FontWeight, color: Color,
    laid: (TextLayoutResult) -> Unit = {}) {
    // The width it was measured at, and how many of its letters fit there.
    var room by remember(text, shared) { mutableStateOf<Pair<Int, Int>?>(null) }
    val shown = room?.let { middleCut(text, shared, it.second) } ?: text
    Text(shown, modifier, color = color, fontSize = size.sp, lineHeight = (size + 5).sp, fontWeight = weight, maxLines = 1,
        overflow = TextOverflow.Ellipsis, onTextLayout = { layout ->
            laid(layout)
            val width = layout.layoutInput.constraints.maxWidth
            val known = room
            when {
                shared == 0 -> {}
                known != null && known.first != width -> room = null
                // As many of its letters as fit, by what one of them takes, as the window counts them.
                known == null && layout.hasVisualOverflow ->
                    room = width to (0.96f * width * text.length / layout.multiParagraph.intrinsics.maxIntrinsicWidth).toInt()
                // Its letters are not all as wide as the one it was counted by: one fewer, until the cut one fits.
                known != null && shown != text && layout.hasVisualOverflow && known.second > 1 -> room = width to known.second - 1
            }
        })
}

/** A project's heading: its tile, its name and its branch; folded, how many agents are under it and what asks most there.
 * The arrow at its end folds it, where something is under it. */
@Composable
private fun Heading(fleet: Fleet, host: Computer, row: ProjectRow, size: ListSize, first: Boolean, lit: Boolean, searching: Boolean) {
    val entry = row.entry
    val ws = entry.workspace
    val live = host.interactive
    val sum = row.sum
    val folds = row.folds && !searching
    val allow = localNetwork()
    var menu by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    val fold = { host.fold(ws.root, sum == null) }
    // The project's own folder offers what its row did; a project without it, what may start from it.
    val offers = if (!live) emptyList() else buildList {
        if (entry.own || !host.profile.isBridge) addAll(rowOffers(fleet, host, ws) { renaming = true })
        else if (host.projects.available && ws.id.isNotEmpty()) add(Offer(R.string.from_here, "row-from-here", G.GitBranch) { fleet.newWorkspace(host, ws) })
        if (folds) add(Offer(if (sum != null) R.string.list_show_project else R.string.list_fold_project, "row-fold", run = fold))
        if (host.board.able && ws.git) add(Offer(R.string.issues_title, "row-issues", G.CircleDot) { fleet.open(IssuesPage(fleet, host, ws.root)) })
    }
    val labels = offers.map { t(it.text) }
    // The arrow is an action of the heading.
    val arrow = if (folds) t(if (sum != null) R.string.list_show else R.string.list_fold) else null
    val description = listOfNotNull(visibleText(row.name), visibleText(row.branch).takeIf { it.isNotEmpty() },
        sum?.agents?.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.list_agents, it, it) },
        sum?.signal?.takeIf { it != Signal.None }?.let { t(it.label) }).joinToString(", ")
    val press = {
        when {
            !live -> if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
            // Folded, it goes to the one that wants the person.
            sum?.wants != null -> fleet.show(host, sum.wants)
            !host.profile.isBridge -> fleet.show(host)
            entry.own -> host.projects.activate(fleet, ws)
            searching -> fleet.search = ""
            else -> fold()
        }
        if (live && (sum?.wants != null || entry.own || !host.profile.isBridge)) fleet.search = ""
    }
    Box(Modifier.padding(start = 8.dp, end = 8.dp, top = if (first) 0.dp else size.gap)) {
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).face(lit, size.radius).alpha(if (live) 1f else .55f),
            verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).heightIn(min = size.heading)
                .combinedClickable(onLongClick = if (offers.isEmpty()) null else ({ menu = true }), onClick = press)
                .testTag(if (entry.own || !host.profile.isBridge) "workspace-" + ws.id.ifBlank { ws.folder } else "project-" + ws.project)
                .clearAndSetSemantics {
                    contentDescription = description
                    heading()
                    role = Role.Button
                    selected = lit
                    customActions = listOfNotNull(arrow?.let { CustomAccessibilityAction(it) { fold(); true } }) +
                        offers.mapIndexed { at, offer -> CustomAccessibilityAction(labels[at]) { offer.run(); true } }
                }
                .padding(start = 12.dp, end = if (folds) 0.dp else 12.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) { Tile(ws.project, entry.hue, size.tile, ws.mark) }
                Spacer(Modifier.width(12.dp))
                Beside(Modifier.weight(1f)) {
                    Text(visibleText(row.name), fontSize = size.title.sp, lineHeight = (size.title + 5).sp, fontWeight = FontWeight.SemiBold,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (row.branch.isNotEmpty()) Text(visibleText(row.branch), color = ink.quiet, fontSize = size.branch.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis)
                }
                if (sum != null && sum.agents > 0) Text(sum.agents.toString(), Modifier.padding(start = 8.dp)
                    .background(ink.text.copy(alpha = if (ink.dark) .12f else .07f), CircleShape).padding(horizontal = 7.dp),
                    color = ink.muted, fontSize = size.age.sp, maxLines = 1)
                if (sum != null && sum.signal != Signal.None) Box(Modifier.padding(start = 8.dp)) { SignalMark(sum.signal, size.sign) }
            }
            if (folds) Box(Modifier.width(44.dp).fillMaxHeight().clickable(role = Role.Button, onClick = fold)
                .testTag("fold-" + ws.project).semantics { hideFromAccessibility() }, contentAlignment = Alignment.Center) {
                Glyph(if (sum != null) G.ChevronRight else G.ChevronDown, tint = ink.quiet, size = 13.dp)
            }
        }
        Menu(menu, { menu = false }) { Offers(offers) { menu = false } }
    }
    if (renaming) RenameWorkspace(fleet, host, ws) { renaming = false }
}

/** A name, and after it in the room it leaves what stands beside it, on the same line; nothing where little room is left. */
@Composable
private fun Beside(modifier: Modifier, content: @Composable () -> Unit) = Layout(content, modifier) { parts, space ->
    val gap = 8.dp.roundToPx()
    val name = parts[0].measure(space.copy(minWidth = 0))
    val left = space.maxWidth - name.width - gap
    val aside = parts.getOrNull(1)?.takeIf { left >= 26.dp.roundToPx() }?.measure(space.copy(minWidth = 0, maxWidth = left))
    val line = name[FirstBaseline]
    val top = if (aside == null) 0 else maxOf(0, aside[FirstBaseline] - line)
    val height = maxOf(name.height + top, (aside?.height ?: 0) + line - (aside?.get(FirstBaseline) ?: line) + top, space.minHeight)
    layout(if (space.hasBoundedWidth) space.maxWidth else name.width + (aside?.let { it.width + gap } ?: 0), height) {
        name.placeRelative(0, top)
        aside?.placeRelative(name.width + gap, top + line - aside[FirstBaseline])
    }
}

/** What the row of a workspace offers, as it did before each agent had its own. */
private fun rowOffers(fleet: Fleet, host: Computer, row: WorkspaceInfo, rename: () -> Unit): List<Offer> = buildList {
    val usable = host.interactive && host.projects.available && row.id.isNotEmpty()
    if (usable || !host.profile.isBridge) add(Offer(R.string.new_tab_here, "row-new-tab", G.Plus) {
        if (usable) host.projects.open(fleet, row) else { fleet.show(host); host.openShell() }
    })
    if (usable) {
        add(Offer(R.string.from_here, "row-from-here", G.GitBranch) { fleet.newWorkspace(host, row) })
        if (host.projects.listing.workspaceTasks) add(Offer(R.string.rename_space, "row-rename", G.Pencil, run = rename))
    }
    val pinned = row.terminals.firstOrNull { it in host.sidebar.pins }
    val pinTarget = pinned ?: host.projects.destination(row)?.id
    if (host.profile.isBridge && pinTarget != null) add(Offer(if (pinned != null) R.string.unpin else R.string.pin, "row-pin", if (pinned != null) G.PinOff else G.Pin) {
        if (pinTarget in host.sessions) host.perform(Request.pin(pinTarget, pinned == null))
    })
    // The same command: a folder Moonship made goes, any other stays.
    if (usable) add(Offer(if (row.deletable) R.string.delete_space else R.string.remove_space, "row-delete", G.Trash, danger = true) {
        fleet.open(DeleteWorkspace(host, row))
    })
}

/** A tab's own menu on its row: a new name here; to be closed, its Terminal asks as it does when its tab is. */
private fun listTabOffers(fleet: Fleet, host: Computer, terminal: Int, rename: (Target) -> Unit): List<Offer> {
    val session = host.sessions[terminal]?.takeIf { host.interactive } ?: return emptyList()
    val target = Target(session)
    return tabOffers({ rename(target) }) {
        fleet.show(host, terminal)
        fleet.closeAsked = target
    }
}

@Composable
private fun RenameWorkspace(fleet: Fleet, host: Computer, row: WorkspaceInfo, done: () -> Unit) {
    val usable = host.interactive && host.projects.available && row.id.isNotEmpty()
    var name by remember { mutableStateOf(row.name) }
    AlertDialog(onDismissRequest = done, title = { Text(t(R.string.rename_title)) },
        text = { Field(name, t(R.string.space_name), Modifier.testTag("rename-field"), focus = true) { name = it } },
        confirmButton = { TextButton({
            host.projects.rename(fleet, row, name.trim())
            done()
        }, Modifier.testTag("rename-save"), enabled = usable && name.isNotBlank() && name.trim().toByteArray().size <= 512) {
            Text(t(R.string.save))
        } },
        dismissButton = { TextButton(done) { Text(t(R.string.cancel)) } })
}

/** A workspace made for a task: by its name, with what its one agent says. */
@Composable
private fun TaskLine(fleet: Fleet, host: Computer, row: TaskRow, size: ListSize, lit: Boolean, clock: Long) {
    val entry = row.entry
    val ws = entry.workspace
    val live = host.interactive
    val one = entry.one
    val says = entry.says
    val signal = if (entry.spreads) Signal.None else entry.signal
    val line = if (says) entry.line.words(clock) else ""
    val since = entry.since.takeIf { says }
    val allow = localNetwork()
    var renaming by remember { mutableStateOf(false) }
    val mark = row.listRow()
    val offers = if (live) rowOffers(fleet, host, ws) { renaming = true } + listOffers(host, mark, true) else emptyList()
    val press = {
        if (!live) {
            if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
        } else {
            val term = fleet.search.trim()
            val hit = host.projects.matchingTabs(ws, term).mapNotNull(host.sessions::get).firstOrNull()
            val doc = if (term.isEmpty()) null else hit?.documents?.firstOrNull { it.path.contains(term, true) }
            when {
                term.isNotEmpty() && hit != null -> { fleet.show(host, hit.id); doc?.select() }
                // An agent that waits: straight to its question.
                entry.speaker != null && (entry.signal == Signal.Waiting || entry.signal == Signal.PlanNeedsYou) -> fleet.show(host, entry.speaker)
                else -> host.projects.activate(fleet, ws)
            }
            fleet.search = ""
        }
    }
    Line(size, 0, if (says) size.two else size.one, lit, live, "workspace-" + ws.id.ifBlank { ws.folder },
        told(visibleText(entry.name), one?.made, signal, line, since, clock), offers, press, swipe = host.swipe(mark),
        sign = { if (one != null) MakerMark(one.maker, size.mark, ink.muted) else Sign(S.Branch, tint = ink.muted, size = size.mark) }) {
        Words(visibleText(entry.name), 0, one != null, signal, line, short(since, clock), says, size, stopped = says && entry.line.stopped)
        MutedMark(host, mark)
        if (ws.id.isNotEmpty()) PullMark(host, ws.id) { fleet.open(PullPage(host, ws)) }
    }
    if (renaming) RenameWorkspace(fleet, host, ws) { renaming = false }
}

/** An agent in a tab: its mark, its name, how it goes, what it says and since when. */
@Composable
private fun AgentLine(fleet: Fleet, host: Computer, row: AgentRow, size: ListSize, lit: Boolean, clock: Long) {
    val agent = row.agent
    val live = host.interactive
    val allow = localNetwork()
    var renaming by remember { mutableStateOf<Target?>(null) }
    val line = agent.line.words(clock)
    val two = agent.says
    Line(size, row.depth, if (two) size.two else size.one, lit, live, "agent-row-${agent.terminal}",
        told(agent.name, agent.made, agent.signal, line, agent.since, clock),
        listTabOffers(fleet, host, agent.terminal) { renaming = it } + (if (row.entry.own) listOffers(host, row.listRow(), false) else emptyList()),
        swipe = if (row.entry.own) host.swipe(row.listRow()) else null,
        press = {
            if (!live) { if (host.needsLogin) fleet.signIn(host) else allow { host.start() } }
            else { fleet.show(host, agent.terminal); fleet.search = "" }
        },
        sign = { MakerMark(agent.maker, size.mark, ink.muted) }) {
        Words(agent.name, agent.shared, false, agent.signal, line, short(agent.since, clock), two, size, stopped = agent.line.stopped)
        if (row.entry.own) MutedMark(host, row.listRow())
    }
    renaming?.let { RenameTab(it) { renaming = null } }
}

/** A Helper an agent opened, in a slim row under it. */
@Composable
private fun HelperLine(fleet: Fleet, host: Computer, row: HelperRow, size: ListSize, lit: Boolean) {
    val helper = row.helper
    val live = host.interactive
    val allow = localNetwork()
    var renaming by remember { mutableStateOf<Target?>(null) }
    val rests = helper.signal == Signal.None
    val line = helper.line.words(System.currentTimeMillis())
    Line(size, row.depth, size.helper, lit, live, "helper-${helper.terminal}",
        told(helper.name, helper.made, helper.signal, line, null, 0), listTabOffers(fleet, host, helper.terminal) { renaming = it },
        press = {
            if (!live) { if (host.needsLogin) fleet.signIn(host) else allow { host.start() } }
            else { fleet.show(host, helper.terminal); fleet.search = "" }
        },
        rule = true, sign = { MakerMark(helper.maker, size.helperMark, ink.muted) }) {
        NameAndLine(Modifier.weight(1f)) {
            Text(helper.name, fontSize = size.helperText.sp, maxLines = 1, fontWeight = FontWeight.Medium,
                color = if (rests) ink.muted else ink.text, overflow = TextOverflow.Ellipsis)
            Text(line, color = lineInk(helper.signal), fontSize = size.helperText.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        // Its sign stands in the same column as the agents' signs above it.
        if (!rests) Box(Modifier.padding(start = 8.dp).width(size.sign), contentAlignment = Alignment.Center) {
            SignalMark(helper.signal, size.helperSign)
        }
    }
    renaming?.let { RenameTab(it) { renaming = null } }
}

/** A Helper's name and what it says, on one line. A conversation's name can fill it: what its agent says keeps the room it
 * takes, as far as a bit less than half. */
@Composable
private fun NameAndLine(modifier: Modifier, content: @Composable () -> Unit) = Layout(content, modifier) { (name, line), space ->
    val gap = 9.dp.roundToPx()
    val says = line.maxIntrinsicWidth(space.maxHeight).let { if (it == 0) 0 else it + gap }
    val called = name.measure(space.copy(minWidth = 0, maxWidth = maxOf(space.maxWidth - says, space.maxWidth * 11 / 20)))
    val said = line.measure(space.copy(minWidth = 0, maxWidth = (space.maxWidth - called.width - gap).coerceAtLeast(0)))
    val height = maxOf(called.height, said.height, space.minHeight)
    layout(space.maxWidth, height) {
        called.placeRelative(0, (height - called.height) / 2)
        said.placeRelative(called.width + gap, (height - said.height) / 2)
    }
}

/** A workspace on its way: "Starting…" with a turning ring, or why it was not made, last in its project. A tap on a failed
 * one opens the sheet again as it was. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun StartLine(fleet: Fleet, start: Starting, size: ListSize) {
    val failed = (start.state as? Starting.State.Failed)?.reason
    var menu by remember { mutableStateOf(false) }
    val swipe = rememberSwipeToDismissBoxState()
    LaunchedEffect(swipe.currentValue) {
        if (swipe.currentValue != SwipeToDismissBoxValue.Settled && failed != null) fleet.starts.remove(start)
    }
    SwipeToDismissBox(swipe, backgroundContent = {}, enableDismissFromStartToEnd = failed != null,
        enableDismissFromEndToStart = failed != null, modifier = Modifier.padding(horizontal = 8.dp)) {
        Box {
            Row(Modifier.fillMaxWidth().heightIn(min = size.two)
                .combinedClickable(onLongClick = { if (failed != null) menu = true }, onClick = { if (failed != null) fleet.again(start) })
                .testTag("start-row").padding(horizontal = 12.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) { Sign(S.Branch, tint = ink.muted, size = size.mark) }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(visibleText(start.name), fontWeight = FontWeight.Medium, fontSize = size.name.sp, lineHeight = (size.name + 5).sp,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(failed ?: t(R.string.start_starting), color = if (failed != null) ink.danger else ink.muted,
                        fontSize = size.line.sp, lineHeight = (size.line + 5).sp, maxLines = if (failed != null) 2 else 1,
                        overflow = TextOverflow.Ellipsis)
                }
                Box(Modifier.padding(start = 8.dp)) {
                    if (failed != null) Sign(S.Failed, tint = ink.danger, size = size.sign) else WorkSign(size = size.sign)
                }
            }
            Menu(menu, { menu = false }) {
                MenuChoice(R.string.start_again) { menu = false; fleet.again(start) }
                MenuChoice(R.string.start_dismiss, "start-dismiss") { menu = false; fleet.starts.remove(start) }
            }
        }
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
    var usage by remember { mutableStateOf(false) }
    // The rings of its plans stand at its end, a press of their own, the heading no taller.
    val ringed = host.interactive && UsageList.rings(host.agentProfiles.orEmpty(), host.plans).isNotEmpty()
    val allow = localNetwork()
    fun connect() {
        if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
    }
    val compact = size === columnList
    Box(Modifier.padding(top = 10.dp)) {
        Row(Modifier.fillMaxWidth().combinedClickable(onClick = { menu = true }, onLongClick = { menu = true })
            .heightIn(min = 34.dp).padding(start = 20.dp, end = if (ringed) 12.dp else if (host.interactive || host.connecting) 20.dp else 8.dp)
            .testTag("computer-" + host.id),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(host.profile.name, Modifier.widthIn(max = 220.dp).semantics { heading() }, fontWeight = FontWeight.SemiBold,
                fontSize = if (compact) 13.sp else 14.sp, color = ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            when {
                host.interactive -> {
                    val online = t(R.string.online)
                    Box(Modifier.size(7.dp).background(ink.good, CircleShape).semantics { contentDescription = online })
                    Spacer(Modifier.weight(1f))
                    HeadingRings(host, usage) { usage = true }
                }
                host.connecting -> {
                    CircularProgressIndicator(Modifier.size(13.dp), strokeWidth = 1.5.dp, color = ink.muted)
                    Spacer(Modifier.weight(1f))
                }
                else -> {
                    // All the room up to Connect, which stays whole at any size of text: this gives way.
                    Text(t(R.string.space_offline), Modifier.weight(1f), color = ink.quiet, fontSize = 14.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis)
                    TextButton(::connect, Modifier.testTag("connect-" + host.id)) { Text(t(R.string.connect), maxLines = 1, softWrap = false) }
                }
            }
        }
        Menu(menu, { menu = false }) {
            if (host.profile.isBridge && host.projects.available) {
                MenuChoice(R.string.new_space_menu) { menu = false; fleet.newWorkspace(host) }
                MenuChoice(R.string.open_folder_here) { menu = false; fleet.open(AddProject(host)) }
                if (host.conversations.able) MenuChoice(R.string.resume_menu, "computer-resume") { menu = false; fleet.resume(host) }
            }
            MenuChoice(if (host.online || host.connecting) R.string.disconnect else R.string.connect) {
                menu = false
                if (host.online || host.connecting) host.disconnect() else connect()
            }
            MenuChoice(R.string.computer_details) { menu = false; fleet.open(Panel.Manage(host)) }
        }
    }
    if (usage) UsageSheet(host) { usage = false }
}

@Composable
internal fun MenuChoice(text: Int, tag: String = "", danger: Boolean = false, choose: () -> Unit) {
    DropdownMenuItem(text = { Text(t(text), color = if (danger) ink.danger else ink.text) },
        modifier = if (tag.isBlank()) Modifier else Modifier.testTag(tag), onClick = choose)
}
