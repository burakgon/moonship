package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.Notice
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONObject

// Taking a turn back (0.29, part `takeback`), as the window offers it (talk/takeback.rs, window/takeback.rs).

/** Whether a message came with a side question or a continuation from the chat this one began as a copy of: its agent never
 * had it as its own, so it is not gone back to nor forked from here. */
internal fun ChatRoom.copied(item: ChatItem): Boolean {
    val way = hello?.from?.optString("as")
    if (way != "side" && way != "continue") return false
    return items.any { it.kind == "note" && it.id.startsWith("from-") && it.at > item.at }
}

/** Whether a person's message can be gone back to: it began a turn that went to the agent, nothing runs, nothing is asked. One that its agent's own
 * record brought has no key, and is no place the chat goes back to. */
internal fun ChatRoom.editable(item: ChatItem): Boolean {
    val chat = state ?: return false
    return item.kind == "user" && item.turn == null && item.state in setOf("sent", "unsure") && item.json.optString("key").isNotEmpty() &&
        "rewind" in chat.can && !chat.working && chat.asks.isEmpty() && !follows && !copied(item)
}

/** Why the files cannot be taken back with the conversation to before [item]; none where they can. The chat's program looks again itself, and at more
 * than at the chats that were opened here. */
@StringRes
internal fun ChatRoom.filesStay(item: ChatItem, others: Collection<ChatRoom> = host.openChats): Int? {
    val folder = hello?.folder.orEmpty()
    val turn = items.firstOrNull { it.kind == "turn" && it.at > item.at }
    return when {
        others.any { it !== this && it.ready && it.state?.working == true && overlap(it.hello?.folder.orEmpty(), folder) } -> R.string.rewind_another_works
        turn?.json?.optJSONObject("checkpoint")?.optString("before").isNullOrEmpty() -> R.string.rewind_no_checkpoint
        else -> null
    }
}

/** Whether what is done in one of two folders is done in the other too: they are one, or one lies in the other. */
internal fun overlap(one: String, other: String): Boolean {
    val here = one.trimEnd('/')
    val there = other.trimEnd('/')
    return here.isNotEmpty() && there.isNotEmpty() && (here == there || here.startsWith("$there/") || there.startsWith("$here/"))
}

/** Whether an answer ended a turn a new chat can go on from: its turn has ended. */
internal fun ChatRoom.endsTurn(item: ChatItem): Boolean =
    item.turn?.let { id -> items.firstOrNull { it.id == id && it.kind == "turn" } }?.json?.has("end") == true && !copied(item)

/** How a new chat can go on from this one, once a turn of it has ended. */
internal val ChatRoom.ways: List<GoOn> get() = goingOn(hello?.chat, hello?.side == true, state?.can.orEmpty(), follows)

/** How a new chat can go on from [chat]: as a copy of it (Claude Code, Codex and Pi; Antigravity forks nothing), and with another agent, which is told what was
 * said. A [side] question ends beside its chat, and nothing goes on from there. A conversation in its agent's own program in a Terminal ([follows]) is no
 * chat a computer keeps: a new one finds it only where it tells that it can be copied. */
internal fun goingOn(chat: String?, side: Boolean, can: Collection<String>, follows: Boolean): List<GoOn> = when {
    chat.isNullOrEmpty() || side -> emptyList()
    "fork" in can -> listOf(GoOn.Fork, GoOn.Continue)
    follows -> emptyList()
    else -> listOf(GoOn.Continue)
}

/** Goes back to before a message, one at a time. What the chat was not there to hear it does not hear later: all that came since would go too. Where it
 * did hear it and only its answer was lost with the line, that message is out of the conversation and its words are nowhere: they are asked for once more
 * as soon as the chat is there. */
internal class ChatBack(private val line: ChatLine, private val scope: CoroutineScope,
    /** It went back: the chat's answer has the words and the files of that message. */
    private val back: (JSONObject) -> Unit,
    /** It did not, and why. */
    private val refused: (String) -> Unit) {
    /** The chat gives the same answer to the same [key]. */
    private class Asked(val message: String, val files: Boolean, val key: String)

    /** What was asked, until it is answered. */
    private var asked: Asked? = null
    private var asking: Job? = null

    fun go(message: String, files: Boolean) {
        if (asked == null && line.ready) ask(Asked(message, files, UUID.randomUUID().toString()))
    }

    private fun ask(one: Asked, again: Boolean = false) {
        asked = one
        asking = scope.launch {
            val answer = try { line.rewind(one.message, one.files, one.key) }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (refusal: ChatRefusal) {
                    if (!again) refused(refusal.words)
                    null
                } catch (_: Exception) { null }
            asked = null
            if (answer != null) back(answer)
        }
    }

    fun lost() { asking?.cancel() }

    fun ready() {
        val one = asked ?: return
        if (line.item(one.message) == null) ask(one, again = true) else asked = null
    }

    /** The chat knows nothing any more of what was asked before: another conversation goes on in it, or its program was started anew. */
    fun forget() {
        asking?.cancel()
        asked = null
    }
}

/** A message as a question names it: its first words, in one line. */
@Composable
private fun messageName(item: ChatItem): String {
    val words = item.text.take(400).split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
    if (words.isEmpty()) return t(R.string.rewind_the_message)
    return "“" + visibleText(if (words.length > 60) words.take(60).trimEnd { it.isWhitespace() || it.isHighSurrogate() } + "…" else words) + "”"
}

/** The question before going back: which message returns to the field, and whether the files are taken back too, or why they cannot be. Where the chat
 * does not go back, it says why at its field. */
@Composable
internal fun RewindQuestion(room: ChatRoom) {
    val item = room.rewinding ?: return
    // Settled as the question comes: an answer that came or went later would move the others under the finger.
    val stay = remember(item.id) { room.filesStay(item) }
    val there = room.ready
    val answers = buildList {
        add(Answer(t(R.string.rewind_keep), "rewind-keep", danger = false, enabled = there) { room.rewind(item, files = false) })
        if (stay == null) add(Answer(t(R.string.rewind_files), "rewind-files", enabled = there) { room.rewind(item, files = true) })
    }
    AskBeside(t(R.string.rewind_title), answers, { room.rewinding = null }, tag = "rewind",
        lines = listOf(t(R.string.rewind_line, messageName(item)), t(stay ?: R.string.rewind_files_line)))
}

/** What a press on a message of the person's own offers: Copy, Edit from Here where it can be gone back to, and Repeat
 * This… where a scheduled task can say its words again (0.30), as the window's menu of a message has them. */
@Composable
internal fun SaidMenu(room: ChatRoom, message: ChatItem, open: Boolean, dismiss: () -> Unit, repeat: (() -> Unit)? = null) {
    val context = LocalContext.current
    MenuPopup(open, dismiss) {
        group {
            item(t(R.string.copy), G.Copy, "said-copy") { context.copy(message.text) }
            if (room.editable(message)) item(t(R.string.rewind_edit), G.Pencil, "said-edit", enabled = room.ready) {
                room.problem = null
                room.rewinding = message
            }
        }
        if (repeat != null && room.repeats(message)) group { item(t(R.string.task_repeat), G.RotateCcwClock, "said-repeat") { repeat() } }
    }
}

/** Under an answer that ended a turn: Fork from Here and Continue with Another Agent, in a menu of their own. An agent that forks nothing leaves one way
 * on, and the button is that. */
@Composable
internal fun AnswerTakeback(state: WorkspaceState, room: ChatRoom, answer: ChatItem, tint: Color) {
    val ways = room.ways
    if (ways.isEmpty() || !room.endsTurn(answer)) return
    var open by remember(answer.id) { mutableStateOf(false) }
    var picking by remember(answer.id) { mutableStateOf(false) }
    val tag = Modifier.testTag("answer-more-${answer.id}")
    Box {
        // "Fork" in words (0.31): the branch's sign stands for this alone now.
        if (GoOn.Fork in ways) AnswerButton(G.GitBranch, t(R.string.chat_fork_word), t(R.string.takeback_more), tag, tint) { open = true }
        else AnswerButton(G.Bot, t(R.string.card_continue_with), t(R.string.continue_with), tag, tint) { picking = true }
        MenuPopup(open, { open = false }) {
            group {
                item(t(R.string.fork_here), G.GitBranch, "fork-here") { state.host.goOnFrom(room, answer.turn, GoOn.Fork) }
                item(t(R.string.continue_with), G.Bot, "continue-with") { picking = true }
            }
        }
        if (picking) ContinuePicker(room, answer.turn) { picking = false }
    }
}

internal enum class GoOn { Fork, Continue, Side }

/** The profile a chat runs in: the one its Terminal was started through, else its agent's own. */
internal fun Computer.profileOf(room: ChatRoom): AgentProfile? {
    val profiles = agentProfiles ?: return null
    sidebar.profiles[room.terminal]?.let { id -> profiles.firstOrNull { it.id == id }?.let { return it } }
    val agent = room.hello?.agent ?: return null
    return profiles.firstOrNull { it.program.chatName == agent && it.slug.isEmpty() }
}

/** A new chat that goes on from [room] at [at] (a turn that ended), in a new tab of its workspace: a fork with the same agent
 * and account, or [with] another agent's profile as a continuation, told what was said. [draft] goes in its field, unsent. */
internal fun Computer.goOnFrom(room: ChatRoom, at: String?, way: GoOn, with: AgentProfile? = null, draft: String? = null, first: String? = null,
    /** The chat is there, with all it was given. */
    begun: () -> Unit = {}) {
    val chat = room.hello?.chat?.takeIf { it.isNotEmpty() }
    val from = at ?: room.items.lastOrNull { it.kind == "turn" && it.json.has("end") }?.id
    if (chat == null || from == null) {
        room.problem = app.getString(if (chat == null) R.string.takeback_older else R.string.takeback_after_answer)
        return
    }
    val own = profileOf(room)
    val start = when {
        with != null -> AgentStarts.program(with, true)
        own != null && own.program.chatName == room.hello?.agent -> AgentStarts.program(own, true)
        else -> "chat:" + room.hello?.agent
    }
    if (way == GoOn.Side && room.hello?.side == true) {
        room.problem = app.getString(R.string.takeback_no_side_of_side)
        return
    }
    val words = listOf(start, "--from", chat, "--at", from) + when (way) {
        GoOn.Fork -> emptyList()
        GoOn.Continue -> listOf("--as", "continue")
        GoOn.Side -> listOf("--as", "side")
    } + (first?.let { listOf("--first", it) } ?: draft?.let { listOf("--draft", it) } ?: emptyList())
    val session = sessions[room.terminal] ?: return
    val opening = beginOpening() ?: return
    room.problem = null
    scope.launch {
        try {
            selectOpened(openWords(words, session), opening)
            begun()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            opening.finish()
            room.problem = (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail ?: app.getString(error.projectMessage())
        }
    }
}

/** Whether a profile's plan is used up [now], for the [model] of a chat or for its next start ([usedUp]). */
internal fun Computer.usedUp(profile: AgentProfile, model: ChatOption? = null, now: Long = clockNow): Long? =
    reading(profile)?.usedUp(now, model?.let { "${it.shown} ${it.value}" }.orEmpty())

/** When a plan that is used up at [now] for [model] starts anew, in seconds by its computer's clock; 0 where that is not told, and none where
 * something is left. What counts is what holds for every model and what holds for this one: another may have nothing left while this one goes
 * on. Where no model is named yet, that is the window its computer shows beside a start. One that started anew since it was read holds
 * nothing back. */
internal fun PlanReading.usedUp(now: Long, model: String = ""): Long? {
    val name = wordsOf(model) - "default"
    val gone = windows.filterIndexed { at, window ->
        window.usedUp && (window.resets ?: Long.MAX_VALUE) > now &&
            (window.scope.isEmpty() || if (name.isEmpty()) at == show else holdsFor(window.scope, name))
    }
    return if (gone.isEmpty()) null else gone.mapNotNull { it.resets }.maxOrNull() ?: 0
}

/** Whether a window of this [scope] holds for the model whose [name] has these words: "Fable", "GPT-6 Spark", or one of "Claude and GPT models". */
private fun holdsFor(scope: String, name: Set<String>): Boolean = scope.split(" and ", ",", "&", "/").any { part ->
    val words = wordsOf(part) - setOf("model", "models")
    words.isNotEmpty() && name.containsAll(words)
}

private fun wordsOf(name: String): Set<String> = name.lowercase().split(NO_WORD).filterTo(HashSet()) { it.isNotEmpty() }
private val NO_WORD = Regex("[^\\p{L}\\p{N}]+")

/** What starts in a used-up profile's place: its fallback, and past one used up or signed out too the next along, never one
 * already passed; none where it names none. */
internal fun Computer.startsInstead(profile: AgentProfile): AgentProfile? {
    val profiles = agentProfiles ?: return null
    val passed = hashSetOf(profile.id)
    var next = profiles.firstOrNull { it.id == profile.fallback }
    while (next != null && passed.add(next.id)) {
        val out = reading(next)?.problem == PlanReading.Problem.SignedOut
        if (usedUp(next) == null && !out) return next
        val after = next.fallback
        next = profiles.firstOrNull { it.id == after }
    }
    return null
}

/** What a profile is called beside [other]: by its own name where both are one agent's. */
internal fun AgentProfile.beside(other: AgentProfile?): String = name.takeIf { it.isNotEmpty() && agent == other?.agent } ?: title

/** Who starts in the place of an account whose plan is used up, and what is [said] of it once, where the work begins: "Work’s plan is used
 * up until 22:00: started with Personal." */
internal class StandIn(val profile: AgentProfile, val said: String)

/** Who starts where [profile] is chosen; none where that one does itself, with or without something left in its plan. */
internal fun Computer.standIn(profile: AgentProfile, say: Words, clock: PlanClock): StandIn? {
    val until = usedUp(profile, now = clock.now) ?: return null
    val other = startsInstead(profile) ?: return null
    return StandIn(other, standInSaid(profile, other, until, say, clock))
}

/** [until] is when the plan starts anew, 0 where nobody says. */
internal fun standInSaid(profile: AgentProfile, other: AgentProfile, until: Long, say: Words, clock: PlanClock): String {
    val from = profile.beside(other)
    val to = other.beside(profile)
    return if (until == 0L) say(R.string.stand_in_started, arrayOf(from, to))
        else say(R.string.stand_in_started_until, arrayOf(from, ResetWords.at(until, clock.now * 1000, clock.zone, clock.locale, ending = false), to))
}

/** Says it in the new session, where that is still in front. */
internal fun Fleet.say(standIn: StandIn, host: Computer, terminal: Int) {
    if (inFront(host) && host.selected == terminal) notices.say(Notice(standIn.said, tag = "stand-in"))
}

/** "Continue with…": the profiles whose agent has a chat here, as the picker shows them, hidden ones left out; the chosen one
 * opens in a new chat tab beside, told what was said. */
@Composable
internal fun ContinuePicker(room: ChatRoom, at: String?, draft: String? = null, begun: () -> Unit = {}, dismiss: () -> Unit) {
    val host = room.host
    val say = appWords()
    LaunchedEffect(host) { host.readPlans() }
    val profiles = host.agentProfiles.orEmpty().filter { !it.hidden && host.canChat(it.program) }
    Sheet(t(R.string.continue_title), dismiss) {
        if (profiles.isEmpty()) Text(t(R.string.continue_none), color = ink.muted, fontSize = 15.sp)
        Column(Modifier.testTag("continue-list")) {
            for (profile in profiles) PickerRow(host, profile, false, say) {
                dismiss()
                host.goOnFrom(room, at, GoOn.Continue, profile, draft, begun = begun)
            }
        }
    }
}

/** The ink of a profile's colour in this theme (theme.rs `hue`). */
internal fun profileInk(colour: String, dark: Boolean): Color? {
    val at = AgentProfile.COLOURS.indexOf(colour).takeIf { it >= 0 } ?: return null
    val (night, day) = listOf(
        0xFF91B2FF to 0xFF2452D6, 0xFFFFB86B to 0xFF9D5600, 0xFFD7A6FF to 0xFF764BB8, 0xFF8FE0FF to 0xFF0B6F96,
        0xFFFF9D95 to 0xFFB4342B, 0xFF8BE3A4 to 0xFF1C7539, 0xFFFF9CCF to 0xFFB22E6B, 0xFFEED472 to 0xFF785F00,
    )[at]
    return Color(if (dark) night else day)
}

/** A dot of a profile's colour before its name, so that two of one agent are told apart at a glance. */
@Composable
internal fun ProfileDot(profile: AgentProfile?, modifier: Modifier = Modifier) {
    val color = profile?.colour?.let { profileInk(it, ink.dark) } ?: return
    Box(modifier.size(7.dp).clip(CircleShape).background(color))
}

internal fun ChatRoom.app(id: Int) = host.app.getString(id)
