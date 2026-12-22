package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// Taking a turn back (0.29, part `takeback`), as the window offers it (talk/takeback.rs, window/takeback.rs).

/** Whether a message came with a side question or a continuation from the chat this one began as a copy of: its agent never
 * had it as its own, so it is not gone back to nor forked from here. */
internal fun ChatRoom.copied(item: ChatItem): Boolean {
    val way = hello?.from?.optString("as")
    if (way != "side" && way != "continue") return false
    return items.any { it.kind == "note" && it.id.startsWith("from-") && it.at > item.at }
}

/** Whether a person's message can be gone back to: it began a turn that went to the agent, nothing runs, nothing is asked. */
internal fun ChatRoom.editable(item: ChatItem): Boolean {
    val chat = state ?: return false
    return item.kind == "user" && item.turn == null && item.state in setOf("sent", "unsure") && "rewind" in chat.can &&
        !chat.working && chat.asks.isEmpty() && !follows && !copied(item)
}

/** Whether an answer ended a turn a new chat can go on from: its turn has ended. */
internal fun ChatRoom.endsTurn(item: ChatItem): Boolean =
    item.turn?.let { id -> items.firstOrNull { it.id == id && it.kind == "turn" } }?.json?.has("end") == true && !copied(item)

/** A new chat can be a copy of this one (Fork from Here): Claude Code and Codex; Antigravity forks nothing. */
internal val ChatRoom.forks get() = state?.can?.contains("fork") == true && hello?.side != true && hello?.chat?.isNotEmpty() == true

/** The question before going back: the files go back too only where a checkpoint of them was kept when it was sent. */
@Composable
internal fun RewindQuestion(room: ChatRoom) {
    val item = room.rewinding ?: return
    val words = item.text.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
    val message = if (words.isEmpty()) t(R.string.rewind_the_message) else "“" + (if (words.length > 60) words.take(60).trimEnd() + "…" else words) + "”"
    val turn = room.items.firstOrNull { it.kind == "turn" && it.at > item.at }
    val files = turn?.json?.optJSONObject("checkpoint")?.optString("before")?.isNotEmpty() == true
    val cancel = room::stay
    AlertDialog(
        onDismissRequest = cancel,
        title = { Text(t(R.string.rewind_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(t(R.string.rewind_line, message), color = ink.text, fontSize = 15.sp, lineHeight = 21.sp)
                Text(t(if (files) R.string.rewind_files_line else R.string.rewind_no_checkpoint), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
                room.problem?.let { Text(said(it), Modifier.testTag("rewind-problem"), color = ink.warning, fontSize = 14.sp) }
            }
        },
        confirmButton = {
            Column(horizontalAlignment = Alignment.End) {
                TextButton(onClick = { room.rewind(item, files = false) }, modifier = Modifier.testTag("rewind-keep")) {
                    Text(t(R.string.rewind_keep), color = ink.tint, fontWeight = FontWeight.SemiBold)
                }
                if (files) TextButton(onClick = { room.rewind(item, files = true) }, modifier = Modifier.testTag("rewind-files")) {
                    Text(t(R.string.rewind_files), color = ink.danger)
                }
                TextButton(onClick = cancel, modifier = Modifier.testTag("rewind-cancel")) { Text(t(R.string.cancel)) }
            }
        },
        containerColor = ink.layer,
    )
}

/** What a press on a message of the person's own offers: Copy, Edit from Here where it can be gone back to, and Repeat
 * This… where a scheduled task can say its words again (0.30), as the window's menu of a message has them. */
@Composable
internal fun SaidMenu(room: ChatRoom, item: ChatItem, open: Boolean, dismiss: () -> Unit, repeat: (() -> Unit)? = null) {
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    Menu(open, dismiss) {
        Choice(G.Copy, R.string.copy, "said-copy") {
            dismiss()
            clipboard.setText(androidx.compose.ui.text.AnnotatedString(item.text))
        }
        if (room.editable(item)) Choice(G.Pencil, R.string.rewind_edit, "said-edit") {
            dismiss()
            room.problem = null
            room.rewinding = item
        }
        if (repeat != null && room.repeats(item)) Choice(G.RotateCcwClock, R.string.task_repeat, "said-repeat") {
            dismiss()
            repeat()
        }
    }
}

/** Under an answer that ended a turn: Fork from Here, and Continue with Another Agent, in a menu of their own. */
@Composable
internal fun AnswerTakeback(state: WorkspaceState, room: ChatRoom, answer: ChatItem) {
    if (!room.endsTurn(answer) || room.hello?.chat.isNullOrEmpty()) return
    var open by remember(answer.id) { mutableStateOf(false) }
    var picking by remember(answer.id) { mutableStateOf(false) }
    val label = t(R.string.takeback_more)
    Box {
        // "Fork" in words (0.31): the branch's sign stands for this alone now.
        Row(Modifier.heightIn(min = 40.dp).clip(CircleShape).clickable(role = Role.Button) { open = true }
            .semantics(mergeDescendants = true) { contentDescription = label }.testTag("answer-more-${answer.id}").padding(horizontal = 11.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Glyph(G.GitBranch, tint = ink.muted, size = 16.dp)
            Text(t(R.string.chat_fork_word), color = ink.muted, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
        Menu(open, { open = false }) {
            if (room.forks) Choice(G.GitBranch, R.string.fork_here, "fork-here") {
                open = false
                state.host.goOnFrom(room, answer.turn, GoOn.Fork)
            }
            Choice(G.Bot, R.string.continue_with, "continue-with") { open = false; picking = true }
        }
    }
    if (picking) ContinuePicker(room, answer.turn) { picking = false }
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

/** "Continue with…": the profiles whose agent has a chat here, as the picker shows them, hidden ones left out; the chosen one
 * opens in a new chat tab beside, told what was said. */
@Composable
internal fun ContinuePicker(room: ChatRoom, at: String?, draft: String? = null, dismiss: () -> Unit) {
    val host = room.host
    val say = appWords()
    LaunchedEffect(host) { host.readPlans() }
    val profiles = host.agentProfiles.orEmpty().filter { !it.hidden && host.canChat(it.program) }
    Sheet(t(R.string.continue_title), dismiss) {
        if (profiles.isEmpty()) Text(t(R.string.continue_none), color = ink.muted, fontSize = 15.sp)
        Column(Modifier.testTag("continue-list")) {
            for (profile in profiles) PickerRow(host, profile, false, say) {
                dismiss()
                host.goOnFrom(room, at, GoOn.Continue, profile, draft)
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
