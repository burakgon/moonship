package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.kit.FootEdge
import com.bgnresearch.moonship.kit.LocalAtRoot
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.LocalFootEdge
import com.bgnresearch.moonship.kit.LocalGround
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NoticeSlot
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.overFoot

/** The app's window: the places in a bar or a rail, the list of the one that is chosen, what is open, and what the app has to say
 * in passing.
 *
 * [FramePlan] says which of them are seen and how wide they are. Where each stands in the tree is the same on every size of window, so
 * that what a page remembers is still there after the device was folded, opened or turned. */
@Composable
internal fun ClientWindow(fleet: Fleet, unlock: () -> Unit) {
    val error by fleet.app.storageError.collectAsStateWithLifecycle()
    val plan = if (fleet.saved.isEmpty()) FramePlan() else framePlan(fleet.alone)
    SideEffect { fleet.frame = plan }
    // Before everything that a page brings: what is composed later is asked first, so a page can keep its own way back.
    BackHandler(!fleet.locked && fleet.backs) { fleet.back() }
    // Over the lock too, which takes the pages away for a while.
    val kept = rememberSaveableStateHolder()
    Forget(kept, fleet)
    val list = remember { FootEdge() }
    val work = remember { FootEdge() }
    if (!fleet.locked) {
        for (computer in fleet.saved) key(computer) { Watched(fleet, computer) }
        UnreadWatch(fleet)
    }
    Box(Modifier.fillMaxSize().background(ink.base)) {
        when {
            fleet.locked -> Whole(work) { Locked(unlock) }
            !fleet.loaded && !error -> Whole(work) { CircularProgressIndicator(Modifier.align(Alignment.Center)) }
            else -> Column(Modifier.fillMaxSize()) {
                val top = WindowInsets.safeDrawing.only(WindowInsetsSides.Top)
                if (error) Box(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
                    ErrorNote(t(R.string.storage_error)) { fleet.app.readProfiles() }
                }
                if (fleet.loaded) Places(fleet, plan, kept, list, work, Modifier.weight(1f).then(if (error) Modifier.consumeWindowInsets(top) else Modifier))
            }
        }
        FrameNews(fleet)
        if (!fleet.locked) fleet.handed?.let { HandingQuestion(fleet, it) }
        if (!fleet.locked) NetworkQuestion(fleet)
        val full = fleet.selected?.let { it.fullScreen && fleet.tab.holdsWork } == true
        val ofList = fleet.notices.shown?.ofList == true && plan.panes && !plan.away && !full
        NoticeSlot(fleet.notices, Modifier.overFoot(if (ofList || work.pane.isEmpty) list else work, spare = if (full) Measure.target else 0.dp))
        FilmInSmall(fleet.app, fleet.locked)
    }
}

/** How the window is divided now, by its size without the keyboard. [away]: the list was put away from what is open. */
@Composable
private fun framePlan(away: Boolean): FramePlan {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize
    val fold = LocalFold.current?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL && it.isSeparating }?.bounds
    val bars = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    val direction = LocalLayoutDirection.current
    val left = bars.getLeft(density, direction)
    val right = bars.getRight(density, direction)
    return remember(window, density, fold, left, right, away) {
        with(density) {
            FramePlan.of((window.width - left - right).toDp(), window.height.toDp(), fold?.let { (it.left - left).toDp().value..(it.right - left).toDp().value }, away)
        }
    }
}

/** What each computer's rows and tabs are called, read while the app is seen, and what comes of a clone that one waits for there. */
@Composable
private fun Watched(fleet: Fleet, computer: Computer) {
    if (!computer.profile.isBridge || !computer.interactive) return
    val sidebar = computer.sidebar
    LaunchedEffect(computer.bridge, sidebar.projectsRevision, sidebar.ordered) { computer.projects.refresh() }
    LaunchedEffect(computer.connectionId) { computer.lookForDevices() }
    WatchSessionTitles(computer)
    WatchClones(fleet, computer)
}

/** Lets go of what the screen of a page remembered once that page is closed; also of what was open before the app was ended. */
@Composable
private fun Forget(kept: SaveableStateHolder, fleet: Fleet) {
    val open = fleet.pageKeys.map { pageKey(it) } + listOfNotNull(fleet.selected?.let(::sessionKey))
    var known by rememberSaveable { mutableStateOf(emptyList<String>()) }
    SideEffect {
        if (!fleet.loaded || known.toSet() == open.toSet()) return@SideEffect
        known.filter { it !in open }.forEach(kept::removeState)
        known = open
    }
}

private fun pageKey(key: Long) = "page/$key"
private fun sessionKey(host: Computer) = "session/" + host.id

/** One thing alone, clear of the system's bars and the keyboard. */
@Composable
private fun Whole(edge: FootEdge, content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit) {
    DisposableEffect(edge) { onDispose { edge.pane = Rect.Zero } }
    Box(Modifier.fillMaxSize().safeDrawingPadding().onGloballyPositioned { edge.pane = it.boundsInWindow() }, content = content)
}

@Composable
private fun Places(fleet: Fleet, plan: FramePlan, kept: SaveableStateHolder, listEdge: FootEdge, workEdge: FootEdge, modifier: Modifier) {
    val place = fleet.tab
    val page = fleet.pageEntry
    val sheet = fleet.sheetEntry
    val host = fleet.selected?.takeIf { place.holdsWork }
    val open = page != null || host != null
    // It has the whole window, whatever else there would be room for.
    val whole = page?.page?.covers == true || host?.fullScreen == true
    val lists = if (plan.panes) !whole && !plan.away else !open
    // A form is a sheet where one thing is seen at a time. Beside the list it has the work's place, or a column of its own.
    val form = sheet?.takeIf { it.page.form && plan.panes && !whole }
    // Without a tab there is nothing for the column to show, and no sign that would put it away.
    val third = plan.third && !whole && page == null && host?.selectedSession != null && (form != null || fleet.panelOpen)
    val front = if (form != null && !third) form else page
    // A Split shown whole is cut where the device folds, by where it stands in the window: it would be cut anew, and its programs told, in each picture of the way.
    val slides = plan.panes && !whole && front == null && host != null && !prefs.reduceMotion && !(LocalFold.current != null && host.group.let { it != null && it.ids.size > 1 })
    val hand = listOf(fleet.listAway, fleet.panelOpen)
    val before = share(lists, hand, slides)
    val after = share(third, hand, slides)
    // The column goes with the width it had, also where there is no room for one any more.
    val side = remember { arrayOf(0.dp) }
    if (third) side[0] = plan.side
    // Where the person writes. The keyboard takes its room there and from a list, but a Terminal is not made lower, and its program
    // told to draw itself anew, because somebody looks for a row beside it.
    var writing by remember { mutableStateOf(true) }
    CompositionLocalProvider(LocalFrame provides plan, LocalPartsMove provides (before.moves || after.moves)) {
        Column(modifier.fillMaxWidth()) {
            Row(Modifier.weight(1f).fillMaxWidth().then(if (plan.panes) Modifier.testTag("wide") else Modifier)) {
                if (before.seen) Row(if (plan.panes) Modifier.comes(before, atStart = true) else Modifier.weight(1f)) {
                    val ground = if (plan.panes) Plane.beside else ink.base
                    val bars = WindowInsets.systemBars.union(WindowInsets.displayCutout)
                    if (plan.rail) PlacesRail(fleet, Modifier.background(ground).windowInsetsPadding(bars.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical)))
                    val width = if (plan.panes) Modifier.width(plan.list) else Modifier.weight(1f)
                    // Under a list the bar has the system's own; over the keyboard there is neither.
                    val last = plan.rail || !barred(fleet, open)
                    val bottom = if (last) WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom) else WindowInsets.ime.only(WindowInsetsSides.Bottom)
                    val sides = if (plan.panes) WindowInsets(0) else if (plan.rail) bars.only(WindowInsetsSides.End) else bars.only(WindowInsetsSides.Horizontal)
                    // A row that is swiped away leaves the list and not over the rail beside it.
                    Pane(listEdge, ground, width.clipToBounds().then(if (plan.panes) Modifier.edge() else Modifier),
                        bars.only(WindowInsetsSides.Top).union(sides).union(bottom), Modifier.onFocusChanged { if (it.hasFocus) writing = false }.testTag("home"), last) {
                        key(place) { kept.SaveableStateProvider("list/" + place.name) { PlaceList(fleet, plan.panes) } }
                    }
                    if (plan.gap > 0.dp) Spacer(Modifier.width(plan.gap))
                }
                if (plan.panes || open) {
                    val ground = when {
                        front?.page?.form == true -> ink.sheet
                        // The page of an answer lies on the ground of its chat.
                        front?.page is PageLarge -> chatGround()
                        front != null || host == null -> ink.base
                        else -> chatGround()
                    }
                    val bars = WindowInsets.systemBars.union(WindowInsets.displayCutout)
                    // What to choose is said in the middle of what is seen, whoever writes.
                    val all = if ((writing || front == null && host == null) && front?.page?.steady != true) WindowInsets.safeDrawing.union(bars) else bars
                    val insets = all.only(WindowInsetsSides.Vertical).union(Beside(all, before, after))
                    Pane(workEdge, ground, Modifier.weight(1f), insets, Modifier.onFocusChanged { if (it.hasFocus) writing = true }.testTag("work")) {
                        CompositionLocalProvider(LocalAtRoot provides (lists && host == null && !fleet.deep)) {
                            val shown = if (front != null) pageKey(front.key) else if (host != null) sessionKey(host) else "nothing"
                            key(shown) {
                                kept.SaveableStateProvider(shown) {
                                    if (front != null) { if (front === form) FormBeside(fleet, front.page) else PageScreen(fleet, front.page) }
                                    else if (host != null) Workspace(fleet, host)
                                    else NothingOpen(place)
                                }
                            }
                        }
                    }
                }
                if (after.seen && host != null) {
                    val bars = WindowInsets.safeDrawing.only(WindowInsetsSides.Vertical + WindowInsetsSides.End)
                    val ground = if (form != null) ink.sheet else ink.base
                    val edge = remember { FootEdge() }
                    Pane(edge, ground, Modifier.comes(after, atStart = false).width(side[0]).edge(atStart = true), bars, Modifier.onFocusChanged { if (it.hasFocus) writing = false }) {
                        if (form != null) key(form.key) { FormBeside(fleet, form.page) } else SidePanel(fleet, host, Modifier.fillMaxSize())
                    }
                }
            }
            if (barred(fleet, open) && !plan.rail) PlacesBar(fleet, Modifier.underKeyboard().windowInsetsPadding(
                WindowInsets.systemBars.union(WindowInsets.displayCutout).only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal)))
        }
    }
    val over = sheet?.takeIf { it !== form }
    if (over != null) key(over.key) { SheetScreen(fleet, over.page) }
    ListQuestions(fleet)
}

/** The places are seen with a list alone: what is open has the whole height. Before the first computer there are none. */
private fun barred(fleet: Fleet, open: Boolean) = !open && fleet.saved.isNotEmpty()

/** A part of the window: its ground goes up to the window's edges, what it holds keeps clear of the system's bars, of a cutout and of
 * the keyboard. It is the [last] thing down to the window's edge unless the places stand under it. TalkBack reads it to its end
 * before it goes to the next one, and not line by line across them. */
@Composable
private fun Pane(edge: FootEdge, ground: Color, modifier: Modifier, insets: WindowInsets, inside: Modifier, last: Boolean = true, content: @Composable () -> Unit) {
    DisposableEffect(edge) { onDispose { edge.pane = Rect.Zero } }
    val density = LocalDensity.current
    val bar = WindowInsets.systemBars.getBottom(density)
    val end = if (last) with(density) { bar.toDp() } else 0.dp
    Box(modifier.fillMaxHeight().background(ground).windowInsetsPadding(insets).consumeWindowInsets(WindowInsets.safeDrawing).then(inside)
        .semantics { isTraversalGroup = true }.onGloballyPositioned { edge.pane = it.boundsInWindow() }) {
        CompositionLocalProvider(LocalFootEdge provides edge, LocalGround provides ground, LocalEnd provides end, content = content)
    }
}

/** The line between two parts of the window. */
@Composable
private fun Modifier.edge(atStart: Boolean = false): Modifier {
    val line = ink.hairline
    return drawWithContent {
        drawContent()
        val pen = 1.dp.toPx()
        drawRect(line, Offset(if (atStart) 0f else size.width - pen, 0f), Size(pen, size.height))
    }
}

/** The soft face of the row whose work or page is open beside its list. In the light it is white on the list's ground, and darker than
 * that where the row stands in a white [card]. */
@Composable
internal fun Modifier.face(lit: Boolean, radius: Dp, card: Boolean = false): Modifier {
    val shape = RoundedCornerShape(radius)
    val raised = lit && !ink.dark && !card
    return then(if (raised) Modifier.shadow(2.dp, shape) else Modifier).clip(shape)
        .background(if (!lit) Color.Transparent else if (raised) Color.White else ink.text.copy(alpha = if (ink.dark) LIT else .07f))
}
private const val LIT = .12f

/** The colour of a lit row in a list, for what covers the ground it lies on. */
internal val litPlane: Color @Composable get() = if (ink.dark) ink.text.copy(alpha = LIT).compositeOver(Plane.ground) else Color.White

/** The same for a row that opens a page: lit while that page, or one gone to from it, stands beside the list. [subject] is the page's
 * own name of what it shows. */
@Composable
internal fun Modifier.openBeside(subject: Any, radius: Dp = 12.dp, card: Boolean = false): Modifier {
    val lit = LocalFrame.current.panes && LocalFleet.current.shows(subject)
    return face(lit, radius, card).semantics { if (lit) selected = true }
}

/** The list of the place that is chosen. [beside] is whether what a row opens stands next to it. */
@Composable
private fun PlaceList(fleet: Fleet, beside: Boolean) {
    when (fleet.tab) {
        HomeTab.Agents -> Home(fleet, beside)
        HomeTab.Inbox -> InboxPage(fleet)
        HomeTab.Tasks -> fleet.taskList?.let { page -> CompositionLocalProvider(LocalAsTab provides true) { PageScreen(fleet, page) } }
        HomeTab.More -> MorePage(fleet, beside)
    }
}

/** Beside a list, before a row is chosen: what to do. */
@Composable
private fun NothingOpen(place: HomeTab) {
    val words = when (place) {
        HomeTab.Agents, HomeTab.Inbox -> R.string.wide_choose
        HomeTab.Tasks -> R.string.frame_choose_task
        HomeTab.More -> R.string.frame_choose_row
    }
    Column(Modifier.fillMaxSize().padding(32.dp).testTag("nothing-open"), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically)) {
        Glyph(place.glyph, tint = ink.quiet, size = 32.dp)
        Text(t(words), color = ink.muted, style = Type.row, textAlign = TextAlign.Center)
    }
}
