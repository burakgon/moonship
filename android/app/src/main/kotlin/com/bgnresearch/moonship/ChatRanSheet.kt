package com.bgnresearch.moonship

import android.content.Context
import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.lowWindow
import com.bgnresearch.moonship.kit.scrolls
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Where What Ran of a chat stands: the turn it tells of, the run that is open in it, and what that printed. It is the chat's own: still there after the phone was
 * folded or turned. */
@Stable
internal class RanPlace(private val line: ChatLine, private val scope: CoroutineScope) {
    /** The turn it is open for. */
    var turn by mutableStateOf<String?>(null)
        private set
    /** The run whose output is seen, as it was told when it was pressed. */
    var run by mutableStateOf<ChatRan.Run?>(null)
        private set
    /** Its step with all it printed, as far as the computer keeps that: a conversation holds the end of a long output. */
    var whole by mutableStateOf<ChatItem?>(null)
        private set
    /** The computer would not tell the rest. */
    var refused by mutableStateOf(false)
        private set
    private var asks: Job? = null

    fun open(turn: String) {
        leave()
        this.turn = turn
    }

    fun open(run: ChatRan.Run) {
        leave()
        this.run = run
    }

    /** Back to the rows. */
    fun leave() {
        asks?.cancel()
        asks = null
        run = null
        whole = null
        refused = false
    }

    fun close() {
        leave()
        turn = null
    }

    /** Asks for the rest of the output. What was asked for without a connection is answered on the next one. */
    fun fetch() {
        val step = run?.step ?: return
        if (asks?.isActive == true) return
        refused = false
        asks = scope.launch {
            try {
                // Of one that goes on that is only what it had printed by then: the chat holds it, and what comes after it.
                whole = line.whole(step).takeIf { it.state != "doing" }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                refused = true
            }
        }
    }
}

/** What [turn] tells of what ran in it, in the phone's language; none where it tells nothing. */
@Composable
internal fun ranOf(turn: ChatItem?): ChatRan? {
    val words = appWords()
    val locale = LocalConfiguration.current.locales[0]
    return remember(turn, locale) { turn?.let { ChatRan.of(it, words, locale) } }
}

/** What makes the rows of What Ran, as this phone says them. */
@Composable
private fun ranRows(room: ChatRoom): (ChatRan) -> List<ChatRan.Row> {
    val context = LocalContext.current
    val language = LocalConfiguration.current.locales[0].language
    val there = deviceKind()
    return { ran ->
        ran.rows(room.items, room.by, there, { EngineWords.of(context, language)?.say(it) ?: it }) { sized(context, it) }
    }
}

/** How much [bytes] are, which no line parts. */
private fun sized(context: Context, bytes: Long) = Formatter.formatShortFileSize(context, bytes).replace(' ', '\u00A0')

/** Under an answer, what ran in its turn: it opens What Ran, or the turn itself where that would have no row. It says it in fewer words where it is given less
 * room than all of them have in one line, and in several lines where not even those have it. */
@Composable
internal fun RanButton(room: ChatRoom, turn: ChatItem, ran: ChatRan) {
    val line = ran.line
    val rows = ranRows(room)
    val shows = prefs.chatSteps
    val press = remember { MutableInteractionSource() }
    val words = Type.row.merge(FIGURES)
    Box(Modifier.heightIn(min = Measure.target).clickable(press, null, onClickLabel = t(R.string.ran_open), role = Role.Button) {
        if (rows(ran).isEmpty()) room.openCommands(turn.id, shows) else room.ran.open(turn.id)
    }.semantics { contentDescription = line.words }.testTag("ran-of-${turn.id}"), contentAlignment = Alignment.Center) {
        Layout({
            RanSign(line.sign, ANSWER_SIGN.grown())
            Text(line.words, color = ink.text, style = words)
            if (line.short != line.words) Text(line.short, color = ink.text, style = words)
        }, Modifier.footPlane(press), RanWords)
    }
}

/** The sign and its words, or the short ones, which come last where there are any. */
private object RanWords : MeasurePolicy {
    private fun Density.gap() = 8.dp.roundToPx()

    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val sign = measurables.first().measure(Constraints())
        val from = sign.width + gap()
        val room = if (constraints.hasBoundedWidth) (constraints.maxWidth - from).coerceAtLeast(0) else Constraints.Infinity
        val own = measurables.drop(1).firstOrNull { it.maxIntrinsicWidth(Constraints.Infinity) <= room } ?: measurables[1]
        val said = own.measure(Constraints(maxWidth = room))
        val high = maxOf(sign.height, said.height, constraints.minHeight)
        return layout(from + said.width, high) {
            sign.placeRelative(0, (high - sign.height) / 2)
            said.placeRelative(from, (high - said.height) / 2)
        }
    }

    private fun IntrinsicMeasureScope.wide(sign: IntrinsicMeasurable, words: IntrinsicMeasurable) =
        sign.maxIntrinsicWidth(Constraints.Infinity) + gap() + words.maxIntrinsicWidth(Constraints.Infinity)

    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) = wide(measurables.first(), measurables[1])
    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) = wide(measurables.first(), measurables.last())
}

/** A sign of What Ran. The words beside it say the same. */
@Composable
private fun RanSign(sign: ChatRan.Sign, size: Dp) = when (sign) {
    ChatRan.Sign.Passed -> StatusGlyph(Status.Done, size = size, silent = true)
    ChatRan.Sign.Before -> StatusGlyph(Status.Limit, size = size, silent = true)
    ChatRan.Sign.Running -> TurningRing(size = size, tint = ink.muted)
    ChatRan.Sign.Failed -> Ringed("m5.8 5.8 4.4 4.4M10.2 5.8l-4.4 4.4", ink.danger, size)
    ChatRan.Sign.Unfinished -> Ringed("M5.3 8h5.4", ink.muted, size)
    ChatRan.Sign.Unknown -> Ringed("M6.2 6.5a1.85 1.85 0 1 1 2.85 1.55c-.75.45-1.05.75-1.05 1.35M8 11.35v.01", ink.muted, size)
    ChatRan.Sign.Commands -> Sign(S.Prompt, tint = ink.muted, size = size)
    ChatRan.Sign.Pictures -> Glyph(G.Image, tint = ink.muted, size = size)
    ChatRan.Sign.Recording -> Glyph(G.CirclePlay, tint = ink.muted, size = size)
    ChatRan.Sign.Allowed -> Glyph(G.Check, tint = ink.muted, size = size)
    ChatRan.Sign.Refused -> Glyph(G.X, tint = ink.muted, size = size)
}

/** [path] in a ring, on a grid of 16: drawn as the check and the clock of [StatusGlyph], among which it stands. */
@Composable
private fun Ringed(path: String, tint: Color, size: Dp) = Spacer(Modifier.size(size).drawWithCache {
    val inside = PathParser().parsePathString(path).toPath()
    val factor = this.size.minDimension / 16
    val pen = Stroke(1.4f, cap = StrokeCap.Round, join = StrokeJoin.Round)
    onDrawBehind {
        scale(factor, factor, Offset.Zero) {
            drawCircle(tint, 6.4f, Offset(8f, 8f), style = pen)
            drawPath(inside, tint, style = pen)
        }
    }
})

/** What ran in a finished turn, in a sheet as high as its rows, and as the window with the output of a run in their place. The conversation under it stays where it was
 * read. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChatRanSheet(room: ChatRoom) {
    val place = room.ran
    val turn = place.turn ?: return
    val rows = place.run == null
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    var going by remember { mutableStateOf(false) }
    // A second press while it goes is not a second way back, and a sheet that was caught on its way down stays.
    fun go() {
        if (going) return
        going = true
        scope.launch { state.hide() }.invokeOnCompletion {
            going = false
            if (!state.isVisible) place.close()
        }
    }
    ModalBottomSheet(place::close, Modifier.statusBarsPadding().sheetEdge().testTag("ran-sheet"), state, sheetMaxWidth = Measure.page, containerColor = ink.sheet,
        contentColor = ink.text, dragHandle = if (lowWindow) null else { { BottomSheetDefaults.DragHandle() } }, contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = rows)) {
        BackHandler(!rows) { place.leave() }
        Column((if (prefs.reduceMotion) Modifier else Modifier.animateContentSize()).fillMaxWidth().then(if (rows) Modifier else Modifier.fillMaxHeight())
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
            .padding(top = if (lowWindow) Measure.gap else 0.dp)) { RanPage(room, turn, ::go) }
    }
}

/** What stands in it: a row for each run of tests, build and check in [turn] with how it ended, then what else ran, what was seen and what was allowed; or the run
 * that was opened there. A command without a row of its own is in the turn. */
@Composable
internal fun ColumnScope.RanPage(room: ChatRoom, turn: String, close: () -> Unit) {
    val place = room.ran
    val ran = ranOf(room.items.firstOrNull { it.id == turn })
    val make = ranRows(room)
    val told = remember(ran, room.items) { ran?.let(make).orEmpty() }
    // As they were told last: they are seen still while the conversation comes anew.
    val last = remember(turn) { arrayOf(told) }
    if (told.isNotEmpty()) last[0] = told
    // Its turn is no longer there: it was gone back over.
    val gone = told.isEmpty() && room.ready
    LaunchedEffect(gone) { if (gone) place.close() }
    // As its turn tells it now: one that went on may have ended since.
    val run = place.run?.let { opened -> ran?.runs?.firstOrNull { it.id == opened.id } ?: opened }
    val scroll = rememberScrollState()
    val shows = prefs.chatSteps
    RanHead(room, run, place::leave, close)
    if (run != null) key(run.id) { RanOutput(room, run) } else RanRows(room, last[0], scroll) {
        room.openCommands(turn, shows)
        close()
    }
}

/** The sheet's name; of an open run its command and how it ended, with the way back. */
@Composable
private fun RanHead(room: ChatRoom, run: ChatRan.Run?, back: () -> Unit, close: () -> Unit) =
    Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).padding(start = if (run == null) Measure.margin else 4.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (run != null) HeadControl(G.ChevronLeft, t(R.string.back), tag = "ran-back", onClick = back)
        Column(Modifier.weight(1f).padding(end = Measure.gap).semantics(mergeDescendants = true) { heading() }.testTag("ran-title")) {
            NameText(run?.what ?: t(R.string.ran_title), style = Type.title, maxLines = if (run == null) 2 else 1)
            if (run != null) RanEnd(room, run, run.place?.words)
        }
        HeadControl(G.X, t(R.string.close), tag = "ran-close", onClick = close)
    }

/** How a run ended; of one that goes on, for how long it has. [before] it stands which of several repositories that was in, where nothing over it says so. */
@Composable
private fun RanEnd(room: ChatRoom, run: ChatRan.Run, before: String? = null) =
    Quiet(listOfNotNull(before, if (run.began == null) run.ended else run.ended(clockOf(room.host), appWords())).joinToString(" · "))

/** The command of a run and how that ended. Which of several repositories it was in stands after the command where one line has room for both, else before how it
 * ended: no name is cut, and a long command keeps the whole width. */
@Composable
private fun ColumnScope.RanWhat(room: ChatRoom, run: ChatRan.Run) {
    val style = LocalTextStyle.current.merge(Type.row.copy(fontFamily = FontFamily.Monospace))
    @Composable fun command(modifier: Modifier = Modifier) = Text(run.what, modifier, style = style, maxLines = if (largeText) 6 else 3, overflow = TextOverflow.Ellipsis)
    val place = run.place ?: return run {
        command()
        RanEnd(room, run)
    }
    val measurer = rememberTextMeasurer(2)
    val quiet = LocalTextStyle.current.merge(Type.second)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val wide = listOf(run.what to style, place.after to quiet).sumOf { (words, style) -> measurer.measure(words, style, softWrap = false, maxLines = 1).size.width }
        val beside = wide + with(LocalDensity.current) { RAN_PLACE.roundToPx() } <= constraints.maxWidth
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            if (beside) Row(horizontalArrangement = Arrangement.spacedBy(RAN_PLACE)) {
                command(Modifier.alignByBaseline())
                Quiet(place.after, Modifier.alignByBaseline())
            } else command()
            RanEnd(room, run, place.words.takeUnless { beside })
        }
    }
}

@Composable
private fun ColumnScope.RanRows(room: ChatRoom, rows: List<ChatRan.Row>, scroll: ScrollState, openTurn: () -> Unit) =
    Column(Modifier.fillMaxWidth().weight(1f, fill = false).scrolls(scroll).padding(bottom = Measure.gap)) {
        for ((at, row) in rows.withIndex()) key(row.key) {
            if (at > 0) RanRule()
            RanRow(room, row, openTurn)
        }
    }

@Composable
private fun RanRule(modifier: Modifier = Modifier) = Box(modifier.padding(horizontal = Measure.margin).fillMaxWidth().height(1.dp).background(Plane.line))

/** The room of a row's sign, and from it to the words. */
private val RAN_SIGN = 20.dp
private val RAN_GAP = 12.dp
/** From a command to the repository it was in. */
private val RAN_PLACE = 8.dp

@Composable
private fun RanRow(room: ChatRoom, row: ChatRan.Row, openTurn: () -> Unit) {
    val tag = Modifier.testTag("ran-row-${row.key}")
    when (row) {
        is ChatRan.Row.Untested -> RanLine(ChatRan.Sign.Unfinished, tag) { Text(row.words, style = Type.row) }
        is ChatRan.Row.Ran -> RanLine(row.run.sign, tag, t(R.string.ran_open_output), { room.ran.open(row.run) }) {
            RanWhat(room, row.run)
            if (row.run.more.isNotEmpty()) Quiet(row.run.more)
        }
        is ChatRan.Row.Rest -> RanLine(null, tag, t(R.string.ran_open_turn), openTurn) {
            WordsAndEnd(Type.row, gap = 12.dp, end = row.failed?.let { failed -> { Quiet(failed) } }) { Text(row.words, style = Type.row) }
        }
        // As far in as the words of the others.
        is ChatRan.Row.Pictures -> ChatStrip(room, row.all, tag.padding(start = Measure.margin + RAN_SIGN.grown() + RAN_GAP, end = Measure.margin, top = 12.dp, bottom = 12.dp))
        is ChatRan.Row.Clip -> RanLine(ChatRan.Sign.Recording, tag) {
            NameText(row.words)
            NameText(row.path, color = ink.muted, style = Type.second)
        }
        is ChatRan.Row.Answer -> RanLine(row.sign, tag) {
            Text(row.words, style = Type.row)
            row.who?.let { Quiet(it) }
        }
        is ChatRan.Row.Note -> RanLine(null, tag) { Quiet(row.words) }
    }
}

@Composable
private fun Quiet(words: String, modifier: Modifier = Modifier) = Text(words, modifier, color = ink.muted, style = Type.second.merge(FIGURES))

/** One row: its sign in a column of their own, its words, and the arrow of what a press [opens]. */
@Composable
private fun RanLine(sign: ChatRan.Sign?, modifier: Modifier, opens: String? = null, press: (() -> Unit)? = null, words: @Composable ColumnScope.() -> Unit) =
    Row(modifier.fillMaxWidth().then(if (press == null) Modifier.semantics(mergeDescendants = true) {} else Modifier.clickable(onClickLabel = opens, role = Role.Button, onClick = press))
        .heightIn(min = 52.dp).padding(horizontal = Measure.margin, vertical = 9.dp), Arrangement.spacedBy(RAN_GAP), Alignment.CenterVertically) {
        Box(Modifier.width(RAN_SIGN.grown()), contentAlignment = Alignment.Center) { if (sign != null) RanSign(sign, 18.dp.grown()) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp), content = words)
        if (press != null) Glyph(G.ChevronRight, tint = ink.muted, size = 16.dp.grown())
    }

/** How many bytes are missing at the beginning of what a step printed. */
private val ChatItem.missing: Long get() = (json.opt("cut") as? Number)?.toLong()?.coerceAtLeast(0) ?: 0

/** A run opened in What Ran: its command whole, what there is to know of it, and what it printed, from the end of that on. The phone holds the end of a long
 * output; the rest is asked for as this opens. */
@Composable
private fun ColumnScope.RanOutput(room: ChatRoom, run: ChatRan.Run) {
    val place = room.ran
    val held = room.items.firstOrNull { it.id == run.step }
    val goes = held?.state == "doing"
    // Of one that goes on what the phone holds, which grows.
    val step = if (goes) held else place.whole ?: held
    // There is more of it on the computer than here.
    val misses = !goes && place.whole == null && (held == null || held.missing > 0)
    LaunchedEffect(misses) { if (misses) place.fetch() }
    val out = step?.out.orEmpty()
    val missing = step?.missing ?: 0
    val parts = remember(out, missing) { printed(out, missing) }
    // Over the parts the command and what stands for the missing ones, and under them the end.
    val end = parts.size + 2
    val list = rememberLazyListState(end)
    // How it ended is told at its end. That stays in sight as more of it comes, until someone goes up, however little, and again once they are back at it.
    var follow by rememberSaveable { mutableStateOf(true) }
    DisposableEffect(parts) {
        if (follow && !list.isScrollInProgress) list.requestScrollToItem(end)
        onDispose {}
    }
    LaunchedEffect(list) {
        var stood: OutputStand? = null
        snapshotFlow { OutputStand(list) }.collect { now ->
            val before = stood
            stood = now
            when {
                !now.more -> follow = true
                // Where nothing else changed someone moved it: a finger, a wheel, or what reads the screen out.
                before != null && before.items == now.items && before.room == now.room && before.at != now.at -> follow = false
                follow && !now.moves -> list.requestScrollToItem(now.items - 1)
            }
        }
    }
    LazyColumn(Modifier.fillMaxWidth().weight(1f).testTag("ran-output"), list, PaddingValues(start = Measure.margin, end = Measure.margin, bottom = Measure.margin)) {
        item("command") { RanCommand(step?.copied?.ifEmpty { null } ?: run.typed, run.more) }
        item("missing") {
            when {
                // What was asked for without a connection comes with the next one.
                misses && (place.refused || !room.there) -> Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).clickable(role = Role.Button, onClick = place::fetch)
                    .testTag("ran-again"), contentAlignment = Alignment.CenterStart) { Text(t(R.string.card_not_fetched), color = ink.warning, style = Type.second) }
                misses -> Box(Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("ran-reads"), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp) }
                !goes && missing > 0 -> Quiet(t(R.string.ran_cut, sized(LocalContext.current, missing)), Modifier.padding(bottom = 12.dp).testTag("ran-cut"))
                !goes && parts.isEmpty() -> Quiet(t(R.string.ran_no_output), Modifier.testTag("ran-nothing"))
            }
        }
        items(parts, { it.at }, { "part" }) { part ->
            SelectionContainer { Text(part.text, Modifier.fillMaxWidth(), color = ink.muted, style = Type.code) }
        }
        item("end") { Spacer(Modifier.height(1.dp)) }
    }
}

/** How much is in a list, how much of that it has room for and from where on, whether more comes after it, and whether it is being moved. */
private data class OutputStand(val items: Int, val room: IntSize, val at: Pair<Int, Int>, val more: Boolean, val moves: Boolean) {
    constructor(list: LazyListState) : this(list.layoutInfo.totalItemsCount, list.layoutInfo.viewportSize, list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset,
        list.canScrollForward, list.isScrollInProgress)
}

@Composable
private fun RanCommand(command: String, more: String) = Column(Modifier.fillMaxWidth()) {
    Row {
        SelectionContainer(Modifier.weight(1f).padding(vertical = 10.dp)) { Text(command, Modifier.testTag("ran-command"), color = ink.text, style = Type.code) }
        ChatCopyButton(command, Modifier.testTag("ran-copy"), t(R.string.chat_copy_command))
    }
    if (more.isNotEmpty()) Quiet(more, Modifier.testTag("ran-more"))
    Box(Modifier.padding(vertical = 12.dp).fillMaxWidth().height(1.dp).background(Plane.line))
}

/** Some lines of an output, and in which part of all that was printed they begin. */
internal data class Printed(val at: Long, val text: String)

/** An output in parts, each laid out as it comes into sight, without the empty lines at its end. [missing] is how much of it is not here, at its beginning. A part
 * begins with the first line that begins in its [block] of all that was printed: so the same lines stay the same part as more is printed after them, and as those
 * that were missing come before them. Of a line that is longer than a block, a part begins with that. */
internal fun printed(out: String, missing: Long, block: Int = 1_024): List<Printed> {
    val last = out.indexOfLast { it != '\n' && it != '\r' } + 1
    if (last == 0) return emptyList()
    val parts = ArrayList<Printed>()
    /** The open part, and where it begins. */
    var open = missing / block
    var from = 0
    /** The last block that began within a line, and where. */
    var amid = open
    var cut = 0
    var bytes = missing
    fun close(until: Int, next: Long, at: Int) {
        parts += Printed(open, out.substring(from, until).removeSuffix("\r"))
        open = next
        from = at
    }
    var at = 0
    while (at < last) {
        val now = bytes / block
        if (now > open) {
            // No line begins in a block that one runs through.
            if (amid in open + 1 until now) close(cut, amid, cut)
            if (now > open) if (out[at - 1] == '\n') close(at - 1, now, at) else if (amid != now) {
                amid = now
                cut = at
            }
        }
        val letter = out.codePointAt(at)
        bytes += when { letter < 0x80 -> 1; letter < 0x800 -> 2; letter < 0x10000 -> 3; else -> 4 }
        at += Character.charCount(letter)
    }
    close(last, open, last)
    return parts
}
