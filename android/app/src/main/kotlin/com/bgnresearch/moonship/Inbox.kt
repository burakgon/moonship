package com.bgnresearch.moonship

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Inbox: what waits for the person on every computer, then what happened there. A press goes to where it can be answered. */
@Composable
internal fun InboxPage(fleet: Fleet) {
    // One that is reached over SSH alone tells nothing of its agents.
    val hosts = fleet.saved.filter { it.profile.isBridge }
    // The computer whose news alone it shows. The number on its place is of all of them, so what the list of agents is of changes nothing here.
    var only by rememberSaveable { mutableStateOf<String?>(null) }
    val chosen = hosts.firstOrNull { it.id == only }
    val shown = if (chosen == null) hosts else listOf(chosen)
    val lone = shown.singleOrNull()
    val away = buildSet { for (host in shown) key(host.id) { if (isAway(host)) add(host.id) } }
    val awaited = buildSet { for (host in shown) key(host.id) { if (isAwaited(host)) add(host.id) } }
    val words = inboxWords()
    val rows = shown.filter { it.id !in awaited }.flatMap { it.inboxRows(fleet, words) }
    val (waiting, happened) = InboxRow.arranged(rows)
    val back = waysBack(fleet)
    var usage by rememberSaveable { mutableStateOf<String?>(null) }
    val ways = InboxWays(fleet, LocalContext.current, rememberCoroutineScope(), words, back) { usage = it.id }
    Reads(fleet)
    Column(Modifier.fillMaxSize().testTag("inbox-page")) {
        val gone = lone?.takeIf { it.id in away }
        Head(hosts, shown, chosen, gone) { only = it }
        val foot = gone?.takeIf { rows.isNotEmpty() }
        // Where one waits for another that is away as well, only that one has a line.
        val lines = shown.filter { if (it.id in away) lone == null && it.awaits?.id !in away else it.board.noticeBook.fails && (lone == null || rows.isNotEmpty()) }
        val state = rememberLazyListState()
        val open = remember { OpenRow() }
        BackHandler(open.key != null) { open.close() }
        LaunchedEffect(state) { state.interactionSource.interactions.collect { if (it is DragInteraction.Start) open.close() } }
        Stays(state, query = "", of = chosen?.id.orEmpty(), first = (waiting.firstOrNull() ?: happened.firstOrNull())?.key)
        // No row here sleeps until a time.
        val page = ListPage(fleet, LocalFrame.current.panes, minutes(), open, searching = false, at = { "" }, connect = back)
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val place: @Composable () -> Unit = { NoNews(shown, lone, away, awaited, back, fleet::openUpdates) }
            if (rows.isEmpty() && lines.isEmpty()) place()
            else LazyColumn(Modifier.fillMaxSize().then(if (foot == null) Modifier.toEnd() else Modifier).testTag("inbox-list"), state,
                contentPadding = PaddingValues(bottom = if (foot != null) FOOT_FADE else 12.dp + LocalEnd.current)) {
                val several = hosts.size > 1 && chosen == null
                part(page, ways, R.string.inbox_waiting, waiting, away, several)
                part(page, ways, R.string.inbox_happened, happened, away, several)
                items(lines, key = { "line/" + it.id }, contentType = { "line" }) { host ->
                    ComputerNet(host, host.id in away, "inbox", back) { host.board.noticeBook.tryAgain() }
                }
                if (rows.isEmpty()) item("place") { Box(Modifier.fillParentMaxHeight(.75f)) { place() } }
            }
        }
        if (foot != null) WayBackFoot(foot, back)
    }
    fleet.lookup(usage.orEmpty())?.let { UsageSheet(it) { usage = null } }
}

/** The Inbox's name, whose news it holds where that is one computer's alone, and what all of it can be marked as. [gone] is that one while it is away. */
@Composable
private fun Head(hosts: List<Computer>, shown: List<Computer>, chosen: Computer?, gone: Computer?, choose: (String?) -> Unit) {
    val name = chosen?.takeIf { hosts.size > 1 }?.let { visibleText(it.profile.name) }
    val state = gone?.let { t(it.awayWord) }
    PageHead(t(R.string.tab_inbox), subtitle = if (name != null && state != null) t(R.string.home_filtered, name, state) else name ?: state, tag = "inbox") {
        PageMenu("inbox-more") {
            group {
                item(t(R.string.bell_read_all), G.CheckCheck, "inbox-read-all", enabled = shown.any { it.board.able && it.board.noticeBook.fresh }) {
                    for (host in shown) if (host.board.able) host.board.noticeBook.markAllRead()
                }
            }
            if (hosts.size > 1) group {
                item(t(R.string.list_all_computers), tag = "inbox-computer-all", chosen = chosen == null) { choose(null) }
                for (host in hosts) item(visibleText(host.profile.name), tag = "inbox-computer-${host.id}", chosen = host === chosen,
                    note = if (host.interactive) null else t(host.awayWord)) { choose(host.id) }
            }
        }
    }
}

/** What the Inbox reads while it is seen, once a minute. How a pull request or a task stands changes with no notification. */
@Composable
private fun Reads(fleet: Fleet) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val boards = fleet.saved.filter { it.board.able }.map { it.connectionId }
    LaunchedEffect(boards) {
        if (boards.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                for (host in fleet.saved) if (host.board.able) {
                    host.board.noticeBook.readNotices()
                    host.board.noticeBook.readFacts()
                }
                delay(60_000)
            }
        }
    }
}

/** Whether [host] is there and what its rows are made of has not come: its agents and its notifications. They come into the list together then, so
 * that no row steps in between others under the finger. What takes long is not waited for: who waits is seen without its notification too. */
@Composable
private fun isAwaited(host: Computer): Boolean {
    val reading = isReading(host)
    val notices = host.board.noticeBook
    val due = host.board.able && notices.news == null && !notices.failed
    var long by remember { mutableStateOf(false) }
    LaunchedEffect(due) {
        if (due) delay(1_500)
        long = due
    }
    return reading || due && !long
}

/** The page where no computer has a row to show: each reason in its own words. */
@Composable
private fun NoNews(shown: List<Computer>, lone: Computer?, away: Set<String>, awaited: Set<String>, back: (Computer) -> Unit, update: (Computer) -> Unit) {
    fun stands(host: Computer): PlaceState {
        val notices = host.board.noticeBook
        val tells = host.board.marks != null
        return if (host.id in awaited) PlaceState.Reading else inboxPlace(here = host.id !in away, host.connecting,
            // One that is there and tells of no list has a Moonship too old for one. Before it was reached that is not known.
            lists = if (tells) true else if (host.online) false else null, read = notices.news != null, notices.fails, rows = false,
            bare = !tells && host.online && host.sidebar.ordered.isEmpty())
    }
    // Each of several that is away or did not answer has a line that says so.
    val here = if (lone != null) shown else shown.filter { it.id !in away && !it.board.noticeBook.fails }
    if (here.isEmpty() && shown.isNotEmpty()) return
    val place = PlaceState.of(here.map(::stands))
    val none = t(R.string.inbox_none)
    val old = here.firstOrNull()?.let { t(R.string.inbox_update, visibleText(it.profile.name)) }
    PlaceState(if (place == PlaceState.Offline) PlaceState.Empty else place, visibleText(lone?.profile?.name.orEmpty()), tag = "inbox-place",
        retry = { lone?.board?.noticeBook?.tryAgain() }, failed = t(R.string.inbox_no_answer, visibleText(lone?.profile?.name.orEmpty())),
        old = PlaceWords(none, old, t(R.string.updates_way), G.Bell) { update(here.first()) },
        empty = if (place == PlaceState.Offline && lone != null) awayWords(lone, back) else PlaceWords(none, t(R.string.inbox_about), icon = G.Bell))
}

/** What stands between the person and one of the computers of a list: it is [away], or it did not answer; and what to do about it. [place] is what its tags begin with,
 * and [again] asks once more. */
@Composable
internal fun ComputerNet(host: Computer, away: Boolean, place: String, back: (Computer) -> Unit, again: () -> Unit) {
    val name = visibleText(host.profile.name)
    val at = Modifier.padding(horizontal = Measure.margin, vertical = 4.dp)
    val way = host.wayBack
    if (!away) NetLine(Net.Failed, t(R.string.inbox_no_answer, name), at, "$place-failed-" + host.id, t(R.string.kit_try_again), onAction = again)
    else if (host.connecting) NetLine(Net.Dialing, t(if (host.renews) R.string.updates_on else R.string.kit_dialing, name), at, "$place-away-" + host.id)
    else NetLine(if (way == WayBack.Connect) Net.Offline else Net.NeedsYou, t(R.string.kit_offline, name), at, "$place-away-" + host.id, t(way.words)) { back(host) }
}

/** One part of the list under its name, where it has a row. [several]: the rows are of more than one computer, so each says of which. */
private fun LazyListScope.part(page: ListPage, ways: InboxWays, title: Int, rows: List<InboxRow>, away: Set<String>, several: Boolean) {
    if (rows.isEmpty()) return
    item("title/$title", "title") { Box(if (prefs.reduceMotion) Modifier else Modifier.animateItem()) { SectionTitle(t(title)) } }
    items(rows, key = { it.key }, contentType = { "row" }) { row ->
        val host = page.fleet.lookup(row.host)
        Box(if (prefs.reduceMotion) Modifier else Modifier.animateItem()) { if (host != null) NewsLine(page, ways, host, row, row.host in away, several) }
    }
}

/** A row as it stands in the list: the mark of whose it is, its name with where it is, what it says, and at its end how it stands and since when.
 * What is not read yet is said the louder. */
@Composable
private fun NewsLine(page: ListPage, ways: InboxWays, host: Computer, row: InboxRow, gone: Boolean, several: Boolean) {
    val fresh = row.unread.isNotEmpty()
    val place = listOfNotNull(row.place, if (several) visibleText(host.profile.name) else null).filter { it.isNotEmpty() }.joinToString(" · ")
    val line = row.line.words(page.now)
    val told = listOfNotNull(if (fresh) t(R.string.inbox_unread) else null, row.aloud ?: row.title, place, if (row.state == 0) null else t(row.state), line,
        agoSpoken(row.since, page.now), if (row.muted) t(R.string.list_muted_mark) else null).filter { it.isNotEmpty() }.joinToString(", ")
    val large = largeText
    val notices = host.board.noticeBook
    val blue = Brand.blue
    val read = { notices.mark(row.unread, read = true) }
    RowFrame(page, row.key, "inbox-row-" + row.id, told, high = ListSize.tall, lit = lit(page, host, row), faded = if (gone) AWAY else 1f,
        press = { ways.open(host, row) }, menu = markRows(host, row), swipe = {
            if (!fresh || !host.board.able) RowSwipe(null, emptyList())
            else RowSwipe({ read() }, listOf(SwipeAct(R.string.inbox_read, G.Check, blue, "inbox-read", read)), R.string.inbox_read, blue, stays = true)
        }, mark = {
            when (val mark = row.mark) {
                is InboxRow.Mark.Maker -> MakerMark(mark.maker, ListSize.mark, ink.muted)
                is InboxRow.Mark.Icon -> Glyph(mark.glyph, tint = ink.muted, size = ListSize.mark)
            }
        }) {
        val style = if (fresh) ListType.name.copy(fontWeight = FontWeight.SemiBold) else ListType.name
        RowWords(style, { laid -> RowName(row.title, 0, if (fresh) ink.text else ink.muted, laid, style) }, before = {
            if (row.apart) Glyph(G.GitBranch, tint = if (fresh) ink.muted else ink.quiet, size = 13.dp.grown())
        }, after = {
            if (row.muted) Glyph(G.BellOff, tint = ink.quiet, size = 13.dp.grown())
        }, beside = { if (!large && place.isNotEmpty()) Text(place, color = ink.quiet, style = ListType.line, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            holds = true, end = { StatusGlyph(Status.of(row.sign), if (row.past) Modifier.ofThePast(ink.quiet) else Modifier, size = 20.dp.grown()) }, line = {
                Column {
                    // Beside words this large it has no room, so it has a line of its own.
                    if (large && place.isNotEmpty()) Text(place, color = ink.quiet, style = ListType.line, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (line.isNotEmpty()) Text(line, color = if (row.waits) lineInk(row.sign) else ink.muted, style = ListType.line, maxLines = if (large) 2 else 1,
                        overflow = TextOverflow.Ellipsis)
                }
            }, age = { if (row.since != null) Text(agoShort(row.since, page.now), color = ink.quiet, style = ListType.age, maxLines = 1, softWrap = false) })
    }
}

/** A sign that says how it was: its shape alone, without the colour of what holds now. */
private fun Modifier.ofThePast(tint: Color) = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(tint, blendMode = BlendMode.SrcIn)
}

/** What a row can be marked as: read while something of it is not, and else not read again, where its computer keeps that. */
private fun markRows(host: Computer, row: InboxRow): (MenuRows.() -> Unit)? {
    val fresh = row.unread.isNotEmpty()
    if (!host.board.able || !fresh && row.again == null) return null
    val notices = host.board.noticeBook
    return {
        group {
            if (fresh) item(t(R.string.bell_mark_read), G.Check, "inbox-mark-read") { notices.mark(row.unread, read = true) }
            else item(t(R.string.bell_mark_unread), G.CircleDot, "inbox-mark-unread") { notices.mark(listOfNotNull(row.again), read = false) }
        }
    }
}

/** Whether a row is of what is open beside the list: a tab only while no page lies over it. */
private fun lit(page: ListPage, host: Computer, row: InboxRow): Boolean {
    if (!page.beside) return false
    val fleet = page.fleet
    return when (val goes = row.goes) {
        is InboxRow.Goes.Tab -> fleet.selected === host && host.selected == goes.terminal && fleet.below == null
        is InboxRow.Goes.Pull -> fleet.shows(PullPage.subject(host, goes.of, goes.number))
        is InboxRow.Goes.Task -> goes.id != null && fleet.shows(TaskPage.subject(host, goes.id))
        else -> false
    }
}

/** Where the rows lead: to where they can be answered. What a row told is read then. */
private class InboxWays(private val fleet: Fleet, private val context: Context, private val scope: CoroutineScope, private val words: InboxWords,
    private val back: (Computer) -> Unit, private val usage: (Computer) -> Unit) {
    fun open(host: Computer, row: InboxRow) {
        val goes = row.goes
        // A page of the web is there while the computer is not. All else opens while that is reached, as from the list.
        if (goes !is InboxRow.Goes.Page && !host.leads(back)) return
        if (host.board.able) host.board.noticeBook.mark(row.unread, read = true)
        else if (host.connecting) host.scope.launch {
            // It is read already, and the computer is told so once it is there.
            host.arrives()
            if (host.board.able) host.board.noticeBook.mark(row.unread, read = true)
        }
        when (goes) {
            is InboxRow.Goes.Tab -> fleet.show(host, goes.terminal)
            is InboxRow.Goes.Workspace -> host.workspace(goes.id)?.let { host.projects.activate(fleet, it) } ?: say(R.string.inbox_gone)
            is InboxRow.Goes.Coming -> host.projects.listing.coming.firstOrNull { it.id == goes.id }?.let { fleet.open(it, host) }
                ?: host.workspace(goes.id)?.let { host.projects.activate(fleet, it) } ?: say(R.string.inbox_gone)
            is InboxRow.Goes.Pull -> host.workspace(goes.workspace)?.let { fleet.openRow(PullPage(host, it, goes.number, goes.of, goes.link)) } ?: context.openOut(goes.link)
            is InboxRow.Goes.Page -> context.openOut(goes.link)
            is InboxRow.Goes.Task -> if (goes.id != null) fleet.openRow(TaskPage(host, goes.id)) else find(host, goes.name)
            InboxRow.Goes.Usage -> {
                usage(host)
                if (host.agentProfiles != null) scope.launch {
                    host.arrives()
                    host.readPlans()
                }
            }
            InboxRow.Goes.Gone -> say(R.string.inbox_gone)
            InboxRow.Goes.Nowhere -> Unit
        }
    }

    /** A task that is known by its name alone: its computer's tasks were not read since it came. */
    private fun find(host: Computer, name: String) {
        val book = host.schedule
        val spot = fleet.spot
        scope.launch {
            host.arrives()
            val told = book.fetch()
            // Left meanwhile: nothing is taken from under the person.
            if (fleet.spot != spot) return@launch
            val id = book.tasks?.firstOrNull { it.text("name") == name }?.text("id")
            when {
                id != null -> fleet.openRow(TaskPage(host, id))
                told -> say(R.string.task_missing)
                else -> ListFoot.say(book.refused?.let(words.sentences) ?: words.own(R.string.inbox_no_answer, arrayOf(visibleText(host.profile.name))), null, failed = true)
            }
        }
    }

    private fun Computer.workspace(id: String) = projects.listing.workspaces.firstOrNull { it.id == id }
    private fun say(key: Int) = ListFoot.say(words.own(key, emptyArray()), null)
}

/** What the rows are said in, in this phone's language. */
@Composable
private fun inboxWords() = InboxWords(appWords(), engineSays(), inThisLanguage { sentences(it) })

/** What the Inbox shows of this computer, from what it told last. */
private fun Computer.inboxRows(fleet: Fleet, words: InboxWords): List<InboxRow> {
    val plans = board.marks?.plans.orEmpty()
    val agents = stock(fleet, words.say, here = true, lost = false).blocks().flatMap { block ->
        val project = visibleText(block.name)
        block.entries.flatMap { entry ->
            entry.agents.map { InboxComputer.Agent(it.terminal, it.maker, it.name, project, it.line, it.signal, it.since, plans[it.terminal], entry.workspace.apart) } +
                entry.helpers.map { InboxComputer.Agent(it.terminal, it.maker, it.name, project, it.line, it.signal, it.since, plans[it.terminal]) }
        }
    }
    val listing = projects.listing.workspaces
    return InboxComputer(id, words, now = System.currentTimeMillis() / 1000, ahead = clockOffset ?: 0L, board.noticeBook.news ?: InboxNews(), agents,
        tabs = sessions.values.filterNot { it.closing }.map { it.id }.toSet(), unseen = sidebar.unseen,
        workspaces = listing.associate { row ->
            row.id to InboxComputer.Place(visibleText(row.project), visibleText(row.displayName), row.apart, row.repositories.associate { it.name to it.id })
        },
        projects = listing.associate { it.root to visibleText(it.project) }, coming = projects.listing.coming.mapTo(HashSet()) { it.id },
        pulls = board.pulls.keys.mapNotNull { of -> board.pull(of)?.let { of to it } }.toMap(),
        tasks = schedule.tasks?.let { InboxComputer.Read(it, schedule.clock.now) }, mutes = board.noticeBook::mutes).rows()
}
