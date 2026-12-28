package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatHelper
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatWait
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** What goes on around a chat and wants its person: what its agent waits for that is done elsewhere, and what the agents ask that it began. None of it is the chat's own question:
 * what is written goes to its agent as ever. */
@Stable
internal class ChatAround(private val line: ChatLine, private val scope: CoroutineScope, private val unsent: () -> String, private val clock: () -> Long = { android.os.SystemClock.elapsedRealtime() },
    private val problem: (String) -> Unit) {
    var waits by mutableStateOf<List<ChatWait>>(emptyList())
        private set
    /** Those that ask something, the first begun first. */
    var asking by mutableStateOf<List<ChatHelper>>(emptyList())
        private set

    /** Said to be done, and not taken from the state yet. */
    private val done = mutableStateListOf<String>()
    private var pressed = Long.MIN_VALUE / 2
    /** Those to be seen, the first said first, which stands nearest the field. */
    val open: List<ChatWait> get() = waits.filter { it.id !in done }

    /** [wait] is done: its line goes at once, and is back where the chat did not take that. What moves into its place takes no press for a moment. */
    fun done(wait: ChatWait) {
        if (wait.id in done || tooSoon(clock() - pressed)) return
        pressed = clock()
        done += wait.id
        scope.launch {
            val why = ask { line.waited(wait.id) } ?: return@launch
            done -= wait.id
            problem(why)
        }
    }

    private var shown by mutableStateOf<String?>(null)
    /** The one whose question is looked at: for as long as it asks it. */
    val front: ChatHelper? get() = shown?.let { ask -> asking.firstOrNull { it.ask == ask } }
    fun show(helper: ChatHelper?) { shown = helper?.ask }

    /** What is begun for an answer, each by its question: it is there again after the card was put away. */
    private val begun = HashMap<String, TextFieldState>()
    fun words(ask: String): TextFieldState = begun.getOrPut(ask) { TextFieldState() }
    val answering = mutableStateSetOf<String>()
    val notTaken = mutableStateMapOf<String, String>()

    /** Answers what [helper] asks with what was written, or [stops] its turn. */
    fun answer(helper: ChatHelper, stops: Boolean = false) {
        val ask = helper.ask ?: return
        val words = words(ask).text.trim().toString()
        if (ask in answering || !stops && words.isEmpty()) return
        answering += ask
        notTaken -= ask
        scope.launch {
            val why = ask { line.answer(ask, if (stops) emptyMap() else mapOf(QUESTION to listOf(words))) }
            answering -= ask
            if (why != null) notTaken[ask] = why
            else {
                begun -= ask
                if (shown == ask) shown = null
            }
        }
    }

    /** What the chat told last. */
    fun told() {
        val state = line.state
        waits = state?.waits.orEmpty()
        asking = state?.helpers.orEmpty().filter { it.ask != null && it.says.isNotBlank() }
        done.retainAll { id -> waits.any { it.id == id } }
        if (!line.ready) return
        // What was begun for one that asks no more is kept with nothing.
        val asks = asking.mapNotNull { it.ask }.toSet()
        if (shown !in asks) shown = null
        begun.keys.retainAll { it in asks || it in answering }
        notTaken.keys.retainAll(asks)
    }

    private suspend fun ask(request: suspend () -> Unit): String? =
        try { request(); null }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (refusal: ChatRefusal) { refusal.words }
        catch (_: Exception) { unsent() }

    private companion object { const val QUESTION = "q1" }
}

/** As many lines of what waits stand over the field. */
internal const val WAITS_SHOWN = 3

/** What the agent waits for that is done elsewhere, a line each, with the way there and Done. The first said stands nearest the field, so that one that comes moves none of the others. */
@Composable
internal fun WaitsLines(room: ChatRoom, modifier: Modifier) {
    val open = room.around.open
    val seen = open.take(WAITS_SHOWN)
    for ((at, wait) in seen.withIndex().reversed()) androidx.compose.runtime.key(wait.id) {
        val more = if (at == WAITS_SHOWN - 1) open.size - WAITS_SHOWN else 0
        val says = visible(wait.says, breaks = false)
        val words = if (more > 0) t(R.string.waits_for_more, says, more) else t(R.string.waits_for, says)
        val fleet = LocalFleet.current
        val context = LocalContext.current
        val page = remember(wait.url) { wait.url.takeIf { it.isNotEmpty() }?.let { PressedLink(room.host, it) }?.takeIf { it.site != null } }
        val taken = page?.taken()
        WordsAndEnd(Type.second, modifier.testTag("wait-${wait.id}"), end = {
            Row {
                if (page != null) WaitAction(t(R.string.waits_open), "wait-open-${wait.id}") { page.openHere(fleet, context, taken) }
                WaitAction(t(R.string.kit_done), "wait-done-${wait.id}", enabled = room.there) { room.around.done(wait) }
            }
        }) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                AtFirstLine(Type.second, width = 18.dp) { Glyph(G.Clock3, tint = ink.warning, size = 16.dp.grown()) }
                Column {
                    Text(words, Modifier.tells(words), color = ink.text, style = Type.second, overflow = TextOverflow.Ellipsis, maxLines = if (largeText) 4 else 2)
                    // Where it leads stands there before it is opened.
                    page?.site?.let { Text(it.authority.removePrefix("www."), color = ink.muted, style = Type.small, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) }
                }
            }
        }
    }
}

/** What agents ask that the chat's own agent began: one quiet line for all of them. [open] puts the keyboard away for the card. */
@Composable
internal fun HelpersLine(room: ChatRoom, modifier: Modifier, shown: Boolean, open: () -> Unit) {
    val asking = room.around.asking
    val first = asking.firstOrNull() ?: return
    if (shown) return
    val name = visibleText(first.name)
    val says = remember(first.says) { oneLine(first.says) }
    val words = if (asking.size == 1) t(R.string.helper_asks, name, says) else t(R.string.helpers_ask, name, asking.size - 1, says)
    WordsAndEnd(Type.second, modifier.testTag("helpers-ask"), end = { WaitAction(t(R.string.show), "helpers-show") {
        open()
        room.around.show(first)
    } }) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.MessageCircleQuestionMark, tint = ink.warning, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.text, style = Type.second, overflow = TextOverflow.Ellipsis, maxLines = if (largeText) 3 else 2)
        }
    }
}

/** The question of an agent that the chat's own began, with the way to its chat, a field for the answer, and the stop of its turn. */
@Composable
internal fun HelperCard(room: ChatRoom, helper: ChatHelper, keys: CardKeys, modifier: Modifier) {
    val around = room.around
    val ask = helper.ask ?: return
    val field = remember(ask) { around.words(ask) }
    val away = ask in around.answering
    val name = visibleText(helper.name)
    val send = { around.answer(helper) }
    Keyed(keys, CardKeys.Does(command = send))
    val title = t(R.string.helper_asks, name, visible(helper.says, breaks = false))
    AskPlane(Status.Question, if (title.length > LONG_TITLE) t(R.string.card_asks, name) else title, modifier, "helper-$ask", spoken = title, fold = { around.show(null) }, answers = {
        Refused(around.notTaken[ask], ask)
        AnswerPair(t(R.string.helper_stop, name), t(R.string.chat_send), { around.answer(helper, stops = true) }, send, plainEnabled = room.there && !away,
            mainEnabled = room.there && !away && field.text.isNotBlank(), busy = away, plainTag = "helper-stop", mainTag = "helper-send")
    }, content = {
        if (title.length > LONG_TITLE) NameText(visible(helper.says, breaks = true), style = Type.body)
        val leads = helper.terminal?.let { room.host.sessions[it] }
        if (helper.about.isNotBlank()) {
            val works = t(R.string.helper_works_on, visible(helper.about, breaks = false))
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(Measure.corner)).clickable(leads != null, role = Role.Button) {
                leads?.let { room.host.showTalk(it, asChat = true) }
                helper.terminal?.let { room.host.selectOpened(it) }
            }.testTag("helper-work").heightIn(min = Measure.target).padding(vertical = 10.dp), Arrangement.spacedBy(4.dp)) {
                NameText(works, Modifier.weight(1f, fill = false), if (leads == null) ink.muted else Brand.word, Type.second)
                if (leads != null) AtFirstLine(Type.second) { Glyph(G.ChevronRight, tint = Brand.word, size = 14.dp.grown()) }
            }
        }
        val label = if (name.length <= NAMED) t(R.string.helper_answer, name) else t(R.string.helper_answer_it)
        OutlinedTextField(field, Modifier.fillMaxWidth().testTag("helper-field"), enabled = !away, label = { Text(label) }, lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = 5),
            shape = RoundedCornerShape(15.dp), colors = fieldColors())
    })
}

/** More letters of an agent's name have no room in its field. */
private const val NAMED = 20

/** Over an agent's own Terminal, whose screen says nothing of it: that it asks for a key, or waits for something, with the way to its chat, where that can be shown. */
@Composable
internal fun AskedLine(state: WorkspaceState, session: Session) {
    val words = remember(session.facts) { Tab.wanted(session.facts) }
    if (words.isEmpty() || session.ended || state.otherForm(session) != true) return
    NetLine(Net.NeedsYou, said(words), Modifier.padding(horizontal = Measure.margin).foot(), "terminal-asked", t(R.string.chat_show)) { state.showForm(Target(session), true) }
}
