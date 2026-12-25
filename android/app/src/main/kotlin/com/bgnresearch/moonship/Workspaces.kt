package com.bgnresearch.moonship

import android.util.LruCache
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.kit.AtRest
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.Hand
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.openMenus
import com.bgnresearch.moonship.kit.rememberHand
import com.bgnresearch.moonship.kit.roomIn
import com.bgnresearch.moonship.kit.toEnd
import java.util.Calendar
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** The list of what goes on: every project of the computers shown, the agents in it, how each of them goes and since when. It is the app's first page, and
 * stands [beside] the work where the window has room for both. */
@Composable
internal fun Home(fleet: Fleet, beside: Boolean = false) {
    if (fleet.saved.isEmpty()) {
        Welcome(fleet)
        return
    }
    val carry = rememberCarry(fleet, rememberHand(rememberLazyListState()))
    val open = remember { OpenRow() }
    val line = remember { AtRest(fleet.network.line) }.next(fleet.network.line) { carry.hand.rests && open.key == null && openMenus == 0 }
    // What a person had added comes into the list of all as the line that tells of it goes: what stands under both moves once.
    val brings = (line as? NetworkLine.Brings)?.these?.takeIf { fleet.listOnly == null }
    val hosts = fleet.listed().filterNot { brings?.has(it.profile) == true }
    val away = buildSet { for (host in hosts) key(host.id) { if (isAway(host)) add(host.id) } }
    val reading = buildSet { for (host in hosts) key(host.id) { if (isReading(host)) add(host.id) } }
    val lone = hosts.singleOrNull()
    val back = waysBack(fleet)
    Column(Modifier.fillMaxSize()) {
        ListHead(fleet, lone, lone != null && lone.id in away, back)
        SearchRow(fleet, beside)
        WorkspaceList(fleet, hosts, away, reading, beside, back, carry, open, line, Modifier.weight(1f))
    }
}

/** One computer in the list: whether it is away or has not told yet what it keeps, its rows, and the conversations a search found there. */
internal class Listed(val host: Computer, val away: Boolean, val waits: Boolean, val rows: List<Row>, val talks: List<Conversation>) {
    val none get() = rows.isEmpty() && talks.isEmpty()
    fun with(rows: List<Row>) = Listed(host, away, waits, rows, talks)
}

@Composable
private fun WorkspaceList(fleet: Fleet, hosts: List<Computer>, away: Set<String>, reading: Set<String>, beside: Boolean, back: (Computer) -> Unit, carry: ListCarry, open: OpenRow,
    line: NetworkLine?, modifier: Modifier) {
    val query = fleet.search.trim()
    val prefs = prefs
    Reads(fleet, query)
    // Why a conversation found here did not go on, for as long as the same words are there.
    val refusals = remember { mutableStateMapOf<String, ResumeNote>() }
    LaunchedEffect(query) { refusals.clear() }
    val clock = minutes()
    val zone = planClock(clock / 1000)
    BackHandler(open.key != null) { open.close() }
    val filters = fleet.filters()
    val filter = if (filters) prefs.listFilter else "all"
    val state = carry.hand.list
    // What lies between two rows is not seen where some are left out: nothing is moved there.
    val page = ListPage(fleet, beside, clock, open, query.isNotEmpty(), { ResetWords.at(it, clock, zone.zone, zone.locale, ending = false) }, back,
        carry.takeIf { query.isEmpty() && filter == "all" })
    val say = engineSays()
    val now = System.currentTimeMillis() / 1000
    val lists = hosts.map { host ->
        val named = query.isNotEmpty() && host.profile.name.contains(query, true)
        val marks = host.board.marks
        val rows = when {
            host.id in reading -> emptyList()
            query.isNotEmpty() -> host.rows(fleet, say, if (named) "" else query, emptySet()).marked(marks, now)
            host.profile.isBridge -> putAway(host.rows(fleet, say, "", host.folded, archived = filter == "archived"), marks, now, filter, filters && prefs.hideDone, filters && prefs.hideEmpty,
                { host.board.open[it] == true }, dayBegan(clock))
            filter == "all" -> host.rows(fleet, say, "", emptySet())
            else -> emptyList()
        }
        val talks = if (host.conversations.able) inSearch(host.conversations.rows.orEmpty(), host.projects.listing, query) else emptyList()
        Listed(host, host.id in away, host.id in reading, rows, talks)
    }
    // Under a filter or a search a computer has a part of the list only where something of it is shown; one that is away says so all the same.
    val shown = lists.filter { !it.none || query.isEmpty() && (filter == "all" || it.away) }
    val lone = lists.singleOrNull()
    SideEffect {
        carry.page = page
        carry.told = shown
        carry.folding = { host, thing -> putAway(host.rows(fleet, say, "", host.folded + thing), host.board.marks, now, "all", filters && prefs.hideDone, filters && prefs.hideEmpty) }
    }
    // A row is lit only beside the work.
    if (beside) DisposableEffect(fleet, carry) {
        val step = carry::step
        fleet.stepInFront = step
        onDispose { if (fleet.stepInFront === step) fleet.stepInFront = null }
    }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(state) {
        state.interactionSource.interactions.collect {
            if (it !is DragInteraction.Start) return@collect
            // Who scrolls looks at the rows: what stands in their way goes.
            open.close()
            keyboard?.hide()
        }
    }
    val said = line?.takeIf { query.isEmpty() }
    val first = if (said != null) NETWORK else shown.firstOrNull()?.let { it.host.id + "/" + it.rows.firstOrNull()?.key }
    Stays(state, query, of = filter + "/" + fleet.listOnly.orEmpty(), first)
    val foot = lone?.takeIf { it.away && !it.none && query.isEmpty() }
    val bare = lone != null && lone.none || shown.isEmpty()
    val still = query.isNotEmpty() || prefs.reduceMotion
    Column(modifier.fillMaxWidth()) {
        // Over the words that stand in the place of rows, where there is none.
        if (said != null && bare) NetworkRow(fleet.network, said)
        Box(Modifier.weight(1f).fillMaxWidth().then(carry.hand.touch)) {
            val end = if (foot != null) FOOT_FADE else 12.dp + LocalEnd.current
            Rows(carry, shown, state, end, Modifier.fillMaxSize().then(if (foot == null) Modifier.toEnd() else Modifier).testTag("workspace-list"),
                if (said != null && !bare) ({ NetworkRow(fleet.network, said, if (still) Modifier else Modifier.animateItem()) }) else null) { list ->
                part(page, list, alone = lone != null, still, refusals, carry.hand)
            }
            if (lone != null && lone.none) NoRow(page, lone, query, filter)
            else if (shown.isEmpty()) PlaceState(PlaceState.Empty, "", tag = "list-place", failed = "", empty = nothing(query, filter))
            InHand(page, carry)
        }
        if (foot != null) WayBackFoot(foot.host, back)
    }
}

/** What the line of the computers goes by in the list. */
private const val NETWORK = "network"

/** The rows of the list under the line of the computers, [first], with the one that is moved where it is for now: a step of that composes no more than this. */
@Composable
private fun Rows(carry: ListCarry, told: List<Listed>, state: LazyListState, end: Dp, modifier: Modifier, first: (@Composable LazyItemScope.() -> Unit)?, part: LazyListScope.(Listed) -> Unit) {
    val lists = carry.shown(told)
    SideEffect { carry.composed(lists) }
    LazyColumn(modifier, state, contentPadding = PaddingValues(bottom = end)) {
        if (first != null) item(NETWORK, NETWORK) { first() }
        for (list in lists) part(list)
        if (carry.spare > 0) item(ListCarry.SPARE, "spare") { Spacer(Modifier.height(with(LocalDensity.current) { carry.spare.toDp() })) }
    }
}

/** What the list reads for itself, only while it is seen: each workspace's pull request, what the plans have left, and the conversations a search looks through. */
@Composable
private fun Reads(fleet: Fleet, query: String) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    // The conversations are read once, and again when the search is used anew after a minute or a computer is back.
    val askable = fleet.saved.filter { it.conversations.able }.map { it.connectionId }
    LaunchedEffect(query.isNotEmpty(), askable) {
        if (query.isNotEmpty()) for (host in fleet.saved) if (host.conversations.able) host.conversations.freshen()
    }
    // As the list comes to sight, as a computer connects, and every five minutes.
    val plannable = fleet.saved.filter { it.interactive && it.agentProfiles != null }.map { it.connectionId }
    LaunchedEffect(plannable) {
        if (plannable.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                coroutineScope { for (host in fleet.saved) if (host.interactive && host.agentProfiles != null) launch { host.readPlans() } }
                delay(300_000)
            }
        }
    }
    // As its watcher saw it last.
    val boards = fleet.saved.filter { it.board.able }.map { it.connectionId }
    LaunchedEffect(boards) {
        if (boards.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                for (host in fleet.saved) host.board.readPulls(force = true)
                delay(120_000)
            }
        }
    }
}

/** Where the list stands while its rows change. At its top it stays there, whatever comes in before the row that was the first; a search begins at its first
 * hit, and once it is over the list is where it was. Another choice of what the list is [of] begins at its top. */
@Composable
internal fun Stays(state: LazyListState, query: String, of: String, first: String?) {
    val top = remember { arrayOf(first) }
    var chosen by rememberSaveable { mutableStateOf(of) }
    var looked by rememberSaveable { mutableStateOf("") }
    var before by rememberSaveable { mutableStateOf<List<Int>?>(null) }
    SideEffect {
        if (chosen != of) {
            chosen = of
            looked = query
            before = null
            top[0] = first
            state.requestScrollToItem(0)
        } else if (looked != query) {
            val from = looked
            looked = query
            top[0] = first
            if (from.isEmpty()) before = listOf(state.firstVisibleItemIndex, state.firstVisibleItemScrollOffset)
            val was = before
            if (query.isEmpty() && was != null) {
                state.requestScrollToItem(was[0], was[1])
                before = null
            } else state.requestScrollToItem(0)
        } else if (top[0] != first) {
            top[0] = first
            if (!state.canScrollBackward) state.requestScrollToItem(0)
        }
    }
}

/** One computer's part of the list. [alone] where it is the only one: its name is in the head then. [still] where the rows go to their places at once. */
private fun LazyListScope.part(page: ListPage, list: Listed, alone: Boolean, still: Boolean, refusals: MutableMap<String, ResumeNote>, hand: Hand) {
    val host = list.host
    // Around what is held they make room at once; the room itself is in its new place already.
    fun LazyItemScope.moves(key: Any? = null): Modifier = when {
        still -> Modifier
        hand.load == null -> Modifier.animateItem()
        hand.load?.key == key -> Modifier.animateItem(null, null, null)
        else -> Modifier.animateItem(placementSpec = spring(stiffness = 700f, visibilityThreshold = IntOffset.VisibilityThreshold))
    }
    if (!alone) item("computer/" + host.id, "computer") { Box(moves()) { ComputerLine(page, list) } }
    if (host.interactive && host.projects.failure != null && !(alone && list.none)) item("problem/" + host.id, "words") { Problem(host) }
    if (alone && !host.profile.isBridge && list.rows.isNotEmpty()) item("shells/" + host.id, "title") { SectionTitle(t(R.string.home_shells)) }
    if (!alone && list.none && !list.away && !list.waits) item("empty/" + host.id, "words") { WaysIn(page, host) }
    list.rows.forEachIndexed { at, row ->
        // A project stands right under the heading of its group.
        val first = at == 0 || list.rows[at - 1] is GroupRow
        val key = host.id + "/" + row.key
        item(key, row::class) { Box(moves(key).endsGroup(row).roomIn(hand, key)) { ListLine(page, host, row, first, gone = list.away) } }
    }
    if (list.talks.isEmpty()) return
    item("talks/" + host.id, "title") { SectionTitle(t(R.string.resume_found)) }
    refusals[host.id]?.let { note -> item("talks-note/" + host.id, "words") { WhyNot(note.words()) } }
    val belongs = Belongs.of(host.projects.listing, null)
    for (talk in list.talks) item("talk/" + host.id + "/" + talk.agent + "/" + talk.id, "talk") {
        TalkLine(page, host, talk, belongs.project(talk.folder)) { refusals[host.id] = it }
    }
}

/** Why something was not done, among the rows. */
@Composable
private fun WhyNot(words: String) =
    NameText(words, Modifier.fillMaxWidth().padding(start = ListSize.words, end = Measure.margin, top = 4.dp, bottom = 4.dp), color = ink.danger, style = Type.second)

/** A computer's name over its rows where the list holds several, and whether it is there. One that is away says so, with the way to it at the end of its line; the
 * line opens what the computer offers. */
@Composable
private fun ComputerLine(page: ListPage, list: Listed) {
    val host = list.host
    var open by remember { mutableStateOf(false) }
    val name = visibleText(host.profile.name)
    // Of one that waits for another only the way there is said. That one says what is the matter.
    val state = if (!list.away) t(R.string.online) else host.takeIf { it.awaits != null }?.through() ?: t(if (host.connecting) R.string.home_connecting else R.string.not_connected)
    Column(Modifier.padding(top = 8.dp)) {
        Box {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).heightIn(min = Measure.target).combinedClickable(role = Role.Button, onLongClick = { open = true }) { open = true }
                    .semantics(mergeDescendants = true) { heading() }.testTag("computer-" + host.id).padding(start = Measure.margin, end = 8.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    NameText(name, Modifier.weight(1f, fill = false), color = ink.muted, style = Type.row.copy(fontWeight = FontWeight.SemiBold),
                        maxLines = if (largeText) 2 else 1)
                    if (!list.away) Box(Modifier.size(7.dp).background(ink.good, CircleShape).semantics { contentDescription = state })
                    else Text(state, color = ink.quiet, style = Type.row, maxLines = 1, softWrap = false)
                }
                if (list.away && !host.connecting) Word(t(host.wayBack.words), "connect-" + host.id) { page.connect(host) }
            }
            MenuPopup(open, { open = false }) { computerRows(page.fleet, host, page.connect) }
        }
        // That it cannot be reached is said by the line; what it asks of the person is not.
        if (list.away) (if (host.wayBack != WayBack.Connect) why(host, under = true) else page.fleet.behind(host))?.let {
            NameText(it, Modifier.padding(horizontal = Measure.margin).padding(bottom = 6.dp), color = ink.muted, style = Type.second)
        }
    }
}

/** What the computer said when its workspaces could not be read or changed, and once more. */
@Composable
private fun Problem(host: Computer) {
    val scope = rememberCoroutineScope()
    Row(Modifier.fillMaxWidth().padding(start = Measure.margin), verticalAlignment = Alignment.CenterVertically) {
        NameText(host.projects.detail?.let { saidSentences(it) } ?: t(host.projects.failure ?: R.string.projects_check), Modifier.weight(1f).padding(vertical = 8.dp),
            color = ink.danger, style = Type.second)
        Word(t(R.string.kit_try_again), "list-again") { scope.launch { host.projects.refresh(explicit = true) } }
    }
}

/** What to begin with at a computer that keeps no work yet, in rows as wide as any other. */
@Composable
private fun WaysIn(page: ListPage, host: Computer) = Column {
    @Composable fun way(words: Int, icon: G, tag: String, run: () -> Unit) =
        Row(Modifier.padding(horizontal = ListSize.outside).fillMaxWidth().heightIn(min = ListSize.low).clip(RoundedCornerShape(ListSize.corner))
            .clickable(role = Role.Button, onClick = run).testTag(tag).padding(horizontal = ListSize.inside), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(ListSize.marks), contentAlignment = Alignment.Center) { Glyph(icon, tint = Brand.word, size = ListSize.mark) }
            NameText(t(words), Modifier.padding(start = ListSize.gap), color = Brand.word, style = Type.row.copy(fontWeight = FontWeight.Medium))
        }
    if (!host.profile.isBridge) way(R.string.home_new_shell, G.Plus, "shell-new-" + host.id) { page.fleet.show(host); host.openShell() }
    else {
        way(R.string.home_open_folder, G.FolderPlus, "open-folder") { page.fleet.open(AddProject(host)) }
        if (host.conversations.able) way(R.string.home_resume, G.RotateCcw, "resume-empty") { page.fleet.resume(host) }
    }
}

/** A word that is pressed at the end of a line. It is called [spoken] for whoever does not see the line. */
@Composable
internal fun Word(words: String, tag: String, spoken: String = words, run: () -> Unit) =
    Box(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(ListSize.corner)).clickable(role = Role.Button, onClick = run)
        .semantics { if (spoken != words) contentDescription = spoken }.testTag(tag)
        .padding(horizontal = Measure.margin), contentAlignment = Alignment.Center) {
        Text(words, color = Brand.word, style = Type.heading, maxLines = 1, softWrap = false)
    }

/** The whole of the list of one computer that has no row to show: why, and what can be done about it. */
@Composable
private fun NoRow(page: ListPage, list: Listed, query: String, filter: String) {
    val host = list.host
    val fleet = page.fleet
    val name = visibleText(host.profile.name)
    val scope = rememberCoroutineScope()
    val place = when {
        list.away && query.isEmpty() -> if (host.connecting) PlaceState.Dialing else PlaceState.Empty
        list.waits -> PlaceState.Reading
        query.isEmpty() && filter == "all" && host.interactive && host.projects.failure != null -> PlaceState.Failed
        else -> PlaceState.Empty
    }
    val words = when {
        query.isNotEmpty() -> nothing(query, filter)
        list.away -> awayWords(host, page.connect)
        !host.profile.isBridge -> PlaceWords(t(R.string.home_no_shell), action = t(R.string.home_new_shell), icon = G.SquareTerminal) {
            fleet.show(host)
            host.openShell()
        }
        filter != "all" -> nothing(query, filter)
        else -> PlaceWords(t(R.string.home_no_work), action = t(R.string.home_open_folder), icon = G.FolderOpen,
            second = if (host.conversations.able) t(R.string.home_resume) else null, onSecond = { fleet.resume(host) }) { fleet.open(AddProject(host)) }
    }
    PlaceState(place, name, tag = "list-place", retry = { scope.launch { host.projects.refresh(explicit = true) } },
        failed = t(R.string.home_unread, name), empty = words)
}

/** What a search or a filter that leaves nothing says. */
@Composable
private fun nothing(query: String, filter: String): PlaceWords {
    val prefs = prefs
    return if (query.isNotEmpty()) PlaceWords(t(R.string.home_no_results, query), icon = G.Search)
        else PlaceWords(t(R.string.home_nothing), filterName(filter), t(R.string.home_show_all), G.ListFilter) { prefs.listFilter("all") }
}

/** What a computer that is away needs before it is there again. Reaching for it once more helps only where nothing has to be settled first. */
internal enum class WayBack(@param:StringRes val words: Int) {
    Connect(R.string.connect), SignIn(R.string.home_sign_in), Review(R.string.home_review), Again(R.string.net_again), Look(R.string.line_review);

    /** The same at the end of a row, whose words say already what there is to review. */
    @get:StringRes val short get() = if (this == Review) R.string.net_review else words
}

internal fun wayBack(failure: Failure?, needsLogin: Boolean): WayBack = when (failure) {
    Failure.Keeper -> WayBack.Review
    Failure.Authentication, Failure.BadKey -> WayBack.SignIn
    Failure.Expired, Failure.Forgotten -> WayBack.Again
    // Its address, and taking it off this phone, stand on its page.
    Failure.Installation, Failure.Identity, Failure.HostKey -> WayBack.Look
    else -> if (needsLogin) WayBack.SignIn else WayBack.Connect
}

/** The one that has to be there first: the computer in between, where nothing leads to this one but through it and it is away. */
internal val Computer.first get() = takeUnless { online }?.gate ?: this

/** What it needs, or the computer in between before it. */
internal val Computer.wayBack get() = first.let { if (it.forgot) WayBack.Again else wayBack(it.failure, it.needsLogin) }

/** The way back of a computer, the same from its button, its menu and any of its rows. */
@Composable
internal fun waysBack(fleet: Fleet): (Computer) -> Unit {
    val connect = connecting(fleet)
    var review by rememberSaveable { mutableStateOf<String?>(null) }
    fleet.lookup(review.orEmpty())?.let { host ->
        Confirm(t(R.string.review_keeper), t(R.string.keeper_warning), t(R.string.home_continue), { review = null }) {
            review = null
            host.acceptKeeper()
        }
    }
    return { host ->
        when (host.wayBack.takeUnless { host.connecting } ?: WayBack.Connect) {
            WayBack.Review -> review = host.first.id
            WayBack.SignIn -> fleet.signIn(host.first)
            WayBack.Again -> fleet.network.again(host.first)
            WayBack.Look -> fleet.open(Panel.Manage(host.first))
            WayBack.Connect -> connect(host)
        }
    }
}

/** Whether a press on something of this computer opens it. Of one that is away it opens too, while that is reached [by] its way back; what that asks for
 * first is asked where the press was, and nothing opens. */
internal fun Computer.leads(by: (Computer) -> Unit) = leads(interactive, { by(this) }) { interactive || connecting }

internal fun leads(there: Boolean, reach: () -> Unit, comes: () -> Boolean): Boolean {
    if (!there) reach()
    return there || comes()
}

/** Until this computer is there, or is reached for no more. */
internal suspend fun Computer.arrives() { snapshotFlow { interactive || !connecting }.first { it } }

/** The way back of the one computer a page is of, at the foot of what is still known of it. */
@Composable
internal fun WayBackFoot(host: Computer, back: (Computer) -> Unit) = PageFoot(line = why(host)) {
    MainAction(t(if (host.connecting) R.string.home_connecting else host.wayBack.words), tag = "connect-" + host.id, busy = host.connecting) {
        back(host)
    }
}

/** The whole of a page whose one computer is away, where nothing is known of it: why, and the way back. */
@Composable
internal fun awayWords(host: Computer, back: (Computer) -> Unit) = PlaceWords(t(R.string.kit_offline, visibleText(host.profile.name)), why(host, under = true),
    t(host.wayBack.words), G.WifiOff) { back(host) }

/** Why a computer is away, where that is known. [under] its name that is not said once more. */
@Composable
internal fun why(host: Computer, under: Boolean = false): String? {
    val first = host.first
    val refusal = host.refusal
    return when {
        host.connecting -> null
        first.forgot && under && first === host -> t(here(R.string.net_forgot_under, R.string.net_forgot_under_tablet))
        first.forgot -> t(here(R.string.net_forgot, R.string.net_forgot_tablet), visibleText(first.profile.name))
        host.failure == Failure.Refused && refusal != null -> saidSentences(refusal)
        first.wayBack == WayBack.Look -> t(R.string.net_other, first.profile.endpoint.networkHost)
        else -> first.failure?.let { t(if (it == Failure.Keeper) R.string.home_anew else it.message()) }
    }
}

/** Whether [host] is away for the person: at once where nothing reaches for it, and only after a moment where the link is made anew, so that a short break changes
 * nothing in the list. */
@Composable
internal fun isAway(host: Computer): Boolean {
    val here = host.interactive
    val dials = host.connecting
    var long by remember { mutableStateOf(!here) }
    LaunchedEffect(here, dials) {
        if (!here && dials) delay(2_000)
        long = !here
    }
    return !here && (long || !dials)
}

/** Whether [host] is there and has not told yet what it keeps. Its list is drawn once all of it is known, the workspaces and how each Terminal goes, so that no
 * row comes in between others under the finger; a Terminal that does not answer holds it up for a moment and no longer. */
@Composable
internal fun isReading(host: Computer): Boolean {
    if (!host.profile.isBridge) return false
    val board = host.board
    val listed = host.projects.read
    val told by remember(host) { derivedStateOf { host.sidebar.ordered.all(host.facts::containsKey) } }
    SideEffect { if (listed && told) board.whole = true }
    LaunchedEffect(host, listed) {
        if (listed) delay(1_500)
        board.whole = listed
    }
    return host.interactive && host.projects.failure == null && (!listed || !told && !board.whole)
}

/** The rows of this computer: what goes on in its projects; or its shells, where it is reached without Moonship. A folded heading counts what was archived
 * only where the list shows that: [archived]. */
internal fun Computer.rows(fleet: Fleet, say: (String) -> String, query: String, folded: Set<String>, archived: Boolean = false): List<Row> {
    val tabs = tabs(say)
    if (!profile.isBridge) return shellRows(sidebar, tabs, query)
    val listing = projects.listing
    val last = buildMap { for (ws in listing.workspaces) projects.destination(ws)?.let { put(ws.id, it.id) } }
    return listRows(listing.workspaces, sidebar, tabs, folded, query, selected, last, starts(fleet, listing),
        titles = profileTitles(sidebar.profiles, listing.profiles), groups = listing.groups,
        gone = { !archived && board.marks?.put(it, 0) == ListMark.Put.Archived }) { ws ->
        ws.terminals.any { id -> sessions[id]?.documents?.any { it.path.contains(query, true) } == true }
    }
}

/** New work on its way here that the list does not have yet, and what did not start. */
private fun Computer.starts(fleet: Fleet, listing: ProjectListing): List<Starting> = fleet.starts.filter { start ->
    val made = start.made
    start.order.computer == id && if (made != null) listing.workspace(made) == null else start.failure != null && !start.unsure || start.listed(listing) == null
}

/** This computer as new work sees it, with who is at work in its folders as the list tells it. */
internal fun Computer.there(fleet: Fleet, say: (String) -> String, words: Words, clock: PlanClock, opening: Boolean): StartThere {
    val listing = projects.listing
    val tabs by lazy { tabs(say) }
    return StartThere(id, visibleText(profile.name), listing, projects.known, interactive, projects.active, fleet.opensChats,
        fleet.settings.file.getString(LAST_AGENT + id, null), ::reading, { standIn(it, words, clock) }, modelLists,
        { folder -> atWork(folder, listing.workspaces, sidebar, tabs, profileTitles(sidebar.profiles, listing.profiles), fleet.starts.filter { it.order.computer == id }) },
        { home -> plain(home, sidebar, tabs) }, opening)
}

private fun Computer.tabs(say: (String) -> String) = sessions.values.filterNot { it.closing }.associate { it.id to it.tab(say) }

/** What a Terminal is as the list tells it, in this phone's words. */
private fun Session.tab(say: (String) -> String): Tab =
    Tab.told(shownFacts, signal, visibleText(tabTitle), say.takeIf { id in host.sidebar.chats }, ended, id in host.sidebar.unseen, plan) { line ->
        RepositoryWords.ofSetup(line) { host.projects.listing.workspaces.firstOrNull { id in it.terminals }?.repositories.orEmpty().map { it.name } }
    }

/** The engine's fixed words as this phone says them. */
@Composable
internal fun engineSays(): (String) -> String = inThisLanguage { say(it) }

/** The same, as [how] looks them up in its table. That is long, and a list says the same words again at every change: what was looked up is kept. */
@Composable
internal fun inThisLanguage(how: EngineWords.(String) -> String): (String) -> String {
    val language = LocalConfiguration.current.locales[0].language
    val context = LocalContext.current
    return remember(language, context) {
        val kept = LruCache<String, String>(512)
        val said = { text: String ->
            if (language != "tr" || text.isEmpty()) text else kept[text] ?: (EngineWords.of(context, language)?.how(text) ?: text).also { kept.put(text, it) }
        }
        said
    }
}

/** When the day of [now] (in ms) began on this phone's clock, in seconds. */
private fun dayBegan(now: Long): Long = Calendar.getInstance().apply {
    timeInMillis = now
    set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
}.timeInMillis / 1000
