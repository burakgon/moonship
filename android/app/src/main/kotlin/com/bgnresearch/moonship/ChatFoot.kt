package com.bgnresearch.moonship

import android.content.res.Configuration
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatHelper
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Softly
import com.bgnresearch.moonship.kit.Type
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
    /** The ways to say what is written while the agent works; of a waiting message that is being changed, to leave it or to put it back. */
    Ways,
    Nothing;

    companion object {
        fun of(net: Boolean, suggestions: Boolean, card: Boolean, ways: Boolean): Over = when {
            net -> Net
            suggestions -> Suggestions
            card -> Card
            ways -> Ways
            else -> Nothing
        }
    }
}

/** What a finger feels of its press in a chat, unless the person has turned Touch Feedback off. */
internal enum class Felt(val type: HapticFeedbackType) {
    /** It was heard: Send, Stop, an answer, a choice. */
    Heard(HapticFeedbackType.ContextClick),
    /** What was to go did not. */
    Failed(HapticFeedbackType.Reject),
}

/** What the round button in the field does; [Stopping], it waits for the turn to end, and does nothing. */
internal enum class Act { Send, Queue, Run, Stop, Stopping, None }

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
    /** A stop is on its way: no other goes meanwhile. */
    val stopping: Boolean = false,
    /** The next stop ends the agent itself. */
    val ends: Boolean = false,
    val empty: Boolean = true,
    /** The words are the no to the card that stands. */
    val instead: Boolean = false,
    /** They are a command of Moonship's, which runs at once. */
    val runs: Boolean = false,
    /** They are a line for the shell, which is run at once and said to nobody. */
    val line: Boolean = false,
    /** They are one of the agent's own commands: never read into the turn that runs, but a turn of its own after it. */
    val command: Boolean = false,
    /** A waiting message is being changed in the field. */
    val changing: Boolean = false,
    /** They are to begin a new conversation: that waits for nothing, and does not begin while anything goes on. */
    val anew: Boolean = false,
) {
    /** Whether what is said with Return or the round button goes now, and does not wait in the queue. */
    val now: Boolean get() = instead || runs || line || anew || !asks && (!working || steers && !command)
    /** Whether the words have their ways on over the field, each by its name, and leave the round button to Stop. */
    val ways: Boolean get() = !line && (changing || working && !empty && !instead)
    /** Whether they have two while the agent works: into its turn, or after it. To an agent that reads nothing meanwhile, as for a command of
     * its own, there is but the queue. */
    val both: Boolean get() = working && steers && queues && !asks && !runs && !command && !anew

    /** Whether they can begin a turn in the place of the one that runs. */
    val restarts: Boolean get() = working && stops && !stopping && !ends && !empty && !instead && !runs && !line && !changing && !anew

    /** Stop is there only while a turn runs, and only where the words have their ways to go elsewhere. */
    fun act(over: Over): Act = when {
        line -> Act.Run
        stopping && (empty || over == Over.Ways) -> Act.Stopping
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

    /** An approval, or a question: [turn] tells each from the one before it, and each question of a card that asks several. */
    data class Asks(val ask: ChatAsk, val turn: Int) : FootCard { override val key get() = "ask $turn" }
    /** What keeps it from going on: its plan ran out, or it is not signed in. */
    /** What an agent asks that the chat's own agent began, once one wants to see it. */
    data class Helps(val helper: ChatHelper) : FootCard { override val key get() = "helper ${helper.ask}" }
    data class Stopped(val by: Hindrance) : FootCard { override val key get() = by.name }
}

/** Of all that waits what the person is asked comes first. What this phone kept of the conversation says nothing of what it waits on now. */
internal val ChatRoom.card: FootCard?
    get() = if (kept.shows) null else asks.card?.let { FootCard.Asks(it, asks.turn) } ?: around.front?.let(FootCard::Helps) ?: hindrance?.let(FootCard::Stopped)

/** What becomes of what is written in [room] now. */
private fun saying(room: ChatRoom): Saying {
    val writing = room.writing
    // Nor of what becomes of words by that.
    val chat = room.state.takeUnless { room.kept.shows }
    val asks = chat != null && room.asking != null
    val can = chat?.can.orEmpty()
    // Nor does anything while its repository is still being cloned: what is said waits for that, and Stop stands on the line that tells of it.
    val clones = chat?.clone != null
    return Saying(
        // The agent asks also after its turn, and before its first (trust in a folder): then nothing runs that could be stopped or waited for.
        working = chat?.working == true && !clones && (!asks || chat.began != null), asks = asks, steers = "steer" in can, queues = can.isEmpty() || "queue" in can,
        stops = room.host.online && room.connected && "stop" in can && !clones, stopping = room.stops.turns(chat) && !clones, ends = room.stops.ends(chat), empty = writing.empty && !writing.waits,
        instead = room.instead != null, runs = writing.alone && room.ours(writing.draft) != null, line = writing.runs, command = writing.quotes.isEmpty() && room.agents(writing.draft), changing = room.editing != null,
        anew = writing.anew)
}

/** What stands under a conversation: what the agent does as a list and what works by itself, where there is any of it; or in its place what is more pressing, one thing at a
 * time; and under that the one row with the field. That row is never taken apart, whatever comes over it: words being written keep their field and their keyboard. */
@Composable
internal fun ChatFoot(state: WorkspaceState, session: Session, room: ChatRoom) {
    val writing = room.writing
    // Of a chat that is opened it is said at once that its computer is away; of one that was open once it has lasted, as who comes back to the app is connected again before anyone could read of it.
    val there = !lasting(!room.host.online, room.host, already = true)
    val up = keyboardUp()
    val focuses = LocalFocusManager.current
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val talker = rememberTalker(room.talk) { room.host.spoken() }
    // Find has the place of the field: nothing but what stops the chat, or asks, stands over it then.
    val finding = room.finding
    // The keyboard is up for this field, and for no other.
    val typing = focused && up && finding == null
    // Neither a letter that is typed nor a step that is told makes the foot anew, but what becomes of the words by it.
    val held by remember(room) { derivedStateOf { room.card } }
    // What another agent asks stands in one line again while one writes to the chat's own.
    val card = held.takeUnless { it is FootCard.Helps && (typing || finding != null) }
    val saying by remember(room) { derivedStateOf { saying(room) } }
    KeepsNames(room, session)
    // A line for the shell names its files as that does.
    val found = if (focused && !saying.line && finding == null) suggestions(room, session) else null
    val ended = stood(room.ended)
    val tight = crowded()
    // A long text has all of the height, and what only tells of the conversation waits until it is written.
    val full = writing.full && finding == null
    val over = Over.of(!there || room.refused != null || ended || room.kept.late, found?.shows == true, card != null, saying.ways && !tight && finding == null)
    // The ways of what is written have the room over the keyboard; without that there is room for both.
    val live = finding == null && !full && !room.kept.shows && (room.todos != null || room.going.isNotEmpty()) && (over == Over.Nothing || over == Over.Ways && !up)
    // What was put into the field is gone on with there.
    val calls = remember(finding) { writing.calls }
    LaunchedEffect(finding, writing.calls) { if (finding != null && writing.calls != calls) room.endFind() }
    // How high the whole chat may be, which measures the list in it.
    val high = remember { mutableIntStateOf(0) }
    var page by remember { mutableStateOf<FootPage?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    val opens: (FootPage) -> Unit = { next ->
        keyboard?.hide()
        if (next.part == null) page = next else state.fleet.about(session, room, next.part)
    }
    val keys = remember(room) { CardKeys() }
    val offers = found?.takeIf { over == Over.Suggestions }
    val does = remember(state, room, saying, keys, offers, opens) { ChatDoes(state, room, saying, keys, offers, opens) }
    // A card that comes while nothing is written has the room of the keyboard. Words being written keep it, and the card waits under its title.
    LaunchedEffect(card?.key) { if (card is FootCard.Asks && typing && writing.empty) focuses.clearFocus() }
    // So has what comes of a message that arrived. With a keyboard of keys the field stays where they go.
    val keyed = LocalConfiguration.current.let { it.keyboard == Configuration.KEYBOARD_QWERTY && it.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO }
    val went = remember(writing) { intArrayOf(writing.went) }
    LaunchedEffect(writing, writing.went) {
        if (went[0] == writing.went) return@LaunchedEffect
        went[0] = writing.went
        if (focused && !keyed) focuses.clearFocus()
    }
    val haptic = LocalHapticFeedback.current
    val feels = prefs.haptics
    DisposableEffect(writing, haptic, feels) {
        if (feels) writing.feels = { haptic.performHapticFeedback(it.type) }
        onDispose { writing.feels = {} }
    }
    // Whether a stop is not heard shows in time.
    LaunchedEffect(room, room.state?.phase, room.state?.now?.text) { room.stops.follows(room::clock) }
    Column(Modifier.fillMaxWidth().layout { measurable, constraints ->
        high.intValue = constraints.maxHeight
        val placed = measurable.measure(constraints)
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }) {
        val margins = Modifier.padding(start = FOOT_SIDE, end = FOOT_SIDE, bottom = 4.dp)
        // The field and what is said at it have their room first, and what stands over them has what that leaves: nothing pushes the field
        // out of the window or under the system's bar.
        val slot = if (full) Modifier.layout { measurable, constraints ->
            val placed = measurable.measure(constraints.copy(maxHeight = high.intValue / 2))
            layout(placed.width, placed.height) { placed.place(0, 0) }
        } else Modifier.weight(1f, fill = false)
        val line = Modifier.orAway().then(margins)
        val list = Modifier.orAway(scrolls = true).then(margins)
        Softly(if (live) Unit else null, slot) { LiveRow(room, room.todos, room.going, up, high::intValue, list.yields()) }
        Softly(when (over) { Over.Nothing -> null; Over.Card -> card?.key; else -> over }, slot) {
            when (over) {
                Over.Net -> FootNet(state, session, room, ended, line)
                Over.Suggestions -> if (found != null) SuggestionList(found, list) { does.choose(found, it) }
                Over.Card -> card?.let { card ->
                    // For the room of the field, or a question by its arrow.
                    val folds = typing || finding != null || card is FootCard.Asks && room.asks.folds(card.ask)
                    CardSlot(room, card, folds, keys, if (folds) line else margins) {
                        if (typing) focuses.clearFocus()
                        room.endFind()
                        room.asks.fold(false)
                    }
                }
                Over.Ways -> WaysOn(room, saying, does, line)
                Over.Nothing -> Unit
            }
        }
        if (finding == null && !full && !room.kept.shows) {
            GoalLine(room, line)
            FetchedLine(room, line)
            WaitsLines(room, line)
            CarryLine(room, line)
            HelpersLine(room, line, shown = card is FootCard.Helps) { focuses.clearFocus() }
            PullsLine(room, line) { opens(FootPage.Pulls) }
            SidesLine(state, room, line)
            MemoryLine(room, line)
            AbreastLine(room, line)
            ColdLine(room, line)
            // What its extensions say of themselves is the quietest of all: it stands where nothing else does.
            if (over == Over.Nothing && !live && room.quiet) StatusLine(room, line)
        }
        if (finding == null) FootNotes(room, margins) { state.fleet.openUpdates(session.host) }
        if (finding == null) TalkLine(talker, margins)
        // The lowest of them, so that no button of it moves.
        room.aloud?.let { AloudBar(it, margins) }
        // What is written stays in sight also where the conversation takes no words any more.
        // What waits for an agent that is to start in the Terminal can be changed here, and nothing else written: that has its own prompt.
        val takes = finding == null && if (room.state?.standsIn == true) writing.editing != null else room.writes || writing.unsaid
        // Without its field nobody is listened to.
        LaunchedEffect(room, takes) { if (!takes) room.talk.finish() }
        if (finding != null) ChatFindRow(room, finding)
        else if (takes) Box(if (full) Modifier.weight(1f) else Modifier) { ChatComposer(state, session, room, saying, over, focus, does, talker, opens) { focused = it } }
        else StopRow(state, session, room, saying, over)
    }
    when (page) {
        FootPage.Starts -> ChatStartsWith(room) { page = null }
        FootPage.May -> MaySheet(room) { page = null }
        FootPage.Clear -> Confirm(t(R.string.slash_clear_title), t(R.string.slash_clear_body), t(R.string.slash_clear_go), { page = null }) {
            page = null
            room.clear()
        }
        else -> Unit
    }
    room.asks.looks?.let { PreviewSheet(room, it) }
    CarryQuestions(room)
    HandOverQuestion(room)
    KeyAgain(room.writing.keys, room.writing.field)
    room.picksFolder?.let { FolderInstead(room, it) }
    room.asks.form?.takeIf { it.ask.item.id == room.asks.fills }?.let { FormSheet(room, it) }
    WorkingNow(room, state.fleet.settings.shows)
}

/** A conversation, the [feed], over its [foot]. While it is followed its end stands right over the foot, however high that becomes. Where
 * somebody scrolled up to read, the lines they read stay where they are: what comes into the foot covers what is under them. [at] tells which in
 * the list a row is by now that it showed, or -1. */
@Composable
internal fun OverFoot(
    list: LazyListState, follows: () -> Boolean, modifier: Modifier = Modifier, foot: @Composable () -> Unit, at: (Any) -> Int = { -1 },
    /** The list is so high as it is laid out next: whether what stands at its top stays there by itself. And how much of what the foot grows is taken from the space under the last row. */
    stays: (Int) -> Boolean = { false }, takes: (Int) -> Int = { 0 },
    /** The foot has all of the height, for a long text: it lies over the conversation, which is where it was read once the foot goes down again. */
    full: () -> Boolean = { false }, feed: @Composable () -> Unit,
) {
    val was = remember { intArrayOf(-1) }
    Layout(listOf(feed, foot), modifier) { (feeds, feet), constraints ->
        if (full()) {
            val over = feet.first().measure(constraints.copy(minHeight = constraints.maxHeight))
            val under = feeds.first().measure(Constraints.fixed(constraints.maxWidth, (constraints.maxHeight - was[0].coerceAtLeast(0)).coerceAtLeast(0)))
            return@Layout layout(constraints.maxWidth, constraints.maxHeight) {
                under.place(0, 0)
                over.place(0, 0)
            }
        }
        val low = feet.first().measure(constraints.copy(minHeight = 0))
        val grown = if (was[0] < 0) 0 else low.height - was[0]
        was[0] = low.height
        val high = (constraints.maxHeight - low.height).coerceAtLeast(0)
        // The list is laid out from its end, so it would move with the foot.
        if (!Snapshot.withoutReadObservation { stays(high) } && grown != 0 && !follows()) Snapshot.withoutReadObservation {
            val (first, under) = list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset
            // Rows that come in the same moment, as the last ones of a turn, are not counted here yet; and the list looks no further for a row once it is given a number.
            val row = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == first && it.offset == -under }
            if (!list.isScrollInProgress) list.requestScrollToItem(row?.let { at(it.key) }?.takeIf { it >= 0 } ?: first, under + grown - takes(grown))
        }
        val over = feeds.first().measure(Constraints.fixed(constraints.maxWidth, high))
        layout(constraints.maxWidth, constraints.maxHeight) {
            over.place(0, 0)
            low.place(0, high)
        }
    }
}

/** What the foot leads to beyond itself: what is asked or chosen over it, and About, at one of its [part]s. */
internal enum class FootPage(val part: AboutPart? = null) {
    /** The model, the effort and the plan of the profile the chat runs in. */
    Starts,
    /** What each mode lets the agent do, in a line each. */
    May,
    /** Whether the conversation is to begin anew. */
    Clear,
    /** What the conversation is. */
    About(AboutPart.Top),
    /** What its agent tells of itself, and what is left of its plan. */
    Agent(AboutPart.Agent),
    /** What fills it, and what it used. */
    Context(AboutPart.Context),
    /** Its pull requests. */
    Pulls(AboutPart.Pulls),
    /** The steps of the plan. */
    Steps(AboutPart.Todos),
    /** What the agent works with. */
    Servers(AboutPart.Servers),
    /** Its sub-agents, those at work and those it may start. */
    Agents(AboutPart.Agents),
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

/** Whether the keyboard leaves hardly any room over it ([Measure.crowded]), on a phone on its side: what is written has all of that. The ways on
 * have none over the field then: its round button says the words as Return does, and they are there again once the keyboard is down. */
@Composable
internal fun crowded(): Boolean {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    val low by remember(density, window, keys) { derivedStateOf { keys.getBottom(density).let { it > 0 && window - it < with(density) { Measure.crowded.roundToPx() } } } }
    return low
}

/** Is there only where there is room for all of it or, where it [scrolls], for one row: a strip of it would say nothing and take no press. It is
 * not taken apart meanwhile. */
internal fun Modifier.orAway(scrolls: Boolean = false) = layout { measurable, constraints ->
    val most = constraints.maxHeight
    val row = (Measure.target + 4.dp).roundToPx()
    val placed = measurable.measure(constraints.copy(minHeight = 0, maxHeight = if (scrolls) maxOf(most, row) else Constraints.Infinity))
    val fits = if (scrolls) most >= row else placed.height <= most
    layout(placed.width, if (fits) placed.height else 0) { if (fits) placed.place(0, 0) }
}

/** The way to the computer, to the chat on it, and to a conversation that ended in its Terminal while something was still written for it; and that what is new is on its way. As of when that is
 * which one reads meanwhile is said with it. */
@Composable
private fun FootNet(state: WorkspaceState, session: Session, room: ChatRoom, ended: Boolean, modifier: Modifier) {
    val refused = room.refused
    val note = asOfWords(room)
    when {
        !room.host.online -> ConnectionLine(state.fleet, room.host, modifier, tag = "net", note = note)
        ended -> NetLine(Net.Failed, if (room.outbox.isEmpty()) t(R.string.foot_ended) else pluralStringResource(R.plurals.foot_ended_unsent, room.outbox.size, room.outbox.size), modifier, "chat-ended",
            t(R.string.chat_show_terminal)) { room.host.endTalk(session) }
        // Over an empty page its reason is said there, at length.
        refused != null -> NetLine(Net.Failed, if (room.items.isEmpty()) t(R.string.form_no_chat) else said(refused), modifier, "chat-refused",
            t(R.string.chat_try_again)) { room.attach() }
        else -> NetLine(Net.Dialing, t(R.string.chat_catching_up), modifier, "chat-late", note = note)
    }
}

/** What the agent waits on, in the plane's place. While one types in the field it is [folded] to its title, so that the words have the
 * room, and a question also by its arrow. A press on that puts the keyboard down and has all of it back. */
@Composable
private fun CardSlot(room: ChatRoom, card: FootCard, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    when (card) {
        // Each card, and each question of one, is met at its beginning and told anew, wherever the one before it was scrolled to.
        is FootCard.Asks -> key(card.turn) {
            LaunchedEffect(folded) { if (!folded) room.asks.opens() }
            when (val ask = card.ask) {
                is ChatAsk.Allow -> ask.item.trust?.let { TrustCard(room, ask, it, folded, keys, modifier, unfold) } ?: AllowCard(room, ask, folded, keys, modifier, unfold)
                is ChatAsk.Question -> QuestionCard(room, ask, folded, keys, modifier, unfold)
                is ChatAsk.Form -> FormCard(room, ask, folded, keys, modifier, unfold)
                is ChatAsk.Link -> LinkCard(room, ask, folded, keys, modifier, unfold)
                is ChatAsk.Secret -> SecretCard(room, ask, folded, keys, modifier, unfold)
            }
        }
        is FootCard.Helps -> key(card.key) { HelperCard(room, card.helper, keys, modifier) }
        is FootCard.Stopped -> when (card.by) {
            Hindrance.SignIn -> NotSignedIn(room, modifier.yields())
            Hindrance.Plan -> GoingOn(room, folded, modifier.yields(), unfold)
            Hindrance.Limit -> LimitReached(room, folded, modifier.yields(), unfold)
        }
    }
}

/** The ways on, by their names. While the agent works: into its turn, which leads, or after it, or the one there is. Of a waiting message that is
 * being changed: as it was, or as it is now, both at its place. */
@Composable
private fun WaysOn(room: ChatRoom, says: Saying, does: ChatDoes, modifier: Modifier) {
    val writing = room.writing
    val ready = !writing.stays
    val waits = !ready && writing.fetches
    SendingWays(says, does, modifier) { more ->
        when {
            writing.editing != null -> AnswerPair(t(R.string.foot_cancel_edit), t(R.string.foot_queue), writing::leave, { does.send(false) },
                mainEnabled = ready && !says.empty, busy = waits, plainTag = "chat-cancel-edit", mainTag = "chat-queue-button")
            says.both -> AnswerPair(t(R.string.foot_queue), t(R.string.foot_send_now), { does.send(false) }, { does.send(true) },
                plainEnabled = ready, mainEnabled = ready, busy = waits, plainTag = "chat-queue-button", mainTag = "chat-send-now", more = more)
            // A command of Moonship's is run, whenever that is.
            says.runs -> MainAnswer(t(R.string.chat_send), tag = "chat-send", enabled = ready, busy = waits) { does.send(true) }
            says.now -> MainAnswer(t(R.string.foot_send_now), tag = "chat-send-now", enabled = ready, busy = waits, more = more) { does.send(true) }
            else -> MainAnswer(t(R.string.foot_queue), tag = "chat-queue-button", enabled = ready, busy = waits, more = more) { does.send(false) }
        }
    }
}

/** What the field has to say: that something stands unsent in the agent's own prompt, where its words came from, that a message waits for an answer, why something was not done, that what
 * stands in it begins a new conversation, and that it goes by itself. */
@Composable
private fun FootNotes(room: ChatRoom, modifier: Modifier, update: () -> Unit) {
    val writing = room.writing
    UnsentLine(room, modifier)
    TakenLine(room, modifier)
    writing.note?.let { FootNote(t(it.words, *listOfNotNull(it.who?.let(::visibleText)).toTypedArray()), ink.warning, "chat-field-note", modifier) { writing.note = null } }
    writing.problem?.let { why ->
        FootNote(saidSentences(why), ink.danger, "chat-problem", modifier) { writing.problem = null }
        // Its word stands where theirs begin.
        room.offer?.let { offer -> WordButton(t(offer.title), "chat-offer", modifier.padding(start = 4.dp)) { room.take(offer, update) } }
    }
    writing.behind?.let { (names, place) ->
        val first = visibleText(names.first())
        FootNote(if (names.size == 1) t(R.string.foot_stays_there, first, visibleText(place)) else t(R.string.foot_stay_there, first, "${names.size - 1}", visibleText(place)), ink.warning, "chat-stays-there", modifier) { writing.leavesBehind() }
    }
    AnewLine(room, modifier)
    HeldLine(writing, modifier)
    // Before it goes, for it is not what one is used to of a picture.
    if (writing.files.any { it.isFilm }) NameText(t(R.string.foot_film_goes), modifier.testTag("chat-film-note").padding(horizontal = 4.dp, vertical = 4.dp), color = ink.muted, style = Type.second)
}

@Composable
private fun FootNote(words: String, tint: Color, tag: String, modifier: Modifier, dismiss: () -> Unit) =
    NameText(words, modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = t(R.string.close), role = Role.Button, onClick = dismiss)
        .testTag(tag).padding(horizontal = 4.dp, vertical = 4.dp).tells(words), color = tint, style = Type.second)
