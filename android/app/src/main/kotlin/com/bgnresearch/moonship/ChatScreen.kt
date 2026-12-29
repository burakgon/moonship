package com.bgnresearch.moonship

import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.media
import com.bgnresearch.moonship.bridge.ChatKin
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.rememberHand
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** The reading column: lines of about seventy characters, centred on a wide screen; it grows with the text. */
internal val chatColumn: Dp
    @Composable get() = 600.dp * LocalDensity.current.fontScale.coerceIn(1f, 1.6f)

/** A tab whose Terminal holds a chat, drawn as the chat (CONTRACT §5). */
@Composable
internal fun ChatScreen(state: WorkspaceState, session: Session, room: ChatRoom, modifier: Modifier = Modifier) {
    val host = room.host
    Attached(room)
    val activity = LocalActivity.current
    // A sound goes on through a turn of the phone, and not where nobody looks at its chat.
    DisposableEffect(room) { onDispose { if (activity?.isChangingConfigurations != true) room.plays.leaves() } }
    val working = room.state?.working == true
    val shows = prefs.shows
    val stand = room.stand
    val turns = room.turns
    val laid = remember(room) { ChatRows() }
    val now = room.state?.now?.let { it.item.orEmpty() }
    // What a copy asked may be answered long since.
    val asks = room.state?.phase == "asking" && !room.kept.shows
    val leftOff = room.leftOff.after
    val rows = remember(room.items, room.more, room.floor, room.opened.toMap(), working, shows, turns.left, turns.rests, now, asks, leftOff) {
        fun rows(): List<ChatRow> {
            val items = begun(room.items, room.more, room.floor)
            val rows = laid.of(items, room.opened.toMap(), working, shows, room.floor.takeIf { room.more }, turns.left, turns.rests, now, asks)
            return laid.shown(rows, leftOff?.over(rows, items))
        }
        val rows = rows()
        // A turn folds as it ends. Where somebody reads in it, it stays open until they fold it.
        val folds = stand.reads?.takeIf { rows.holding(it) < 0 }?.let { room.line.item(it.drop(1))?.turn }?.takeIf { room.line.item(it)?.json?.has("end") == true }
        if (folds == null || folds in room.opened) rows else {
            room.opened[folds] = true
            rows()
        }
    }
    // One that stays open so may lack what came before the conversation did.
    LaunchedEffect(room, room.opened.toMap()) { turns.complete() }
    // Of what this phone kept of it nobody knows what the agent does now.
    val last = if (room.kept.shows) null else lastLine(room.state, goingWords(room.inTerminal.going.takeUnless { it == "new" && room.beginsAnew }), rows.firstOrNull(), beside = room.going.helpers().isNotEmpty(), tells = room.hello?.tellsNow == true)
    // What waits stands at the end: the next few of it, and the next alone where there is little room.
    val up = keyboardUp()
    val waiting = room.waitRows(if (up || shortWindow()) 1 else 3)
    val list = remember(stand) {
        val at = stand.place?.let(rows::holding) ?: -1
        if (at < 0) stand.arrives()
        if (at < 0) LazyListState() else LazyListState(at + waiting.size + (if (room.went != null) 1 else 0) + (if (last != null) 1 else 0) + if (stand.top.row != null) 1 else 0, stand.under)
    }
    val hand = rememberHand(list)
    val held = hand.load != null
    val queue = rememberQueue(room, hand)
    val waits = queue.shown(waiting)
    val cloning = room.state?.clone
    val moved = room.went
    SideEffect { queue.composed(waiting, waits) }
    val put = if (room.outer == null) host.putOf(room.terminal, System.currentTimeMillis() / 1000) else null
    val ahead = waits.size + (if (put != null) 1 else 0) + (if (moved != null) 1 else 0) + if (last != null) 1 else 0
    val density = LocalDensity.current
    val slack = with(density) { 48.dp.roundToPx() }
    // What one said stands at the top while it is answered. The space under the last row is the list's first item then.
    val top = remember(list) { TopHold(list, stand.top, with(density) { ENDS.roundToPx() }) }
    val atEnd by remember(top) { derivedStateOf { top.near(slack) } }
    // What waits for the end is in sight there: the way to it would lie over that, and lead nowhere else.
    val nearEnd by remember(top, waits.size) { derivedStateOf { list.firstVisibleItemIndex < waits.size + top.spaces } }
    // What this phone keeps of the conversation is not written while somebody moves it.
    LaunchedEffect(list) { try { snapshotFlow { list.isScrollInProgress }.collect { room.kept.moves = it } } finally { room.kept.moves = false } }
    // The end is followed until someone scrolls up, and again once they are back at it. Rows that come end nothing.
    LifecycleStartEffect(stand) {
        stand.comes()
        // Its line may be another one than the room was ready on.
        room.leftOff.comes(room.items, room.line.ready)
        onStopOrDispose {
            stand.leaves()
            // The app is away, or something else stands where the chat did.
            room.leftOff.leaves(room.items, sleeps = !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED))
        }
    }
    val told = saidThere()
    val marks = remember(room, told) {
        ChatMarks(live = { row ->
            when {
                row is ChatRow.Words && row.item.grows -> row.copy(item = room.live(row.item))
                row is ChatRow.Thought && row.item.grows -> row.copy(item = room.live(row.item))
                else -> row
            }
        }, lights = { room.lights }, aloud = { room.aloud }) { row ->
            // Of a thought that is folded nobody sees that it is marked.
            if (row is ChatRow.Thought && room.opened[row.item.id] != true) emptyList() else ChatPiece.of(row, told) }
    }
    SideEffect {
        marks.has(rows)
        stand.next = { key -> rows.getOrNull(rows.indexOfFirst { it.key == key } - 1)?.key }
    }
    val agent = room.agentName()
    val marking = rememberMarking(marks, list, quotes = if (!room.writes || room.over) null else ({
        val said = marks.row as? ChatRow.Said
        room.writing.quote(if (said == null) agent else (said.item.json.opt("by") as? String)?.takeIf { it.isNotEmpty() && it != "Terminal" } ?: YOU, marks.copied)
        marks.clear()
    })) { host.notice = it }
    val all by rememberUpdatedState(rows to ahead)
    LaunchedEffect(list) {
        // Folded or turned meanwhile, the screen has the row in other lines: as much of it as before lies under the edge.
        val first = snapshotFlow { list.layoutInfo }.first { it.viewportSize.width > 0 }
        val row = first.visibleItemsInfo.firstOrNull { it.key == stand.place }
        if (row != null && first.viewportSize.width != stand.wide && stand.high > 0 && !stand.top.holds) list.requestScrollToItem(row.index, stand.under * row.size / stand.high)
        snapshotFlow {
            val from = list.firstVisibleItemIndex
            // Who marks something reads there: the end is not followed until nothing is marked any more, and then only from where it is in sight.
            Triple(list.layoutInfo.visibleItemsInfo.filter { it.index >= from && it.key != SPACE }.map { ChatStand.Row(it.key.toString(), it.offset, it.size) },
                if (marks.stands) null else top.end, list.layoutInfo.viewportSize.width)
        }.collect { (sight, end, wide) ->
            if (marks.stands) stand.follows = false
            stand.sees(sight, end, slack, wide) { key -> all.first.any { it.key == key } }
        }
    }
    // The files that the answers in sight name, and those as far again from it, are asked for while somebody looks.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(room, list, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            try {
                snapshotFlow {
                    val seen = list.layoutInfo.visibleItemsInfo
                    val before = top.spaces
                    all.let { (rows, ahead) -> Triple(rows, (seen.firstOrNull()?.index ?: 0) - ahead - before, (seen.lastOrNull()?.index ?: -1) - ahead - before) }
                }.collect { (rows, first, last) ->
                    val many = last - first + 1
                    val near = rows.subList((first - many).coerceIn(0, rows.size), (last + many + 1).coerceIn(0, rows.size))
                    room.linked.near(near.mapNotNull { (it as? ChatRow.Words)?.item }, room.items.lastOrNull { it.kind == "turn" && !it.json.has("end") }?.id)
                }
            } finally { room.linked.near(emptyList(), null) }
        }
    }
    // Under a finger that holds a message nothing moves but what that makes room.
    fun toEnd() { if (stand.along && hand.load == null && !list.isScrollInProgress) list.requestScrollToItem(0) }
    val hold = remember(list) { ListHold(list, top) { stand.along } }
    /** The items of the list before the rows. */
    fun before() = ahead + top.spaces
    val sayings = room.writing.sayings + room.taken.sends
    val said = remember(room) { intArrayOf(if (rows.lastSaid() == null) 0 else sayings) }
    val sent = remember(room) { intArrayOf(if (rows.lastSaid() == null) 0 else room.writing.sayings) }
    val opensAtSaid = prefs.chatOpens == "said"
    // What is in it is known: from its program, or by what this phone kept of it.
    val known = room.ready || room.kept.shows
    // Before the rows that came are laid out, so that this is done once; what only grows stays at the end by itself, where the list stands there.
    DisposableEffect(rows, waits.size, put != null, moved != null, last != null, sayings, stand.visits, room.ready, known) {
        val stands = stand.top
        top.has(rows, ahead)
        // What one says is seen to go, wherever in the conversation one was reading; what had waited for its files takes nobody along who went to read since.
        val goes = said[0] != sayings && (!room.writing.waited || stand.reads == null)
        said[0] = sayings
        if (goes) {
            marks.clear()
            stands.says(room.writing.saying.takeIf { sent[0] != room.writing.sayings }, begins = rows.lastSaid() == null)
            // Where there is space for it under what stands at the top, that stays.
            if (stands.space == 0 || !top.near(0)) stands.clear()
            stand.follows = true
        }
        sent[0] = room.writing.sayings
        // Who went on to something else meanwhile is left there.
        val came = stands.came(rows, room.ready, room.items)?.takeIf { stand.follows && hand.rests }
        // It is opened, and what is in it is known: at its end, or at what one said last, with the answer under that; and there once more as its program told how it goes on, unless one reads
        // elsewhere by then.
        val again = stand.byCopy && room.ready && (stand.follows || stands.holds)
        if (again) stand.placed = 0
        val opens = stand.mayOpen() && known
        val at = if (opens && opensAtSaid && !asks && (stand.follows || again)) rows.lastSaid() else null
        if (opens && (at != null || !opensAtSaid || !room.more || asks || !stand.follows)) stand.opensHere()
        if (opens || room.ready) stand.byCopy = !room.ready
        when {
            came != null -> {
                // It is drawn where it was said, and goes to the top from there.
                stand.follows = false
                stands.stands(came, seen = true)
                top.begins()
                hold.keep(rows, before(), sure = true)
            }
            at != null -> {
                stand.follows = false
                stands.stands(at, seen = false)
                top.places()
            }
            stands.row == null -> toEnd()
            top.at < 0 -> {
                stands.clear()
                stand.follows = true
                toEnd()
            }
            stands.holds && !top.begins -> top.places()
            else -> {
                top.widens()
                hold.keep(rows, before(), sure = true)
            }
        }
        onDispose {}
    }
    val still = prefs.reduceMotion
    // It goes there once it is laid out.
    LaunchedEffect(top, stand.top.ways) { if (top.begins) top.glides(still) { hand.rests } }
    LaunchedEffect(list) { snapshotFlow { room.revision }.collect { if (list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0) toEnd() } }
    // What came while a finger lay on the list, or held a message, is gone to once that is lifted.
    LaunchedEffect(list) {
        snapshotFlow { stand.along && hand.load == null && !list.isScrollInProgress && list.firstVisibleItemIndex > 0 }.collect { if (it) launch { list.scrollToItem(0) } }
    }
    // What is read stays where it is as the rows around it change. None of it left, the line that it folded into stands at the top.
    DisposableEffect(rows) {
        // Where the list goes from here itself, nothing is held.
        if (!stand.follows && room.goTo == null && !stand.top.holds) {
            val gone = hold.keep(rows, before(), sure = stand.top.row != null)
            val turn = gone?.let { room.line.item(it.drop(1))?.turn }
            if (turn != null) rows.firstOrNull { it.key == "f$turn" }?.let { room.sought = it.key }
        }
        onDispose {}
    }
    // What was pressed is laid out, a moment after it: what opened comes into sight, and the end is followed again where that is in sight still.
    val least = with(density) { 56.dp.roundToPx() }
    LaunchedEffect(stand.presses) {
        if (!stand.opens) return@LaunchedEffect
        repeat(4) { withFrameNanos {} }
        val seen = list.layoutInfo
        val on = -stand.goesOn(seen.visibleItemsInfo.map { ChatStand.Row(it.key.toString(), it.offset, it.size) }, seen.viewportEndOffset - seen.afterContentPadding, least).toFloat()
        if (on < 0) stand.top.moves()
        // A finger that comes meanwhile has the list.
        if (on < 0) try { if (still) list.scrollBy(on) else list.animateScrollBy(on) } catch (_: CancellationException) { ensureActive() }
        stand.opened(if (marks.stands) null else top.end)
    }
    // Once what stands at the top is answered, whoever is at the end follows that again. The space goes as nobody sees it any more.
    val row = stand.top.row
    val answers = remember(room.items, row) { row?.let { room.items.answering(it.drop(1)) } }
    LaunchedEffect(row, stand.top.open, answers, working) {
        if (stand.top.ends(row, answers, working) || answers != null || working) return@LaunchedEffect
        delay(stand.top.left)
        stand.top.ends(row, answers, working)
    }
    LaunchedEffect(top) {
        snapshotFlow { Triple(list.layoutInfo, list.isScrollInProgress, stand.top.open) }.collect { (_, scrolls, open) ->
            if (scrolls) stand.top.moves()
            if (stand.top.row == null) return@collect
            val gone = top.rests() ?: return@collect
            if (!open && !marks.stands && top.end.let { it != null && it <= 1 }) stand.follows = true
            if (gone) toEnd()
        }
    }
    // Older items come before the top of the part that is here is reached; what is in view stays where it is. A turn that is longer than what came of it is read up to its beginning,
    // so that it folds as every other. What came may be no row yet: then more of it is asked for.
    val oldest = remember(rows) { rows.indexOf(ChatRow.Between).let { if (it < 0) rows.size else it } }
    val nearTop by remember(oldest) { derivedStateOf { (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= oldest - 8 } }
    val amid = remember(room.items) { room.items.none { it.kind == "turn" } && room.items.any { it.turn != null || it.within != null } }
    LaunchedEffect(nearTop || amid, room.ready, rows.size, room.items.size, room.floor, stand.follows) {
        if (!nearTop) stand.pages = 0
        // It is to open at a message that is older than what came of it.
        val seeks = opensAtSaid && room.ready && stand.seeks()
        val more = amid || seeks || nearTop && (!stand.follows || stand.pages < ChatStand.PAGES)
        if (more && room.ready && room.older()) if (seeks) stand.reads() else if (stand.follows) stand.pages++
    }
    // Rows that do not fill the list do not move under a finger that asks for more of them.
    LaunchedEffect(list) {
        list.interactionSource.interactions.collect {
            if (it is DragInteraction.Start) turns.stays()
            // Who reads what is there by now is not taken to what they said before it.
            if (it is DragInteraction.Start && (room.ready || room.kept.shows)) stand.opensHere()
            if (it is DragInteraction.Start && stand.pages > 0) {
                stand.pages = 0
                if (nearTop) room.older()
            }
        }
    }
    /** Brings the row [key] to the top, with what comes after it under that; or into the [middle], at the first of the words that light up in it, else as a whole where it has room; or back to
     * where somebody read it, so much of it [under] the lower edge. Whether it is there. */
    suspend fun brings(key: String, middle: Boolean = false, under: Int? = null): Boolean {
        val at = rows.indexOfFirst { it.key == key }
        if (at < 0) return false
        stand.follows = false
        stand.top.moves()
        list.scrollToItem(at + before(), under ?: 0)
        if (under != null) return true
        val seen = list.layoutInfo
        val row = seen.visibleItemsInfo.firstOrNull { it.key == key } ?: return true
        val room = seen.viewportEndOffset - seen.afterContentPadding
        val lit = if (middle) marking.lit(key) else null
        list.scrollBy(lit ?: if (middle && row.size < room) row.offset + (row.size - room) / 2f else (row.offset + row.size - room).toFloat())
        return true
    }
    // A step that was pressed among those that go on, a turn whose commands were asked for, and what was found: a ring tells where that is.
    LaunchedEffect(room.goTo, rows) {
        val jump = room.goTo ?: return@LaunchedEffect
        // Its row comes with what was opened for it; one that does not is waited for no longer.
        if (!brings(jump.row, jump.middle, jump.under)) delay(1_000) else if (jump.under == null) room.landed = Landed(jump.row)
        room.goTo = null
    }
    LaunchedEffect(room.sought, rows) { if (room.sought?.let { brings(it) } == true) room.sought = null }
    FetchedShown(room)
    AloudFollows(room, list, marking, { stand.follows = false }) { brings(it) }
    val draws = remember(room, hold) { ChatDraws(ChatDrawings.shared, hold) { room.drawing = it } }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var pressed by remember(room) { mutableStateOf<PressedLink?>(null) }
    // What was kept of it, and is not known to be so still, is a little paler, but not while one marks words in it.
    val strength by animateFloatAsState(if (room.kept.pale && !marks.stands) .76f else 1f, if (still) snap() else tween(200), label = "kept")
    val link = { target: String ->
        val file = if (webLink(target)) null else ChatLink.of(target)
        when {
            file != null -> {
                // A file opens beside the chat, at its line, in the one of the project's repositories it is of.
                val place = session.repositories.place(file.path, session.workspaceFolder, room.folder(session))
                when {
                    // What is no text, and what is elsewhere on its computer, another app shows.
                    place == null || SentFile.noText(file.path) -> room.fetched.open(file.whole(room.folder(session))) { host.notice = it }
                    session.openFileTab(place.second, line = file.line, repository = place.first) -> Unit
                    else -> state.fleet.open(ReviewPage(session, focus = place.second, repository = place.first))
                }
            }
            // A place in the text itself, which is no page.
            target.startsWith('#') -> Unit
            // What the agent wrote leads to a letter or to a page, and to nothing else: of any other address the question shows all, and offers to copy it.
            else -> state.fleet.press(target, host, context) { pressed = it }
        }
    }
    // A quote leads to the file whose lines it has.
    LaunchedEffect(room.leadsTo) { room.leadsTo?.let { room.leadsTo = null; link(it) } }
    val pages = chatPages(room, state.fleet, list, hold, link)
    // The page its agent works with in the browser stands small in a corner. Over a card, and where the chat has little room, it is not.
    val works = remember(room.items) { LittlePage.of(room.items) }
    var feed by remember { mutableStateOf(IntSize.Zero) }
    var around by remember { mutableStateOf(IntSize.Zero) }
    val settings = prefs
    val corner = settings.littleCorner
    val pinching = remember { Pinching() }
    val wanted = works?.takeIf { working && !room.kept.shows && room.finding == null && it.turn != room.littleGone }
    var stands by remember { mutableStateOf(false) }
    val little = wanted?.takeIf {
        val high = with(density) { feed.height.toDp().value } + if (stands && corner.low) Little.ROOM else 0
        Little.fits(high) && room.card == null
    }
    SideEffect { stands = little != null }
    val empty by remember(list) { derivedStateOf { list.layoutInfo.let { seen -> seen.visibleItemsInfo.firstOrNull { it.key != SPACE }?.let { it.offset + seen.beforeContentPadding } ?: 0 }.coerceAtLeast(0) } }
    val full = room.outer == null && room.writing.full && room.finding == null
    val files by remember(room, session) { derivedStateOf { CodeFiles(room.folder(session), session.repositories.map { it.folder } + session.workspaceFolder) } }
    Box(modifier.fillMaxSize().background(chatGround()).testTag("chat").onSizeChanged { around = it }.then(marking.around), contentAlignment = Alignment.TopCenter) {
        OverFoot(list, { stand.along }, Modifier.widthIn(max = chatColumn).fillMaxSize(), foot = {
            CompositionLocalProvider(LocalChatLink provides link, LocalCodeFiles provides files) { Column((if (full) Modifier.fillMaxSize().background(chatGround()) else Modifier).foot()) {
                // In a lower corner the conversation ends over it: it covers nothing of that.
                if (little != null && corner.low && !full) Spacer(Modifier.height(Little.ROOM.dp))
                if (room.outer == null) ChatFoot(state, session, room) else HelperFoot(state.fleet, session, room)
            } }
        },
            at = { key -> rows.indexOfFirst { it.key == key }.let { if (it < 0) it else it + before() } }, stays = top::turns, takes = top::takes, full = { room.outer == null && room.writing.full && room.finding == null }) {
            Box(Modifier.fillMaxSize().onSizeChanged { feed = it }.pinches(pinching, { settings.chatReading.size }) { settings.chatReading(settings.chatReading.copy(size = it)) }.then(hand.touch).lowersKeyboard(up)) {
                CompositionLocalProvider(LocalDensity provides density.reads(settings.chatReading)) { LazyColumn(
                    Modifier.fillMaxSize().then(marking.touch).onPlaced { draws.hold?.place = it }.ends(chatGround(), ENDS)
                        .then(if (strength < 1f) Modifier.graphicsLayer { alpha = strength; compositingStrategy = CompositingStrategy.ModulateAlpha } else Modifier).testTag("chat-list"),
                    state = list, reverseLayout = true,
                    verticalArrangement = if (cloning != null || (rows.lastOrNull() as? ChatRow.Note)?.item?.cloned != null) UnderClone else Arrangement.Bottom,
                    contentPadding = PaddingValues(horizontal = SIDES, vertical = ENDS),
                ) {
                    space(stand.top)
                    waits(room, waits, queue)
                    if (put != null) item(PUT_AWAY, PUT_AWAY) { PutAwayLine(host, room.terminal, put) }
                    if (moved != null) item(MOVED, MOVED) { MovedLine(moved, busy = room.terminal in host.turning) { state.fleet.turnBack(host, room.terminal) } }
                    if (last != null) item(NOW, NOW) { Box(Modifier.heldBy(hold), propagateMinConstraints = true) { LastLineRow(room, last) } }
                    items(rows, key = { it.key }, contentType = { it::class }) { row ->
                        val sought = room.lights?.takeIf { it.row == row.key }?.words.orEmpty()
                        CompositionLocalProvider(LocalDraws provides draws, LocalCodeFiles provides files, LocalPages provides pages, LocalSought provides sought, LocalPictures provides room, LocalChatLink provides link) {
                            // What opens or grows does so under its line; words, and what is drawn among them, hold themselves.
                            Box((if (row is ChatRow.Words) Modifier else Modifier.heldBy(hold)).then(if (bubble(row)) Modifier else Modifier.rings(room, row.key)), propagateMinConstraints = true) {
                                ChatRowView(room, session, state, row, marks, link)
                            }
                        }
                    }
                    if (cloning != null) item(CLONE, CLONE) { CloneLine(state.fleet, room, cloning) }
                    if (room.loadingOlder) item("older") { Older() }
                } }
                PinchSays(pinching, Modifier.align(Alignment.Center))
                if (room.items.all { it.tellsPlace } && waits.isEmpty() && cloning == null) NothingSaid(room, session, list)
                // Not over the one line a phone held sideways keeps while one writes.
                if (!stand.follows && !atEnd && !nearEnd && rows.isNotEmpty() && !crowdedWhileWriting())
                    ToEnd(Modifier.align(Alignment.BottomCenter).padding(bottom = 5.dp), new = stand.unseen) {
                    // As long as there is space under what stands at the top, that is the end.
                    if (stand.top.space == 0) stand.top.clear()
                    if (!stand.top.open) stand.follows = true
                    scope.launch { list.animateScrollToItem(0) }
                }
                InHand(room, hand, SIDES)
            }
        }
        if (little != null && feed != IntSize.Zero) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopStart) {
            LittlePageOver(room, state.fleet, little, corner, feed, { empty }, around.width, prefs::littleCorner)
        }
        MarksOver(marking)
        SideEffect { marking.offers = true }
        HeldLinkMenu(marking, room, session, state, link)
    }
    pressed?.let { LinkQuestion(it) { pressed = null } }
    if (room.outer == null) ChatSpoken(room)
    ChatTicks(room)
    // A picture in it is looked at over it.
    ChatRanSheet(room)
    room.looking?.let { ChatLook(room, it) { room.looking = null } }
    room.drawing?.let { ChatDrawingLook(it) { room.drawing = null } }
    RewindQuestion(room)
    SetUpQuestion(room)
    PlanNoteSheet(state.fleet, room)
    // Where its plan ran out in the middle of the work, the other one is told to go on with it.
    if (room.continuing) ContinuePicker(room, null, room.app(R.string.going_go_on_words), away = true) { room.continuing = false }
    if (room.choosing) ModelsSheet(room) { room.choosing = false }
}

/** The keyboard, where it is [up], goes as one scrolls to what was said before, or taps on what one reads: then that has its room. */
@Composable
private fun Modifier.lowersKeyboard(up: Boolean): Modifier {
    val keyboard = LocalSoftwareKeyboardController.current
    val stands by rememberUpdatedState(up)
    val scrolls = remember(keyboard) {
        object : NestedScrollConnection {
            /** It is told so once, until that finger is lifted. */
            private var told = false
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                // The finger goes down to what is older.
                if (stands && !told && source == NestedScrollSource.UserInput && available.y > 0) {
                    told = true
                    keyboard?.hide()
                }
                return Offset.Zero
            }
            override suspend fun onPreFling(available: Velocity): Velocity {
                told = false
                return Velocity.Zero
            }
        }
    }
    return nestedScroll(scrolls).pointerInput(keyboard) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false)
            // A press on something is for that.
            if (waitForUpOrCancellation() != null && stands) keyboard?.hide()
        }
    }
}

/** Where older items are on their way. */
@Composable
private fun Older(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(14.dp), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp) }
}

/** The way back to a conversation's end. It lies over the words, so it stands off from them on every theme's ground: with a ground and an edge of
 * its own, as whatever floats does. Where something [new] was said there it says so. */
@Composable
internal fun ToEnd(modifier: Modifier = Modifier, new: Boolean = false, tag: String = "chat-end", press: () -> Unit) {
    val label = t(R.string.chat_to_end)
    val said = t(R.string.chat_new)
    val source = remember { MutableInteractionSource() }
    Box(modifier.sizeIn(minWidth = Measure.target, minHeight = Measure.target).clickable(source, null, role = Role.Button, onClick = press)
        .semantics { contentDescription = label; if (new) stateDescription = said }.testTag(tag), contentAlignment = Alignment.Center) {
        Row(Modifier.sizeIn(minWidth = 38.dp, minHeight = 38.dp).shadow(3.dp, CircleShape).background(Plane.field, CircleShape).border(1.dp, Plane.line, CircleShape)
            .indication(source, LocalIndication.current).padding(horizontal = if (new) 14.dp else 0.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) {
            Glyph(G.ChevronDown, tint = if (new) ink.tint else ink.text, size = 18.dp)
            if (new) Text(label, Modifier.clearAndSetSemantics {}, color = ink.text, style = Type.row, maxLines = 1)
        }
    }
}

/** A chat lies on the ground of a Terminal in the same theme (light: white), from the header to the foot. */
@Composable
internal fun chatGround(): Color = Color(ink.terminal.background or 0xFF000000.toInt())

/** What a conversation keeps free at both its ends, and in how much it comes and goes there: no letter is cut in its middle. */
private val ENDS = 12.dp
/** And at both its sides. */
private val SIDES = 18.dp

/** What scrolls goes into the [ground] it lies on where its room ends. */
private fun Modifier.ends(ground: Color, length: Dp) = drawWithContent {
    drawContent()
    val edge = Size(size.width, length.toPx())
    val low = size.height - edge.height
    drawRect(Brush.verticalGradient(listOf(ground, ground.copy(alpha = 0f)), 0f, edge.height), Offset.Zero, edge)
    drawRect(Brush.verticalGradient(listOf(ground.copy(alpha = 0f), ground), low, size.height), Offset(0f, low), edge)
}

/** The place of a conversation in which there is nothing: why it cannot be had, that it is being read, or who is there to be talked to. That its computer
 * is away its foot says. */
@Composable
internal fun NothingSaid(room: ChatRoom, session: Session, list: LazyListState? = null) {
    val refused = room.refused
    // What was made for it is said at the foot of the list, and never under this.
    val told by remember(list) { derivedStateOf { list?.layoutInfo?.visibleItemsInfo.orEmpty().sumOf { it.size } } }
    when {
        refused != null && room.outer != null -> HelperUnread(room, refused)
        room.outer != null -> if (room.ready || !room.host.online) Unit else PlaceState(PlaceState.Reading, "", tag = "chat-place", failed = "", empty = PlaceWords(""))
        refused != null -> PlaceState(PlaceState.Failed, "", tag = "chat-place", failed = said(refused), empty = PlaceWords(""))
        room.ready -> Beginning(room, session, if (told > 0) with(LocalDensity.current) { told.toDp() } + ENDS else 0.dp)
        room.host.online && room.items.isEmpty() -> PlaceState(PlaceState.Reading, "", tag = "chat-place", failed = "", empty = PlaceWords(""))
    }
}

/** A conversation nothing was said in yet: who answers, where it works and with which model, in the middle of the room; as much of it as has a place there. */
@Composable
private fun Beginning(room: ChatRoom, session: Session, above: Dp) {
    val host = room.host
    val workspace = host.projects.listing.workspace(session.id)
    val folder = room.line.folder?.ifEmpty { null } ?: session.workspaceFolder
    val place = listOf(workspace?.project?.ifEmpty { null } ?: folder.trimEnd('/').substringAfterLast('/'), workspace?.on.orEmpty()).filter { it.isNotEmpty() }
    val model = modelWords(room.state)
    Layout(listOf({ AgentTile(ChatStart.agent(host.facts[room.terminal], room.hello?.agent), 52.dp) }, {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(room.agentName(), color = ink.text, style = Type.title, textAlign = TextAlign.Center)
            if (place.isNotEmpty()) NameText(visibleText(place.joinToString(" · ")), color = ink.muted, style = Type.row, align = TextAlign.Center)
            if (model.isNotEmpty()) Text(model, color = ink.muted, style = Type.row, textAlign = TextAlign.Center)
        }
    }), Modifier.fillMaxSize().padding(horizontal = 32.dp, vertical = above).semantics(mergeDescendants = true) {}.testTag("chat-beginning")) { (tiles, words), constraints ->
        val own = Constraints(maxWidth = constraints.maxWidth)
        val who = words.first().measure(own)
        val tile = tiles.first().measure(own)
        val high = constraints.maxHeight
        val all = tile.height + 14.dp.roundToPx() + who.height
        layout(constraints.maxWidth, high) {
            val top = (high - if (all <= high) all else who.height) / 2
            if (all <= high) tile.placeRelative((constraints.maxWidth - tile.width) / 2, top)
            if (top >= 0) who.placeRelative((constraints.maxWidth - who.width) / 2, if (all <= high) top + all - who.height else top)
        }
    }
}

/** Whether it is a message of the person's, whose plane has an edge of its own. */
private fun bubble(row: ChatRow) = row is ChatRow.Said && partOf(row.item) == null

@Composable
internal fun ChatRowView(
    room: ChatRoom, session: Session, state: WorkspaceState, row: ChatRow,
    /** In these its words can be marked, together with those of the other rows. */
    marks: ChatMarks? = null,
    link: (String) -> Unit,
) {
    val spot = marks?.let { ChatSpot(it, row.key) }
    when (row) {
        is ChatRow.Said -> if (row.item.scheduled != null) ScheduledRow(room, state.fleet, row.item, link) else partOf(row.item)?.let { part -> Given(room, row.item, part, spot, link) }
            ?: Said(room, state.fleet, row.item, spot?.plus(0), link) { state.fleet.repeatAsTask(room, row.item.text) }
        is ChatRow.Words -> Words(room, state.fleet, row, spot, link)
        is ChatRow.Fold -> TurnRow(room, row)
        is ChatRow.Followed -> FollowedRow(room, row)
        is ChatRow.Working -> WorkingRow(room, row)
        is ChatRow.Listed -> TodosRow(room, row.item)
        is ChatRow.Rest -> RestRow(room, row)
        is ChatRow.Step -> StepRow(room, session, state, row, link)
        is ChatRow.Crew -> CrewRow(room, row)
        is ChatRow.Thought -> ThoughtRow(room, row.item, row.depth, spot, link)
        is ChatRow.Run -> RunRow(room, row)
        is ChatRow.Hidden -> HiddenRow(room, row)
        is ChatRow.Foot -> AnswerFoot(room, session, state, row)
        is ChatRow.Answered -> AnsweredRow(room, row.item, link)
        is ChatRow.Note -> NoteRow(room, row.item, spot)
        is ChatRow.Lost -> LostRow(room, row.turn)
        is ChatRow.Other -> Text(said(row.item.title), Modifier.padding(vertical = 8.dp), color = ink.muted, style = Type.row)
        ChatRow.Between -> Older(Modifier.testTag("chat-between"))
        ChatRow.New -> NewLine()
    }
}

/** What a person said: at the right, with what went along over it and what became of it under it. */
@Composable
private fun Said(room: ChatRoom, fleet: Fleet, item: ChatItem, spot: ChatSpot?, link: (String) -> Unit, repeat: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 8.dp), horizontalAlignment = Alignment.End) {
        val pictures = remember(item) { ChatPicture.of(item) }
        val others = remember(item) { SentFile.of(item) }
        if (pictures.isNotEmpty()) ChatStrip(room, pictures, Modifier.padding(bottom = 8.dp), share = .84f, atEnd = true)
        val media = remember(item) { item.media }
        for (file in others) {
            val plays = media.firstOrNull { it.file == file.path }
            if (plays == null) SentFileCard(room, file, Modifier.padding(bottom = 6.dp)) else ChatPlayRow(room, plays, 300f, Modifier.padding(bottom = 6.dp))
        }
        var menu by remember(item.id) { mutableStateOf(false) }
        if (item.text.isNotEmpty()) BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
            val sending = item.state == "sending"
            val quotes = remember(item.text) { quotesOf(item.text) }
            val called = byNames(quotes?.own ?: item.text, room.host)
            val words = called.text
            val spoken = t(R.string.said_by_you, words)
            val lines = remember { TextLines() }
            val most = maxWidth * .84f
            // Of a long one the first rows stand between the question before and its answer.
            val first = foldedSaid(words, with(LocalDensity.current) { (most - 30.dp).roundToPx() })
            val whole = room.opened["said-${item.id}"] == true
            Column(horizontalAlignment = Alignment.End) {
                if (quotes != null) {
                    val open = room.opened["quotes-${item.id}"] == true
                    QuotedLine(quotes.all, item.id, open, most, link, { room.leadsBack(it, item.id) }) { room.opens("quotes-${item.id}", !open, "u" + item.id) }
                }
                Box {
                    // A press offers Copy and Edit from Here (0.29); a long press marks words, as in all that was said.
                    // What was typed as code, a list or a table looks so.
                    val looks = ChatTyped.looks(words).let { if (it.isEmpty() || whole || first == null) it else ChatTyped.looks(first).ifEmpty { listOf(MdBlock.Paragraph(listOf(MdSpan(first)))) } }
                    val bubble = Modifier.widthIn(max = most).clip(RoundedCornerShape(20.dp)).clickable(role = Role.Button) { menu = true }.background(Plane.field)
                        .rings(room, "u" + item.id, 20.dp)
                        .semantics { contentDescription = spoken }.padding(horizontal = 15.dp, vertical = 10.dp).testTag("said-${item.id}")
                    if (looks.isNotEmpty()) Box(bubble.alpha(if (sending) .6f else 1f)) { ChatMarkdownView(looks, link, spot = spot) }
                    else Text(if (whole || first == null) called else called.subSequence(0, first.length), bubble.markable(spot, lines),
                        color = ink.text.copy(alpha = if (sending) .6f else 1f), style = SAID, onTextLayout = lines, overflow = TextOverflow.Ellipsis,
                        maxLines = if (whole || first == null) Int.MAX_VALUE else FOLDED)
                    Box(Modifier.align(Alignment.BottomEnd)) { SaidMenu(room, item, menu, { menu = false }, fleet, repeat) }
                }
                if (first != null) ShowAll("said-all-${item.id}", whole) { room.opens("said-${item.id}", !whole, "u" + item.id) }
            }
        }
        // Said elsewhere than in this chat: in the Terminal while it went on as one, or by a program in a Terminal.
        val by = (item.json.opt("by") as? String).orEmpty()
        // Who sent it is said once: where the computer put its note over it (0.29), the bubble says it no more.
        val told = remember(room.items, item.id) { noted(room.items, item) }
        // In a conversation that goes on in its Terminal nearly all is said there: only who else did is told.
        if (by.isNotEmpty() && by != room.by && !(room.follows && by == "Terminal") && !told) Text(if (by == "Terminal") t(R.string.chat_in_terminal) else by,
            Modifier.padding(top = 4.dp, end = 4.dp), color = ink.muted, style = Type.small, textAlign = TextAlign.End)
        val why = item.json.optString("why").takeIf { item.state == "sending" && it.isNotBlank() }
        when {
            item.state == "unsure" -> Sent(room, item, t(R.string.chat_unsure), ink.warning)
            // Why it was not sent, in the chat's quiet words, over "Not sent." and Send Again (0.29, the window's rule).
            item.state == "failed" -> Sent(room, item, t(R.string.chat_not_sent), ink.danger, refusal(item.json.optString("why")))
            // Refused while the agent is not in front in its Terminal (0.29): it waits with the computer's words, tried again
            // once a second, and goes once the agent is in front; the Terminal is where to bring it there.
            why != null -> Column(Modifier.padding(top = 4.dp).fillMaxWidth(.84f), horizontalAlignment = Alignment.End) {
                Text(said(why), Modifier.testTag("waits-${item.id}"), color = ink.warning, style = Type.second, textAlign = TextAlign.End)
                if (room.follows) WordButton(t(R.string.chat_show_terminal), "waits-terminal-${item.id}") { room.showTerminal() }
            }
            // The agent has it and has not read it (0.48). As its turn was stopped it let go of it.
            item.json.opt("unread") == true -> {
                val stopped = remember(room.items, item.turn) { room.items.any { it.id == item.turn && it.json.optString("end") == "stopped" } }
                Text(t(if (stopped) R.string.chat_unread_stopped else R.string.chat_unread), Modifier.padding(top = 4.dp).fillMaxWidth(.84f).testTag("unread-${item.id}"),
                    color = ink.muted, style = Type.second, textAlign = TextAlign.End)
            }
        }
    }
}

/** What became of a message that did not surely arrive, [why] over it where that is told, and what can be done with it: the same once more, its words in the field
 * again, or away with it. The buttons stand under the words where they have no room beside them. */
@Composable
private fun Sent(room: ChatRoom, item: ChatItem, words: String, tint: Color, why: String? = null) {
    val taken = room.taken
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End) {
        if (why != null) Text(saidSentences(why), Modifier.padding(top = 4.dp).fillMaxWidth(.84f).testTag("not-sent-why-${item.id}"), color = ink.muted, style = Type.second,
            textAlign = TextAlign.End)
        // Once it was said again, that one stands for it.
        if (room.saidAgain(item)) Text(words, Modifier.padding(top = 4.dp), color = tint, style = Type.second)
        else FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp, Alignment.End), itemVerticalAlignment = Alignment.CenterVertically) {
            val free = !taken.asks(item)
            Text(words, color = tint, style = Type.second)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.End)) {
                WordButton(t(R.string.chat_send_again), "send-again", enabled = free) { taken.sendAgain(item) }
                if (taken.again) {
                    WordButton(t(R.string.queue_edit), "not-sent-edit", enabled = free) { taken.edit(item) }
                    WordButton(t(R.string.chat_dismiss), "not-sent-dismiss", enabled = free) { taken.dismiss(item) }
                }
            }
        }
    }
}

/** What the agent said. A sub-agent's words stand where its work does. */
@Composable
private fun Words(room: ChatRoom, fleet: Fleet, row: ChatRow.Words, spot: ChatSpot?, link: (String) -> Unit) {
    val item = room.live(row.item)
    val named = room.linked.of(item.id, LocalCodeFiles.current)
    val blocks = remember(item.text, item.open, named, item.json.optJSONArray("pictures")?.length(), item.json.optJSONArray("media")?.length()) { LinkedFile.linking(ShownPicture.placed(item.answerBlocks, item), named) }
    // What is still written grows at its end.
    val hold = LocalDraws.current?.hold?.takeIf { item.open }
    // Where work between two texts is out of sight the second stands further down than a paragraph does.
    Column(Modifier.within(row.depth).padding(top = if (row.apart) 21.dp else 5.dp, bottom = 5.dp)) {
        val whole = Modifier.fillMaxWidth().heldBy(hold, grows = true).testTag("words-${item.id}")
        if (item.json.opt("plan") == true) PlanWords(room, fleet, item, whole, link, spot)
        else CompositionLocalProvider(LocalPageAnswer provides PageAnswer(item.id, item.open)) { ChatMarkdownView(blocks, link, whole, spot = spot) }
        // Those that it names in other words stand under it, small.
        remember(item, blocks) { ShownPicture.others(item, blocks) }.let { if (it.isNotEmpty()) ChatStrip(room, it, Modifier.padding(top = 8.dp)) }
        remember(item, blocks) { ShownPicture.playing(item, blocks) }.let { all ->
            if (all.isNotEmpty()) BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 8.dp)) {
                val wide = maxWidth.value
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { for (one in all) ChatPlayRow(room, one, wide) }
            }
        }
        if (item.json.opt("cut") == true) Text(t(R.string.chat_cut_whole), Modifier.padding(top = 4.dp), color = ink.muted, style = Type.second)
    }
}

private val read = object : android.util.LruCache<String, List<MdBlock>>(400) {}

/** What a text item reads as, kept for the items that scroll back into view. One that is still written is another with each word. */
internal fun readCached(text: String, open: Boolean): List<MdBlock> =
    if (open) ChatMarkdown.read(text, true) else read.get(text) ?: ChatMarkdown.read(text).also { read.put(text, it) }

/** Under an answer: what its turn changed and what ran in it, its copy and what else can be done with it, and under the newest when it was said, last and quiet. The
 * newest one's copy has its word where the whole row has room for that; those of the answers before it are their signs alone. What ran says it in fewer words before any of
 * these goes; where it has no room beside them, and where something is wrong with it, it has a line of its own over them. Nothing in it is cut, however large the
 * words are: when it was said is in the menu, too, and is left out here first. */
@Composable
private fun AnswerFoot(room: ChatRoom, session: Session, state: WorkspaceState, row: ChatRow.Foot) = OneRow {
    val change = if (row.files) row.turn.changed else ChatTurnChange()
    val made = room.made(row.turn, row.newest)
    val ran = row.ran?.let { ranOf(it) }
    val alone = ran?.line?.alone == true
    val tint = if (row.newest) ink.muted else ink.quiet
    val sign = ANSWER_SIGN.grown()
    val ended = if (row.words == null) null else endedAt(row.turn)
    Layout(listOf({
        if (change.files > 0) {
            val words = said(RepositoryWords.files(change, file = row.file))
            // What this turn alone changed, where its checkpoints kept both ends (0.29); else Changes as before.
            FilesButton(row.turn, change, words, row.file, arrow = ran == null) {
                val page = room.pageOf(row.turn, words, session)
                if (page != null) state.fleet.open(page) else state.openChanges()
            }
        } else if (made != null) MadeButton(state.fleet, room, made)
    }, {
        if (ran != null) RanButton(room, row.ran, ran)
    }, {
        row.words?.let {
            // One that shows a page and says nothing has nothing to copy.
            val copied = it.copied
            if (copied.isNotEmpty()) ChatCopyButton(copied, Modifier.testTag("copy-${it.id}"), named = true, tint = tint)
            AnswerMore(state, room, it, tint, ended)
        }
    }, {
        if (row.newest && ended != null) Text(saidWhen(room, ended), Modifier.testTag("said-when"), color = ink.quiet, style = Type.second.merge(FIGURES), maxLines = 1, softWrap = false)
    })) { (changes, runs, buttons, times), constraints ->
        val changed = changes.firstOrNull()
        val told = runs.firstOrNull()
        val target = Measure.target.roundToPx()
        val gap = Measure.gap.roundToPx()
        val wide = constraints.maxWidth
        val own = changed?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        val near = 4.dp.roundToPx()
        // All that ran says beside the files, else its short words, else nothing: then it stands over them.
        val beside = if (told == null || alone) 0 else {
            val left = wide - (if (changed == null) 0 else own + gap) - (if (buttons.isEmpty()) 0 else near + target * buttons.size)
            listOf(told.maxIntrinsicWidth(Constraints.Infinity), told.minIntrinsicWidth(Constraints.Infinity)).firstOrNull { it <= left } ?: 0
        }
        val planes = own + if (beside == 0) 0 else beside + if (changed == null) 0 else gap
        val worded = row.newest && planes + near + buttons.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } <= wide
        val others = buttons.map { it.measure(if (worded) Constraints() else Constraints(maxWidth = target)) }
        val time = times.firstOrNull()?.measure(Constraints())
        // Alone, their signs stand as far in as the words they copy, and without them when it was said does.
        val from = if (planes > 0) near else if (buttons.isEmpty()) -near else if (worded) -ANSWER_SIDE.roundToPx() else (sign.roundToPx() - target) / 2
        val over = told?.takeIf { beside == 0 }?.measure(Constraints(maxWidth = wide))
        val second = told?.takeIf { beside > 0 }?.measure(Constraints(maxWidth = beside))
        val rest = from + others.sumOf { it.width } + if (second == null) 0 else second.width + gap
        val first = changed?.measure(Constraints(maxWidth = (wide - rest).coerceAtLeast(0)))
        val said = time?.takeIf { (first?.width ?: 0) + rest + near + it.width <= wide }
        val top = over?.height ?: 0
        val high = maxOf(first?.height ?: 0, second?.height ?: 0, others.maxOfOrNull { it.height } ?: 0, said?.height ?: 0)
        layout(wide, top + high) {
            over?.placeRelative(0, 0)
            first?.placeRelative(0, top + (high - first.height) / 2)
            second?.placeRelative(if (first == null) 0 else first.width + gap, top + (high - second.height) / 2)
            var x = (first?.width ?: 0) + (if (second == null) 0 else second.width + if (first == null) 0 else gap) + from
            for (one in others) {
                one.placeRelative(x, top + (high - one.height) / 2)
                x += one.width
            }
            said?.placeRelative(x + near, top + (high - said.height) / 2)
        }
    }
}

/** The plane a button under an answer is seen on. The finger has 48 dp of it. */
@Composable
internal fun Modifier.footPlane(press: MutableInteractionSource): Modifier =
    heightIn(min = 36.dp).clip(RoundedCornerShape(12.dp)).background(Plane.raised).indication(press, LocalIndication.current).padding(horizontal = 12.dp, vertical = 6.dp)

/** How many files a turn changed, or the name of the one [file], and by how many lines: it opens these changes. Its [arrow] goes first where there is no room for all of it, and has none where
 * something else stands beside it; of several repositories then their names, in whose stead it says how many there are, or nothing of them. [files] says
 * all of it. */
@Composable
private fun FilesButton(turn: ChatItem, change: ChatTurnChange, files: String, file: String?, arrow: Boolean, open: () -> Unit) {
    val (add, del) = change.added to change.removed
    val shorter = if (change.within.isEmpty() && file == null) emptyList() else
        listOf(said(RepositoryWords.files(change, named = false, file)), pluralStringResource(R.plurals.chat_files, change.files, change.files)).filter { it != files }.distinct()
    val press = remember { MutableInteractionSource() }
    val words = Type.row.merge(FIGURES)
    var held by remember(turn.id) { mutableStateOf(false) }
    Box(Modifier.heightIn(min = Measure.target).combinedClickable(press, null, onClickLabel = t(R.string.about_review), role = Role.Button, onLongClickLabel = t(RowKind.Files.hide),
        onLongClick = { held = true }, onClick = open).testTag("files-${turn.id}"), contentAlignment = Alignment.Center) {
        HideMenu(RowKind.Files, held) { held = false }
        Layout(listOf({
            Text(files, color = ink.text, style = words)
            // Whichever of these is in sight, all of it is read aloud.
            for (one in shorter) Text(one, Modifier.clearAndSetSemantics {}, color = ink.text, style = words)
        }, {
            if (add > 0) Text("+$add", color = ink.good, style = words, maxLines = 1, softWrap = false)
            if (del > 0) Text("−$del", color = ink.danger, style = words, maxLines = 1, softWrap = false)
        }, {
            if (arrow) Glyph(G.ChevronRight, tint = ink.muted, size = 14.dp.grown())
        }), Modifier.footPlane(press)) { (names, lines, arrows), constraints ->
            val gap = 6.dp.roundToPx()
            val counts = lines.map { it.measure(Constraints()) }
            val way = arrows.firstOrNull()?.measure(Constraints())
            val counted = counts.sumOf { gap + it.width }
            val name = names.firstOrNull { !constraints.hasBoundedWidth || it.maxIntrinsicWidth(Constraints.Infinity) + counted <= constraints.maxWidth } ?: names.last()
            val arrowed = way?.takeIf { !constraints.hasBoundedWidth || name.maxIntrinsicWidth(Constraints.Infinity) + counted + gap + it.width <= constraints.maxWidth }
            val rest = counted + if (arrowed == null) 0 else gap + arrowed.width
            val first = name.measure(if (constraints.hasBoundedWidth) Constraints(maxWidth = (constraints.maxWidth - rest).coerceAtLeast(0)) else Constraints())
            val high = maxOf(first.height, constraints.minHeight)
            layout(first.width + rest, high) {
                first.placeRelative(0, (high - first.height) / 2)
                var x = first.width + gap
                for (one in counts) {
                    one.placeRelative(x, (high - one.height) / 2)
                    x += one.width + gap
                }
                arrowed?.placeRelative(x, (high - arrowed.height) / 2)
            }
        }
    }
}

/** What a note says in the phone's [words]: itself, and what more there is to it. One made of several sentences, as that of a going back is, has each said on its own; what the agent
 * named or said in one stays as it is. Of a break in the conversation it is nothing. */
internal fun noteWords(item: ChatItem, words: EngineWords?): List<String> {
    if (compacted(item)) return emptyList()
    val said = if (words == null) item.text else when (item.json.optString("of")) {
        "why" -> words.say(item.text)
        "recap" -> words.recap(item.text)
        else -> words.sentences(item.text)
    }
    val more = item.json.optString("more")
    return if (more.isEmpty()) listOf(said) else listOf(said, words?.sentences(more) ?: more)
}

/** What the chat has to say of itself, in the ink of how much it matters, with what can be done about it. Its words can be marked as those of an answer. */
@Composable
private fun NoteRow(room: ChatRoom, item: ChatItem, spot: ChatSpot?) {
    if (compacted(item)) return CompactRow(item)
    // The message of a task says itself whose it is.
    if (item.id.endsWith("-task") && room.items.any { it.id == item.id.removeSuffix("-task") && it.scheduled != null }) return
    item.cloned?.let { return ClonedLine(room, it) }
    ChatFailure.of(item)?.let { return FailureRow(room, item, it, spot) }
    val tint = when (item.json.optString("tone")) { "bad" -> ink.danger; "warn" -> ink.warning; else -> ink.muted }
    val of = item.json.optString("of")
    // Why the agent went on by itself, where a message of the person's would stand: close over the turn it is about.
    val apart = if (of == "why") PaddingValues(top = 18.dp) else PaddingValues(vertical = 8.dp)
    val told = saidThere()
    val words = remember(item, told) { noteWords(item, told) }
    Column(Modifier.fillMaxWidth().padding(apart).testTag("note-${item.id}"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val sleep = sleepOf(item)
        Row(horizontalArrangement = Arrangement.spacedBy(Work.gap)) {
            if (sleep != null) AtFirstLine(Type.row, width = Work.sign) { StatusGlyph(sleep, size = Work.mark.grown(), silent = true) }
            val lines = remember { TextLines() }
            Text(words.first(), Modifier.markable(spot?.plus(0), lines), color = tint, style = Type.row, onTextLayout = lines)
        }
        words.getOrNull(1)?.let { more ->
            val lines = remember { TextLines() }
            Text(more, Modifier.markable(spot?.plus(1), lines), color = ink.muted, style = Type.row, onTextLayout = lines)
        }
        NoteActs(room, item)
        if (of == "no-folder" && item.state != "gone" && !room.follows && room.outer == null) WordButton(t(R.string.folder_instead), "note-folder", enabled = room.there) { room.picksFolder = item }
        if (of == "from" && item.json.optString("chat").isNotEmpty()) {
            val fleet = LocalFleet.current
            val name = visibleText(item.json.optString("name")).ifEmpty { t(R.string.open) }
            WordButton(name, "note-from", arrow = true, enabled = room.there) {
                // Where it is now, or as the note has it.
                room.kin.ask { (room.kin.from ?: ChatKin.of(item.json))?.let { fleet.leadsTo(room, it) } }
            }
        }
        if (of == "pull") {
            val fleet = LocalFleet.current
            val context = LocalContext.current
            val url = item.json.optString("url")
            if (webLink(url)) WordButton(t(R.string.open), "note-pull", arrow = true) { room.opensPull(fleet, context, url, item.json.optLong("number"), item.json.opt("own") == true) }
        }
    }
}

/** A turn that ended in a failure of its own, of which the agent said nothing itself: what is known, and what comes next. */
@Composable
private fun LostRow(room: ChatRoom, turn: ChatItem) {
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("lost-${turn.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(t(R.string.chat_lost, room.agentName()), color = ink.danger, style = Type.row)
        Text(t(R.string.chat_lost_more), color = ink.muted, style = Type.row)
    }
}
