package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.lowWindow
import kotlinx.coroutines.launch
import org.json.JSONObject

// What goes on in a chat now, and where that is said: what its agent does in the last line of the conversation; and over the field, in one row, the list of what it set out
// to do and what works by itself. Nothing else says any of it.

/** The last line of a conversation, among its rows. */
internal const val NOW = "now"

/** What that line says: the program's [words], or the phone's [own]. [since] when it goes on, or [until] when it waits, by the computer's clock. [step]: the step or the
 * thought it speaks of. */
internal data class LastLine(val words: String = "", @param:StringRes val own: Int = 0, val since: Long? = null, val until: Long? = null, val step: String? = null)

/** What stands under the [last] row of a conversation while its agent does something. [going] is what the program in its Terminal is had to show meanwhile. None where that
 * row is the step or the thought it speaks of, or lies in that: it says the same. None where the agent waits for sub-agents and the field says so ([beside]). A program of
 * before 0.48 does not tell what its agent does ([tells]): then that is its turn, but for a step at work, which says so itself. */
internal fun lastLine(state: ChatState?, @StringRes going: Int?, last: ChatRow?, beside: Boolean, tells: Boolean): LastLine? {
    if (going != null) return LastLine(own = going)
    if (state == null) return null
    if (state.phase == "compacting") return LastLine(own = R.string.compacting, since = state.compacting)
    val row = when (last) {
        is ChatRow.Step -> last.item
        is ChatRow.Thought -> last.item
        is ChatRow.Crew -> last.items.firstOrNull { it.id == state.now?.item }
        else -> null
    }
    val now = state.now
    return when {
        now != null -> LastLine(now.text, since = now.since, until = now.until, step = now.item)
            .takeUnless { now.agents > 0 && beside || row != null && now.item != null && (row.id == now.item || row.within == now.item) }
        tells || state.phase !in setOf("starting", "working", "stopping") || row != null && (row.open || row.state == "doing") -> null
        else -> LastLine(own = R.string.kit_working, since = state.began?.takeIf { it > 0 })
    }
}

@Composable
internal fun LastLineRow(room: ChatRoom, line: LastLine) = NowLine(room,
    if (line.own != 0) t(line.own) else saidNow(line.words, line.step?.let(room.line::item)), line.since, Modifier.testTag("chat-now"), line.until,
    // Of a stop that is not heard it says what the next one does.
    whole = room.state?.phase == "stopping")

/** What the agent does now, in [words], with the time behind them. It is as high as what stands under an answer: that has its place as the turn ends. [open]: whether
 * more of it stands under it, where there is more, which a [press] opens and folds. [whole]: nothing of the words is cut. */
@Composable
internal fun NowLine(room: ChatRoom, words: String, since: Long?, modifier: Modifier = Modifier, until: Long? = null, open: Boolean? = null, whole: Boolean = false,
    press: (() -> Unit)? = null) {
    // Of a computer that is not reached nobody knows whether it still does.
    val there = room.knows
    WorkRow(modifier.fillMaxWidth(), { TurningRing(size = Work.mark.grown(), still = prefs.reduceMotion || !there) }, press, open?.let { folded(it) }, over = NOW_OVER) {
        Row(Modifier.weight(1f), Arrangement.spacedBy(Measure.gap)) {
            Text(words, Modifier.weight(1f, fill = false).alignByBaseline(), color = ink.muted, style = Type.row, maxLines = if (whole) Int.MAX_VALUE else if (largeText) 2 else 1,
                overflow = TextOverflow.Ellipsis)
            if (there) Since(room, since, Modifier.alignByBaseline(), until)
            if (open != null) AtFirstLine(Type.row, width = 14.dp) { Glyph(G.ChevronRight, Modifier.rotate(if (open) 90f else 0f), tint = ink.muted, size = 14.dp.grown()) }
        }
    }
}

/** Over and under the words of that line: with one line of them it is a touch target. */
private val NOW_OVER = 14.dp

/** For how long something goes on, by its room's clock; while there is an [until] ahead, in how long it is tried again. It alone is drawn anew each second. */
@Composable
internal fun Since(room: ChatRoom, since: Long?, modifier: Modifier = Modifier, until: Long? = null) {
    if (since == null && until == null) return
    val now = clockOf(room)
    val left = if (until == null) 0 else until - now
    val words = when {
        left > 0 -> t(R.string.now_in, duration(left + 999))
        since != null && now - since >= 1_000 -> duration(now - since)
        else -> return
    }
    Count(words, ink.muted, modifier)
}

/** One of the things the agent set out to do, in the words for it as it stands. */
internal data class Todo(val words: String, val state: State) {
    enum class State { Next, Doing, Done }

    companion object {
        fun of(step: JSONObject): Todo {
            val state = when (step.optString("state")) {
                "done" -> State.Done
                "doing" -> State.Doing
                else -> State.Next
            }
            val does = (step.opt("does") as? String)?.takeIf { state == State.Doing && it.isNotBlank() }
            return Todo(visible(does ?: step.opt("text") as? String ?: "", breaks = false).lines().joinToString(" ") { it.trim() }.trim(), state)
        }
    }
}

/** The list of these, from its [item]. */
internal class Todos(val item: ChatItem) {
    val steps: List<Todo> = planSteps(item).map(Todo::of)
    val done: Int = steps.count { it.state == Todo.State.Done }
    /** The one it is at: that under way, else the first that is not done; none once all are. */
    val at: Int? = (steps.indexOfFirst { it.state == Todo.State.Doing }.takeIf { it >= 0 } ?: steps.indexOfFirst { it.state != Todo.State.Done }).takeIf { it >= 0 }
    /** "2/5". */
    val count: String get() = "$done/${steps.size}"
}

/** Over the field while there is something to show, and in one row: the list of what the agent does, which a press opens in its place, and what works by itself ([going]).
 * While the keyboard is [up] the list keeps to its row, whatever was chosen. [high] is the height of all of the chat. */
@Composable
internal fun LiveRow(room: ChatRoom, todos: Todos?, going: List<ChatItem>, up: Boolean, high: () -> Int, modifier: Modifier) =
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(Measure.gap), Alignment.Bottom) {
        if (todos != null) TodosCard(room, todos, alone = going.isEmpty(), up, high, Modifier.weight(1f))
        if (going.isNotEmpty()) GoingCard(room, going, beside = todos != null)
    }

/** The step the agent is at and how much of its list is done; opened, its steps over that. The row stays where it is: a second press on the same spot folds the list. */
@Composable
private fun TodosCard(room: ChatRoom, todos: Todos, alone: Boolean, up: Boolean, high: () -> Int, modifier: Modifier) {
    val settings = prefs
    val keyboard = LocalSoftwareKeyboardController.current
    val press = remember { MutableInteractionSource() }
    val open = settings.todosOpen && !up
    // At rest nothing is under way, whatever the list says.
    val works = room.state?.working == true && room.knows
    val at = todos.at?.let(todos.steps::get)
    val words = at?.words ?: t(R.string.now_all_done)
    val spoken = t(R.string.now_todos_spoken, todos.done, todos.steps.size, words)
    val stands = folded(open)
    Box(modifier) {
        Layout(listOf({ if (open) TodoSteps(todos, works) }, {
            OneRow {
                Row(Modifier.fillMaxWidth().heightIn(min = Measure.line).indication(press, LocalIndication.current).clearAndSetSemantics {}
                    .padding(horizontal = Measure.inset, vertical = 6.dp), Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
                    TodoSign(at?.state ?: Todo.State.Done, works)
                    Text(words, Modifier.weight(1f), color = if (at == null) ink.muted else ink.text, style = Work.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (alone && works) Since(room, room.state?.began?.takeIf { it > 0 })
                    Count(todos.count, ink.muted)
                    Glyph(if (open) G.ChevronDown else G.ChevronUp, tint = ink.muted, size = 16.dp.grown())
                }
            }
        }), Modifier.padding(vertical = (Measure.target - Measure.line) / 2).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised)) { (steps, line), constraints ->
            val row = line.first().measure(constraints.copy(minHeight = 0))
            // A half row says that there are more than five of them.
            val each = Type.row.lineHeight.toPx() + (STEP_OVER * 2).toPx()
            val most = minOf(if (todos.steps.size > 5) each * 5.5f else Float.MAX_VALUE, high() * .4f, (constraints.maxHeight - row.height).toFloat())
            val list = steps.firstOrNull()?.takeIf { most >= each }?.measure(Constraints(row.width, row.width, 0, most.toInt()))
            val top = list?.height ?: 0
            layout(row.width, top + row.height) {
                list?.placeRelative(0, 0)
                row.placeRelative(0, top)
            }
        }
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(Measure.target).clickable(press, null, onClickLabel = if (open) null else t(R.string.kit_steps), role = Role.Button) {
            // Over the keyboard there is no room for it: that goes, and the list comes.
            settings.todosOpen(!open)
            if (up) keyboard?.hide()
        }.semantics {
            contentDescription = spoken
            stateDescription = stands
        }.testTag("chat-todos"))
    }
}

/** The steps in their order, from the one it is at; it stays with that as it goes on, until somebody looks for another. */
@Composable
private fun TodoSteps(todos: Todos, works: Boolean) {
    val from = ((todos.at ?: todos.steps.size) - 1).coerceAtLeast(0)
    val list = remember(todos.item.id) { LazyListState(from) }
    var moved by remember(list) { mutableStateOf(false) }
    val touch = remember(list) {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source == NestedScrollSource.UserInput) moved = true
                return Offset.Zero
            }
        }
    }
    val still = prefs.reduceMotion
    LaunchedEffect(list, from) { if (!moved) if (still) list.scrollToItem(from) else list.animateScrollToItem(from) }
    LazyColumn(Modifier.nestedScroll(touch).fades(12.dp, vertical = true, { if (list.canScrollBackward) 0f else 1f }, { if (list.canScrollForward) 0f else 1f })
        .testTag("chat-todos-list"), list, PaddingValues(top = 4.dp)) {
        itemsIndexed(todos.steps, key = { at, _ -> at }) { _, step -> TodoStep(step, works, Modifier.padding(horizontal = Measure.inset)) }
    }
}

/** Over and under the words of a step. */
private val STEP_OVER = 7.dp

/** A step of the list: done, it is struck through; the one under way has strong letters, and a ring while the agent [works]. */
@Composable
internal fun TodoStep(step: Todo, works: Boolean, modifier: Modifier = Modifier) {
    val (doing, done) = (step.state == Todo.State.Doing) to (step.state == Todo.State.Done)
    val stands = (if (done) R.string.finished else R.string.kit_working.takeIf { doing && works })?.let { t(it) }
    Row(modifier.fillMaxWidth().semantics(mergeDescendants = true) { if (stands != null) stateDescription = stands }.padding(vertical = STEP_OVER), Arrangement.spacedBy(Measure.gap)) {
        AtFirstLine(Type.row, width = 18.dp) { TodoSign(step.state, works) }
        NameText(step.words, Modifier.weight(1f), color = if (done) ink.muted else ink.text, maxLines = if (largeText) 4 else 2,
            style = if (done) Type.row.copy(textDecoration = TextDecoration.LineThrough) else if (doing) Type.row.copy(fontWeight = FontWeight.SemiBold) else Type.row)
    }
}

@Composable
private fun TodoSign(state: Todo.State, works: Boolean) {
    val size = 18.dp.grown()
    when {
        state == Todo.State.Done -> Glyph(G.CircleCheck, tint = ink.muted, size = size)
        state == Todo.State.Doing && works -> TurningRing(size = size)
        else -> Glyph(G.Circle, tint = ink.quiet, size = size)
    }
}

/** What is left of its list in a finished turn that is opened: how much of it was done, and a press shows its steps. */
@Composable
internal fun TodosRow(room: ChatRoom, item: ChatItem) {
    val todos = remember(item) { Todos(item) }
    val open = room.opened[item.id] == true
    Column {
        FoldLine(t(R.string.panel_todos) + " " + todos.count, open, Modifier.testTag("todos-${item.id}"), among = true) { room.opens(item.id, !open, "p" + item.id) }
        if (open) Column(Modifier.padding(start = Work.words, bottom = 6.dp)) { for (step in todos.steps) TodoStep(step, works = false) }
    }
}

/** What works by itself: how many sub-agents and commands, and a press shows them. [beside] the list there is room for the sign and their number. */
@Composable
private fun GoingCard(room: ChatRoom, going: List<ChatItem>, beside: Boolean) {
    val agents = going.helpers().size
    val one = going.singleOrNull()?.takeIf { agents == 0 }
    val words = if (one != null) goesBy(one) else workWords(agents, going.size - agents)
    val code = one != null && one.about == null && !one.worded
    val waits = room.state?.now?.takeIf { it.agents > 0 && agents > 0 }
    val press = remember { MutableInteractionSource() }
    Box(Modifier.heightIn(min = Measure.target).clickable(press, null, onClickLabel = t(R.string.now_shows), role = Role.Button) { room.showsGoing = true }
        .semantics { contentDescription = words }.testTag("chat-going"), contentAlignment = Alignment.Center) {
        OneRow {
            Row(Modifier.heightIn(min = Measure.line).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised).indication(press, LocalIndication.current).clearAndSetSemantics {}
                .padding(horizontal = Measure.inset, vertical = 6.dp), Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
                if (agents > 0) TurningRing(size = 18.dp.grown(), still = prefs.reduceMotion || !room.knows) else Sign(S.Prompt, tint = ink.muted, size = 18.dp.grown())
                if (beside) Text(going.size.toString(), color = ink.text, style = Work.name.merge(FIGURES), maxLines = 1) else {
                    Text(words, Modifier.weight(1f, fill = false), color = ink.text, style = if (code) Type.code else Work.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (room.knows) Since(room, waits?.since ?: one?.let(room::since))
                }
            }
        }
    }
}

/** "2 sub-agents, 1 command". */
@Composable
internal fun workWords(agents: Int, commands: Int): String = listOfNotNull(agents.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.now_agents, it, it) },
    commands.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.now_commands, it, it) }).joinToString(", ")

/** What works by itself, in a sheet of half the height: each with what it does now, for how long, and its Stop, a command with the last lines it printed; and one for all at its foot. A
 * press on one shows it in the conversation, of whose work so much [shows]. Once nothing works any more the sheet goes by itself. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun WorkingNow(room: ChatRoom, shows: String) {
    if (!room.showsGoing) return
    val fleet = LocalFleet.current
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    var goes by remember { mutableStateOf(false) }
    fun go() {
        if (goes) return
        goes = true
        scope.launch { state.hide() }.invokeOnCompletion {
            goes = false
            if (!state.isVisible) room.showsGoing = false
        }
    }
    val going = room.going
    // While it goes down it shows what it did last.
    val last = remember { arrayOf(going) }
    if (going.isNotEmpty()) last[0] = going
    val over = going.isEmpty() && room.ready
    LaunchedEffect(over) { if (over) go() }
    val window = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() }
    ModalBottomSheet({ room.showsGoing = false }, Modifier.statusBarsPadding().sheetEdge().testTag("going-sheet"), state, sheetMaxWidth = Measure.page, containerColor = ink.sheet,
        contentColor = ink.text, dragHandle = if (lowWindow) null else { { BottomSheetDefaults.DragHandle() } }, contentWindowInsets = { WindowInsets(0, 0, 0, 0) }) {
        Column(Modifier.fillMaxWidth().height(window * if (lowWindow) .85f else .5f)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)).padding(top = if (lowWindow) Measure.gap else 0.dp)) {
            Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).padding(start = Measure.margin, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                NameText(t(R.string.now_working), Modifier.weight(1f).semantics { heading() }, style = Type.title)
                HeadControl(G.X, t(R.string.close), tag = "going-close", onClick = ::go)
            }
            val asking = remember(room.items) { thatAsk(room.items) }
            val rows = buildList {
                goingRows(room, last[0], emptyList(), asking, printed = if (last[0].size > 1) 3 else FIT) { step ->
                    val leads = room.host.sessions[room.terminal]?.let { fleet.leads(it, room, step) }
                    if (leads != null) leads() else room.show(step, shows)
                    go()
                }
            }
            LazyColumn(Modifier.weight(1f).fillMaxWidth()) { items(rows, key = { it.key }) { it.content() } }
            val stoppable = last[0].filter(::stops)
            if (stoppable.size > 1) PlainAnswer(t(R.string.strip_stop_all), Modifier.padding(horizontal = Measure.margin, vertical = Measure.gap), "going-stop-all", danger = true,
                enabled = room.there) { room.stopAll(stoppable) }
        }
    }
}
