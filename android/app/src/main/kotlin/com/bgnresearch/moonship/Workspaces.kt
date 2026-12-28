package com.bgnresearch.moonship

import android.util.LruCache
import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.kit.AtRest
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.Hand
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.openMenus
import com.bgnresearch.moonship.kit.rememberHand
import com.bgnresearch.moonship.kit.toEnd
import java.util.Calendar
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** The one list of what goes on: every project of all computers, the work and the agents in it, how each of them goes and since when. It is the app's first page, and
 * stands [beside] the work where the window has room for both. */
@Composable
internal fun Home(fleet: Fleet, beside: Boolean = false) {
    if (fleet.saved.isEmpty()) {
        Welcome(fleet)
        return
    }
    // Nothing is taken up in this list: the hand knows whether a finger is on it.
    val hand = rememberHand(rememberLazyListState())
    val open = remember { OpenRow() }
    val line = remember { AtRest(fleet.network.line) }.next(fleet.network.line) { hand.rests && open.key == null && openMenus == 0 }
    // What a person had added comes into the list as the line that tells of it goes: what stands under both moves once.
    val brings = (line as? NetworkLine.Brings)?.these?.takeIf { fleet.listOnly == null }
    val all = fleet.inList().filterNot { brings?.has(it.profile) == true }
    val away = buildSet { for (host in all) key(host.id) { if (isAway(host)) add(host.id) } }
    val reading = buildSet { for (host in all) key(host.id) { if (isReading(host)) add(host.id) } }
    val hosts = fleet.listed().filter { it in all }
    val lone = hosts.singleOrNull()
    val back = waysBack(fleet)
    Column(Modifier.fillMaxSize()) {
        ListHead(fleet, lone, lone != null && lone.id in away, back)
        SearchRow(fleet, beside)
        WorkspaceList(fleet, all, hosts, away, reading, beside, back, hand, open, line, Modifier.weight(1f))
    }
}

/** The list of [all] computers, or what it has of [hosts] where one of them was chosen: those that are [away], and those that have not told yet what they keep ([reading]). */
@Composable
private fun WorkspaceList(fleet: Fleet, all: List<Computer>, hosts: List<Computer>, away: Set<String>, reading: Set<String>, beside: Boolean, back: (Computer) -> Unit, hand: Hand,
    open: OpenRow, line: NetworkLine?, modifier: Modifier) {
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
    val state = hand.list
    val page = ListPage(fleet, beside, clock, open, query.isNotEmpty(), { ResetWords.at(it, clock, zone.zone, zone.locale, ending = false) }, back, listStep(beside))
    val say = engineSays()
    val now = System.currentTimeMillis() / 1000
    val lone = hosts.singleOrNull()
    val list = fleet.list
    val blocks = all.flatMap { host -> list.stock(host, say, lost = host.id in away)?.blocks().orEmpty() }
    val hideEmpty = filters && prefs.hideEmpty
    // One that is reached without Moonship and stands alone has its shells, and no projects to put them in.
    val shells = lone?.profile?.isBridge == false
    val rows = listRows(blocks, list.shown(blocks, now, hideEmpty), now, ListChoice(filter, filters && prefs.hideDone, hideEmpty, query, lone?.id), several = lone == null, dayBegan(clock)) {
        list.feet[it] == true
    }.let { rows -> if (shells) rows.filterIsInstance<ShellRow>().map { it.alone } else rows }
    DisposableEffect(list) {
        list.seen(true)
        onDispose { list.seen(false) }
    }
    val anew = list.anew
    SideEffect { list.keep() }
    val talks = hosts.filter { query.isNotEmpty() && it.conversations.able }.flatMap { host ->
        inSearch(host.conversations.rows.orEmpty(), host.projects.listing, query).map { host to it }
    }.sortedByDescending { it.second.used }
    val none = rows.isEmpty() && talks.isEmpty()
    val troubled = hosts.filter { it.interactive && it.projects.failure != null && !(lone != null && none) }
    // Of one that has something in the list its rows say that it does not answer. Where one waits for another that is away as well, only that one has a line.
    val mute = if (lone != null || query.isNotEmpty()) emptyList() else hosts.filter { host -> host.id in away && host.awaits?.id !in away && blocks.none { it.stock.id == host.id } }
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
    val first = if (said != null) NETWORK else rows.firstOrNull()?.id
    Stays(state, query, of = filter + "/" + fleet.listOnly.orEmpty(), first, anew)
    val foot = lone?.takeIf { it.id in away && !none && query.isEmpty() }
    val bare = none && troubled.isEmpty() && mute.isEmpty()
    val still = query.isNotEmpty() || prefs.reduceMotion
    val by = all.associateBy { it.id }
    Column(modifier.fillMaxWidth()) {
        // Over the words that stand in the place of rows, where there is none.
        if (said != null && bare) NetworkRow(fleet.network, said)
        Box(Modifier.weight(1f).fillMaxWidth().then(hand.touch)) {
            LazyColumn(Modifier.fillMaxSize().then(if (foot == null) Modifier.toEnd() else Modifier).testTag("workspace-list"), state,
                contentPadding = PaddingValues(bottom = if (foot != null) FOOT_FADE else 12.dp + LocalEnd.current)) {
                fun LazyItemScope.moves() = if (still) Modifier else Modifier.animateItem()
                if (said != null && !bare) item(NETWORK, NETWORK) { NetworkRow(fleet.network, said, moves()) }
                for (host in troubled) item("problem/" + host.id, "words") { Problem(host, named = lone == null) }
                if (shells && rows.isNotEmpty()) item("shells", "title") { SectionTitle(t(R.string.home_shells)) }
                itemsIndexed(rows, { _, row -> row.id }, { _, row -> row::class }) { at, row ->
                    Box(moves()) { ListLine(page, by[row.computer] ?: all.first(), row, rows.getOrNull(at - 1), gone = row.computer in away) }
                }
                items(mute, { "away/" + it.id }, { "line" }) { host -> ComputerNet(host, away = true, "list", back) {} }
                if (talks.isEmpty()) return@LazyColumn
                item("talks", "title") { SectionTitle(t(R.string.resume_found)) }
                for (host in hosts) refusals[host.id]?.let { note -> item("talks-note/" + host.id, "words") { WhyNot(note.words()) } }
                items(talks, { (host, talk) -> "talk/" + host.id + "/" + talk.agent + "/" + talk.id }, { "talk" }) { (host, talk) ->
                    val project = remember(host.projects.listing, talk) { Belongs.of(host.projects.listing, null).project(talk.folder) }
                    TalkLine(page, host, talk, project, on = if (lone != null) null else visibleText(host.profile.name)) { refusals[host.id] = it }
                }
            }
            if (bare) {
                if (lone != null) NoRow(page, lone, lone.id in away, lone.id in reading, query, filter)
                else PlaceState(if (query.isEmpty() && hosts.any { it.id in reading }) PlaceState.Reading else PlaceState.Empty, "", tag = "list-place", failed = "",
                    empty = if (query.isEmpty() && filter == "all") PlaceWords(t(R.string.home_no_work), action = t(R.string.new_work), icon = G.FolderOpen) { fleet.newWork() }
                        else nothing(query, filter))
            }
        }
        if (foot != null) WayBackFoot(foot, back)
    }
}

/** What the line of the computers goes by in the list. */
private const val NETWORK = "network"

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
 * hit, and once it is over the list is where it was. Another choice of what the list is [of] begins at its top, and so does one whose drawers were looked at [anew]. */
@Composable
internal fun Stays(state: LazyListState, query: String, of: String, first: String?, anew: Boolean = false) {
    val top = remember { arrayOf(first) }
    var chosen by rememberSaveable { mutableStateOf(of) }
    var looked by rememberSaveable { mutableStateOf("") }
    var before by rememberSaveable { mutableStateOf<List<Int>?>(null) }
    SideEffect {
        if (chosen != of || anew) {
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

/** Why something was not done, among the rows. */
@Composable
private fun WhyNot(words: String) =
    NameText(words, Modifier.fillMaxWidth().padding(start = ListSize.words, end = Measure.margin, top = 4.dp, bottom = 4.dp), color = ink.danger, style = Type.second)

/** What the computer said when its workspaces could not be read or changed, and once more. [named]: it says which computer that is. */
@Composable
private fun Problem(host: Computer, named: Boolean) {
    val scope = rememberCoroutineScope()
    val words = host.projects.detail?.let { saidSentences(it) } ?: t(host.projects.failure ?: R.string.projects_check)
    Row(Modifier.fillMaxWidth().padding(start = Measure.margin), verticalAlignment = Alignment.CenterVertically) {
        NameText(if (named) visibleText(host.profile.name) + ": " + words else words, Modifier.weight(1f).padding(vertical = 8.dp), color = ink.danger, style = Type.second)
        Word(t(R.string.kit_try_again), "list-again") { scope.launch { host.projects.refresh(explicit = true) } }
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
private fun NoRow(page: ListPage, host: Computer, away: Boolean, reading: Boolean, query: String, filter: String) {
    val fleet = page.fleet
    val name = visibleText(host.profile.name)
    val scope = rememberCoroutineScope()
    val place = when {
        away && query.isEmpty() -> if (host.connecting) PlaceState.Dialing else PlaceState.Empty
        reading -> PlaceState.Reading
        query.isEmpty() && filter == "all" && host.interactive && host.projects.failure != null -> PlaceState.Failed
        else -> PlaceState.Empty
    }
    val words = when {
        query.isNotEmpty() -> nothing(query, filter)
        away -> awayWords(host, page.connect)
        !host.profile.isBridge -> PlaceWords(t(R.string.home_no_shell), action = t(R.string.home_new_shell), icon = G.SquareTerminal) {
            fleet.show(host)
            host.openShell()
        }
        filter != "all" -> nothing(query, filter)
        // Its page has every way to begin.
        else -> PlaceWords(t(R.string.home_no_work), action = t(R.string.new_work), icon = G.FolderOpen,
            second = if (host.conversations.able) t(R.string.home_resume) else null, onSecond = { fleet.resume(host) }) { fleet.newWork(host) }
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
    MainAction(t(if (host.connecting) host.awayWord else host.wayBack.words), tag = "connect-" + host.id, busy = host.connecting) {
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

/** New work on its way here that the list does not have yet, and what did not start. */
internal fun Computer.starts(fleet: Fleet, listing: ProjectListing): List<Starting> = fleet.starts.filter { start ->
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
        { home -> plain(home, sidebar, tabs) }, opening, trying = id in fleet.dialed && connecting, places = fleet.finds.places(id), repositories = fleet.finds.repositories(id),
        wrote = ::wrote, written = written)
}

/** When the person last wrote in a project there, by this phone's clock, and on a computer that does not tell it when they last looked at it: 0 where nothing says so. */
internal fun Computer.wrote(root: String): Long {
    val told = board.marks ?: return 0
    told.wrote?.let { return it.projects[root]?.wrote ?: 0 }
    return projects.listing.workspaces.filter { it.root == root }
        .maxOfOrNull { row -> (listOf(ListRow(workspace = row.id)) + row.terminals.map { ListRow(terminal = it) }).maxOf { told.touched[it] ?: 0 } } ?: 0
}

/** The same of all that is there, also in no project. */
internal val Computer.written: Long get() = board.marks.let { told ->
    told?.wrote?.run { (projects.values + workspaces.values + terminals.values).maxOfOrNull { it.wrote } ?: 0 } ?: told?.touched?.values?.maxOrNull() ?: 0
}

internal fun Computer.tabs(say: (String) -> String) = sessions.values.filterNot { it.closing }.associate { it.id to it.tab(say) }

/** What a Terminal is as the list tells it, in this phone's words. */
private fun Session.tab(say: (String) -> String): Tab =
    Tab.told(shownFacts, signal, visibleText(tabTitle), say.takeIf { id in host.sidebar.chats }, ended, id in host.sidebar.unseen, plan, wasThere) { line ->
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
