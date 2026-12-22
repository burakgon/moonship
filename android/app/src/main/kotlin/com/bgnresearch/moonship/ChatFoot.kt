package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StepLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.atMost
import com.bgnresearch.moonship.kit.tells
import com.bgnresearch.moonship.kit.yields
import kotlinx.coroutines.delay

/** What the one plane over a chat's field shows: the first of these that has something to say, and never two. */
internal enum class Over {
    /** The computer is not reached, or the chat is not. */
    Net,
    /** Commands or files the word being written may mean. */
    Suggestions,
    /** What the agent waits on. */
    Card,
    /** The two ways to say what is written while the agent works; of a waiting message that is being changed, to leave it or to put it back. */
    Ways,
    /** What the agent is at, and what goes on beside it. */
    Step,
    Nothing;

    companion object {
        fun of(net: Boolean, suggestions: Boolean, card: Boolean, ways: Boolean, step: Boolean): Over = when {
            net -> Net
            suggestions -> Suggestions
            card -> Card
            ways -> Ways
            step -> Step
            else -> Nothing
        }
    }
}

/** What the round button in the field does. */
internal enum class Act { Send, Queue, Stop, None }

/** What becomes of the words in a chat's field, by what the chat does now. */
internal data class Saying(
    /** A turn runs. */
    val working: Boolean = false,
    /** A card waits for an answer: a message of its own is read after it. */
    val asks: Boolean = false,
    /** The agent reads what is said into its turn at its next step. */
    val steers: Boolean = false,
    /** What is said can wait for the turn's end. */
    val queues: Boolean = true,
    /** The turn can be stopped from here, now. */
    val stops: Boolean = false,
    val empty: Boolean = true,
    /** The words are the no to the card that stands. */
    val instead: Boolean = false,
    /** They are a command of Moonship's, which runs at once. */
    val runs: Boolean = false,
    /** They are one of the agent's own commands: never read into the turn that runs, but a turn of its own after it. */
    val command: Boolean = false,
    /** A waiting message is being changed in the field. */
    val changing: Boolean = false,
) {
    /** Whether what is said with Return or the round button goes now, and does not wait in the queue. */
    val now: Boolean get() = instead || runs || !asks && (!working || steers && !command)
    /** Whether there are two ways on from here: they stand over the field, each by its name. */
    val ways: Boolean get() = changing || working && steers && queues && !empty && !instead && !runs && !command

    /** Stop is there only while a turn runs, and only where the words have their ways to go elsewhere. */
    fun act(over: Over): Act = when {
        working && stops && (empty || over == Over.Ways) -> Act.Stop
        over == Over.Ways -> Act.None
        changing || working && !now -> Act.Queue
        else -> Act.Send
    }
}

/** What the agent waits on. */
internal sealed interface FootCard {
    /** Tells one card from the next. */
    val key: String

    /** An approval, or a question. */
    data class Asks(val ask: ChatAsk) : FootCard { override val key get() = ask.item.id }
    /** Its plan stopped it. */
    data object PlanStopped : FootCard { override val key get() = "plan" }
    /** It is not signed in, or a limit is reached. */
    data object Blocked : FootCard { override val key get() = "blocked" }
}

/** Of all that waits what the person is asked comes first. */
private val ChatRoom.card: FootCard?
    get() = asked?.let(FootCard::Asks) ?: FootCard.PlanStopped.takeIf { stopsAtPlan } ?: FootCard.Blocked.takeIf { blocked != null }

/** What stands under a conversation: one plane, which shows one thing at a time, and under it the one row with the field. That row is
 * never taken apart, whatever comes over it: words being written keep their field and their keyboard. */
@Composable
internal fun ChatFoot(state: WorkspaceState, session: Session, room: ChatRoom) {
    val writing = room.writing
    val chat = room.state
    val there = room.host.online
    val up = keyboardUp()
    val focuses = LocalFocusManager.current
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    // The keyboard is up for this field, and for no other.
    val typing = focused && up
    val card = room.card
    val asks = room.asking != null
    val can = chat?.can.orEmpty()
    val saying = Saying(
        // The agent asks also after its turn, and before its first (trust in a folder): then nothing runs that could be stopped or waited for.
        working = chat?.working == true && (!asks || chat.began != null), asks = asks, steers = "steer" in can, queues = can.isEmpty() || "queue" in can,
        stops = there && room.connected && "stop" in can, empty = writing.empty, instead = room.instead != null,
        runs = writing.alone && room.ours(writing.draft) != null, command = writing.quotes.isEmpty() && room.agents(writing.draft), changing = room.editing != null)
    val found = if (focused) suggestions(room, session) else null
    val going = room.background()
    val ended = stood(room.ended)
    val tight = crowded()
    val over = Over.of(!there || room.refused != null || ended, found?.shows == true, card != null, saying.ways && !tight, chat?.working == true || going.isNotEmpty())
    var page by remember { mutableStateOf<FootPage?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    val opens = { next: FootPage ->
        keyboard?.hide()
        if (next == FootPage.Context) room.panel = "context" else page = next
    }
    val does = ChatDoes(state, room, saying, opens)
    // A card that comes while nothing is written has the room of the keyboard. Words being written keep it, and the card waits under its title.
    LaunchedEffect(card?.key) { if (card is FootCard.Asks && typing && writing.empty) focuses.clearFocus() }
    Column(Modifier.fillMaxWidth()) {
        val margins = Modifier.padding(start = FOOT_SIDE, end = FOOT_SIDE, bottom = 4.dp)
        // The field and what is said at it have their room first, and what stands over them has what that leaves: nothing pushes the field
        // out of the window or under the system's bar.
        val slot = Modifier.weight(1f, fill = false)
        val line = slot.orAway().then(margins)
        when (over) {
            Over.Net -> FootNet(state, session, room, ended, line)
            Over.Suggestions -> if (found != null) SuggestionList(found, slot.orAway(scrolls = true).then(margins)) { does.choose(found, it) }
            Over.Card -> if (card != null) CardSlot(room, card, typing, line, slot) { focuses.clearFocus() }
            Over.Ways -> TwoWays(room, does, line)
            Over.Step -> WorkLine(room, saying.working, going, line.yields()) { page = it }
            Over.Nothing -> Unit
        }
        FootNotes(room, margins)
        // What is written stays in sight also where the conversation takes no words any more.
        if (room.writes || writing.unsaid) ChatComposer(state, session, room, saying, over, typing, focus, does, opens,
            // A question's own words have the keyboard: the room is theirs until it goes down.
            Modifier.awayWhile { up && !focused && (card as? FootCard.Asks)?.ask is ChatAsk.Question && over == Over.Card }) { focused = it }
        else StopRow(state, session, room, saying, over)
    }
    when (page) {
        FootPage.Starts -> ChatStartsWith(room) { page = null }
        FootPage.May -> MaySheet(room) { page = null }
        FootPage.Going -> GoingSheet(room) { page = null }
        FootPage.Steps -> room.plan()?.let { PlanSheet(it) { page = null } }
        FootPage.Clear -> Confirm(t(R.string.slash_clear_title), t(R.string.slash_clear_body), t(R.string.slash_clear_go), { page = null }) {
            page = null
            room.clear()
        }
        FootPage.Context, null -> Unit
    }
}

/** A conversation, the [feed], over its [foot]. While it is followed its end stands right over the foot, however high that becomes. Where
 * somebody scrolled up to read, the lines they read stay where they are: what comes into the foot covers what is under them. */
@Composable
internal fun OverFoot(list: LazyListState, follows: () -> Boolean, modifier: Modifier = Modifier, foot: @Composable () -> Unit, feed: @Composable () -> Unit) {
    val was = remember { intArrayOf(-1) }
    Layout(listOf(feed, foot), modifier) { (feeds, feet), constraints ->
        val low = feet.first().measure(constraints.copy(minHeight = 0))
        val grown = if (was[0] < 0) 0 else low.height - was[0]
        was[0] = low.height
        // The list is laid out from its end, so it would move with the foot.
        if (grown != 0 && !follows()) Snapshot.withoutReadObservation {
            if (!list.isScrollInProgress) list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset + grown)
        }
        val high = (constraints.maxHeight - low.height).coerceAtLeast(0)
        val over = feeds.first().measure(Constraints.fixed(constraints.maxWidth, high))
        layout(constraints.maxWidth, constraints.maxHeight) {
            over.place(0, 0)
            low.place(0, high)
        }
    }
}

/** What the foot leads to beyond itself. */
internal enum class FootPage {
    /** The model, the effort and the plan of the profile the chat runs in. */
    Starts,
    /** What fills the conversation. */
    Context,
    /** What each mode lets the agent do, in a line each. */
    May,
    /** What goes on beside the conversation. */
    Going,
    /** The steps of the plan. */
    Steps,
    /** Whether the conversation is to begin anew. */
    Clear,
}

/** A moment without a name is no end: the Terminal's program may only be starting anew. */
@Composable
private fun stood(gone: Boolean): Boolean {
    var stands by remember { mutableStateOf(false) }
    LaunchedEffect(gone) {
        if (gone) delay(1_000)
        stands = gone
    }
    return gone && stands
}

/** Whether the keyboard is up, for whatever field. */
@Composable
internal fun keyboardUp(): Boolean {
    val density = LocalDensity.current
    val keys = WindowInsets.ime
    val up by remember(density, keys) { derivedStateOf { keys.getBottom(density) > 0 } }
    return up
}

/** Whether the keyboard leaves hardly any room over it ([Measure.crowded]), on a phone on its side: what is written has all of that. Two ways on
 * have none over the field then: its round button says the words as Return does, and the two are there again once the keyboard is down. */
@Composable
private fun crowded(): Boolean {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    val low by remember(density, window, keys) { derivedStateOf { keys.getBottom(density).let { it > 0 && window - it < with(density) { Measure.crowded.roundToPx() } } } }
    return low
}

/** Is there only where there is room for all of it or, where it [scrolls], for one row: a strip of it would say nothing and take no press. It is
 * not taken apart meanwhile. */
private fun Modifier.orAway(scrolls: Boolean = false) = layout { measurable, constraints ->
    val most = constraints.maxHeight
    val row = (Measure.target + 4.dp).roundToPx()
    val placed = measurable.measure(constraints.copy(minHeight = 0, maxHeight = if (scrolls) maxOf(most, row) else Constraints.Infinity))
    val fits = if (scrolls) most >= row else placed.height <= most
    layout(placed.width, if (fits) placed.height else 0) { if (fits) placed.place(0, 0) }
}

/** Gives its room up while it is [away], and is there again after it as it was: its field is not made anew. */
private fun Modifier.awayWhile(away: () -> Boolean) = layout { measurable, constraints ->
    val placed = measurable.measure(constraints)
    if (away()) layout(placed.width, 0) {} else layout(placed.width, placed.height) { placed.place(0, 0) }
}

/** The way to the computer, to the chat on it, and to a conversation that ended in its Terminal while something was still written for it. */
@Composable
private fun FootNet(state: WorkspaceState, session: Session, room: ChatRoom, ended: Boolean, modifier: Modifier) {
    val refused = room.refused
    when {
        !room.host.online -> ConnectionLine(state.fleet, room.host, modifier, tag = "net")
        ended -> NetLine(Net.Failed, if (room.outbox.isEmpty()) t(R.string.foot_ended) else pluralStringResource(R.plurals.foot_ended_unsent, room.outbox.size, room.outbox.size), modifier, "chat-ended",
            t(R.string.chat_show_terminal)) { room.host.endTalk(session) }
        // Over an empty page its reason is said there, at length.
        refused != null -> NetLine(Net.Failed, if (room.items.isEmpty()) t(R.string.form_no_chat) else said(refused), modifier, "chat-refused",
            t(R.string.chat_try_again)) { room.attach() }
    }
}

/** What the agent waits on, in the plane's place. While one types in the field it is [folded] to its title, so that the words have the
 * room, and a press on that puts the keyboard down and has all of it back. An open one has margins of its own and is given the [slot]
 * alone: it is as high as that lets it, its answers are always in sight, and what they answer scrolls. */
@Composable
private fun CardSlot(room: ChatRoom, card: FootCard, folded: Boolean, modifier: Modifier, slot: Modifier, unfold: () -> Unit) {
    val window = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() }
    when (card) {
        is FootCard.Asks -> when (val ask = card.ask) {
            is ChatAsk.Allow -> if (folded) FoldedCard(visible(said(ask.item.title), breaks = false).ifEmpty { t(R.string.chat_allow_title) }, Status.Question, modifier, unfold)
            // Each card is met at its beginning, wherever the one before it was scrolled to.
            else key(ask.item.id) { AllowCard(room, ask, window * .6f, slot.atMost(.62f)) }
            is ChatAsk.Question -> if (folded) FoldedCard(visible(room.questionTitle(ask.item), breaks = false), Status.Question, modifier, unfold)
            else {
                val density = LocalDensity.current
                val keys = WindowInsets.ime
                // Nearly all the room while one's own words are written for it.
                val own by remember(density, keys) { derivedStateOf { keys.getBottom(density) > 0 } }
                QuestionCard(room, ask.item, slot.atMost(if (own) .92f else .74f))
            }
        }
        FootCard.PlanStopped -> if (folded) FoldedCard(planStopTitle(room), Status.Limit, modifier.yields(), unfold)
            else GoingOn(room, slot.atMost(.62f))
        FootCard.Blocked -> Box(slot.yields()) { Blocked(room) }
    }
}

@Composable
private fun FoldedCard(title: String, sign: Status, modifier: Modifier, unfold: () -> Unit) =
    AskPlane(sign, title, modifier, "card-folded", folded = true, unfold = unfold)

/** The two ways on, by their names. While the agent works: into its turn, or after it. Of a waiting message that is being changed: as it
 * was, or as it is now, both at its place. */
@Composable
private fun TwoWays(room: ChatRoom, does: ChatDoes, modifier: Modifier) {
    val writing = room.writing
    val ready = !writing.waits
    if (writing.editing != null) AnswerPair(t(R.string.foot_cancel_edit), t(R.string.foot_queue), writing::leave, { does.send(false) }, modifier,
        mainEnabled = ready && !writing.empty, busy = writing.waits, plainTag = "chat-cancel-edit", mainTag = "chat-queue-button")
    else AnswerPair(t(R.string.foot_send_now), t(R.string.foot_queue), { does.send(true) }, { does.send(false) }, modifier,
        plainEnabled = ready, busy = writing.waits, plainTag = "chat-send-now", mainTag = "chat-queue-button")
}

/** What the agent is at, in one line: the step of its plan and how far along that is, what goes on beside it and for how long; or, once its
 * turn is over, what it left going on. A press opens what there is to read about it. */
@Composable
private fun WorkLine(room: ChatRoom, working: Boolean, going: List<ChatItem>, modifier: Modifier, open: (FootPage) -> Unit) {
    val steps = room.plan()?.let(::planSteps).orEmpty()
    val at = steps.indexOfFirst { it.optString("state") == "doing" }.takeIf { it >= 0 } ?: steps.indexOfFirst { it.optString("state") != "done" }
    val agents = going.count { it.json.optString("verb") == "agent" }
    val shells = going.size - agents
    val beside = listOfNotNull(agents.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.strip_agents, it, it) },
        shells.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.strip_shells, it, it) }).joinToString(" · ")
    val began = room.state?.began?.takeIf { working && it > 0 } ?: going.mapNotNull { item -> item.json.optLong("began", 0).takeIf { it > 0 } }.minOrNull()
    val now = clockOf(room.host)
    val time = began?.let { now - it }?.takeIf { it >= 1_000 }?.let { duration(it) }
    val ids = going.mapTo(HashSet()) { it.id }
    val asks = going.isNotEmpty() && room.items.any { it.kind == "ask" && it.state == "open" && (it.within in ids || it.json.optString("step") in ids) }
    val asked = t(R.string.strip_asks)
    val page = if (going.isNotEmpty()) FootPage.Going else if (steps.isNotEmpty()) FootPage.Steps else null
    val status = "status" in room.state?.can.orEmpty()
    StepLine(
        when {
            !working -> beside
            at >= 0 -> said(steps[at].optString("text"))
            else -> t(R.string.kit_working)
        }, modifier,
        when (page) { FootPage.Going -> "chat-going"; FootPage.Steps -> "chat-plan"; else -> "chat-step" },
        count = if (working && steps.isNotEmpty()) "${if (at < 0) steps.size else at + 1}/${steps.size}" else null,
        detail = if (asks) asked else listOfNotNull(beside.takeIf { working && it.isNotEmpty() }, time).joinToString(" · ").ifEmpty { null },
        short = if (asks) asked else time, asks = asks,
        open = if (page != null) ({ open(page) }) else if (status) ({ room.panel = "status" }) else null)
}

/** What the field has to say: where its words came from, that a message waits for an answer, and why something was not done. */
@Composable
private fun FootNotes(room: ChatRoom, modifier: Modifier) {
    val writing = room.writing
    writing.note?.let { FootNote(t(it.words), ink.warning, "chat-field-note", modifier) { writing.note = null } }
    writing.problem?.let { FootNote(said(it), ink.danger, "chat-problem", modifier) { writing.problem = null } }
}

@Composable
private fun FootNote(words: String, tint: Color, tag: String, modifier: Modifier, dismiss: () -> Unit) =
    NameText(words, modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = t(R.string.close), role = Role.Button, onClick = dismiss)
        .testTag(tag).padding(horizontal = 4.dp, vertical = 4.dp).tells(words), color = tint, style = Type.second)
