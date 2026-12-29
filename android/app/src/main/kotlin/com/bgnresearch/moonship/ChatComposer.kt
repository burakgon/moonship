package com.bgnresearch.moonship

import android.content.pm.PackageManager
import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.skill
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.More
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fieldKeyboard
import com.bgnresearch.moonship.kit.keepsFocus
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

/** What stands at a chat's foot: the round way to its Terminal, and the field with the words, and under them "+", who answers and what it may do, the
 * microphone, and the round button that sends them or stops the agent. [says] is what becomes of the words now, and [over] what stands in the plane over them. */
@Composable
internal fun ChatComposer(state: WorkspaceState, session: Session, room: ChatRoom, says: Saying, over: Over, focus: FocusRequester,
    does: ChatDoes, talker: Talker, opens: (FootPage) -> Unit, focused: (Boolean) -> Unit) {
    val writing = room.writing
    val listens = room.talk.busy
    val pickers = chatPickers(room)
    // Words begun now are for the card that stands: its no, or the answer of one's own. Ones begun before it are not, and the field says so to
    // whoever hears it.
    val none by remember(writing) { derivedStateOf { writing.field.text.isEmpty() } }
    val card = room.asks.taking?.takeUnless { it.away }?.takeIf { says.instead || none && writing.clear }
    val runs = "shell" in room.state?.can.orEmpty()
    val asks = t(R.string.foot_ask)
    val message = t(R.string.foot_message)
    val hints = if (room.talk.phase == Talk.Phase.Listens) listenHints(room.talk) else when (card?.no) {
        true -> listOf(t(R.string.foot_instead))
        false -> if (room.asks.notes) listOf(t(R.string.card_note), t(R.string.card_note_short)) else listOf(t(R.string.card_own), t(R.string.card_own_short))
        null -> if (writing.editing != null) listOf(message) else remember(asks, message, runs) { hintsOf(asks, runs) + message }
    }
    val proposed by remember(room) { derivedStateOf { room.proposed.takeUnless { room.talk.busy } } }
    KeyboardOnCall(writing.calls, focus, called = writing::called)
    val keyboard = fieldKeyboard()
    val scope = rememberCoroutineScope()
    BackHandler(writing.full) { writing.full = false }
    FootRow(state, session, if (writing.full) Modifier.fillMaxHeight() else Modifier) { fills ->
        ChatPill(writing.field, fills, full = writing.full, tap = { scope.launch { keyboard.to(focus) } },
            files = { ChatEnclosed(room) },
            add = { if (listens) TalkCancel(room.talk) else AddMenu(room, pickers, talker) },
            who = { if (!listens) FieldChips(room, opens) },
            corner = { if (!listens) PillCorner(writing.full) { writing.full = !writing.full } },
            talk = { if (!listens && talker.there) TalkButton(talker) },
            listens = if (listens) ({ TalkStrip(talker) }) else null,
            act = { RoundAct(room, says, over, (listens || !says.empty) && !writing.stays && room.writes && !room.ended, writing.stays && writing.fetches || room.talk.sends, does) { act -> if (act == Act.Stop) room.stop() else does.send(says.now) } },
            pieces = writing.pieces) {
            ChatField(room, pickers, hints, proposed, if (card == null) message else hints.first(), focus, does, says, opensPieces(state, session, room), focused)
        }
    }
}

/** Under the words: who answers and how, and what it may do unasked. The second says its word only where the first has said all of its own. */
@Composable
private fun FieldChips(room: ChatRoom, opens: (FootPage) -> Unit) = Layout(listOf({ WhoAnswers(room, opens = opens) }, { WhatItMay(room, opens = opens) })) { (whos, mays), constraints ->
    val may = mays.firstOrNull()
    val least = may?.minIntrinsicWidth(Constraints.Infinity) ?: 0
    val whole = whos.firstOrNull()?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
    val who = whos.firstOrNull()?.measure(Constraints(maxWidth = (constraints.maxWidth - least).coerceAtLeast(0)))
    val left = (constraints.maxWidth - (who?.width ?: 0)).coerceAtLeast(0)
    val rest = may?.measure(Constraints(maxWidth = if ((who?.width ?: 0) < whole) minOf(least, left) else left))
    layout((who?.width ?: 0) + (rest?.width ?: 0), maxOf(who?.height ?: 0, rest?.height ?: 0)) {
        who?.placeRelative(0, 0)
        rest?.placeRelative(who?.width ?: 0, 0)
    }
}

/** What an empty field takes, by [all] it says of that: all of it, and less and less from its end. The last is a line for the shell, where the chat [runs] one. */
internal fun hintsOf(all: String, runs: Boolean): List<String> {
    val parts = all.split(" · ").let { if (runs) it else it.dropLast(1) }
    return parts.indices.reversed().map { parts.subList(0, it + 1).joinToString(" · ") }
}

/** The foot of a conversation that takes no words here: the way to its Terminal, and Stop while it works. */
@Composable
internal fun StopRow(state: WorkspaceState, session: Session, room: ChatRoom, says: Saying, over: Over) = FootRow(state, session) { fills ->
    Spacer(fills)
    if (says.act(over).let { it == Act.Stop || it == Act.Stopping }) RoundAct(room, says, over, enabled = true, busy = false) { room.stop() }
}

/** The round switch, and beside it what the foot is for. The two stand in line at the last of the words, however many there are. */
@Composable
private fun FootRow(state: WorkspaceState, session: Session, modifier: Modifier = Modifier, content: @Composable (Modifier) -> Unit) {
    val switch = state.otherForm(session) != null
    // One height at every session's foot, until the words need more lines.
    val around = (Measure.foot - Measure.target) / 2
    Row(modifier.fillMaxWidth().padding(start = if (switch) 8.dp else FOOT_SIDE, end = FOOT_SIDE, top = around, bottom = around).testTag("chat-composer"),
        horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        FormSwitch(state, session, Modifier.alignBy { it.measuredHeight / 2 })
        content(Modifier.weight(1f).alignBy(PillMiddle))
    }
}

/** What can be done with the words in a chat's field: say them, or run what they name. */
internal class ChatDoes(private val state: WorkspaceState, private val room: ChatRoom, private val says: Saying, private val card: CardKeys,
    /** What is offered over the field for the word being written. */
    private val offers: Suggestions? = null,
    private val opens: (FootPage) -> Unit) {
    private val writing = room.writing

    /** Says what is written: [now], or after the turn, also where it could go at once ([after]). Where it names one of Moonship's own commands that is run. */
    fun send(now: Boolean, after: Boolean = false) {
        // What is being said is part of it: it goes once the last words are there, and only then they are the answer to the card they were said for.
        if (room.asks.waits { send(now || !after && room.instead != null, after) }) return
        if (writing.empty && !writing.waits || writing.stays || !room.writes || room.ended) return
        if (writing.runs) return room.runLine()
        // What stands beside "/clear" is for the conversation it begins.
        val command = room.ours(writing.draft)?.takeIf { writing.alone || it.first.run == Slash.Run.Clear && room.beginsAnew && writing.editing == null }
        if (writing.anew && command == null) room.notAnew()?.let { why ->
            room.problem = why
            return
        }
        when {
            unknown() -> Unit
            // Words for a card answer what is asked here, and are no message.
            command == null && (!now || room.instead == null) && room.carrying.asksWhere { send(now, after) } -> Unit
            command == null -> room.send(now)
            else -> run(command.first, command.second, command.first.name)
        }
    }

    /** Ends the turn that runs, and begins the next with what is written. */
    fun stopAndSend() {
        if (room.asks.waits(::stopAndSend) || !says.restarts || writing.stays || !room.writes || room.ended || unknown()) return
        if (room.carrying.asksWhere(::stopAndSend)) return
        writing.stopAndSend()
    }

    /** Whether what is written begins as a command that the agent does not have, which is said. The words stay: they may be meant as they are, with more to them. */
    private fun unknown(): Boolean {
        val none = (if (writing.alone) Slash.none(writing.draft, room.hello?.agent.orEmpty(), room.state, room.commands) else null) ?: return false
        room.problem = room.app(none, room.hello?.name?.ifEmpty { null } ?: room.app(R.string.chat_agent))
        return true
    }

    /** [one] of what is offered takes the place of the word at the caret. One of Moonship's own that takes no words runs at once, where nothing
     * else is written. */
    fun choose(all: Suggestions, one: Suggestion) {
        val own = one.command
        if (one.path != null) return says(all.sought, one.path)
        if (own != null && own.hint == null && writing.alone && writing.draft.trim() == all.sought.word) return run(own, "", all.sought.word)
        val (words, caret) = inPlace(writing.draft, all.sought, one.puts)
        if (own == null || !all.sought.within) return writing.fill(words, caret)
        // One of Moonship's within a message is done at once, and the message goes on without its word.
        writing.fill(writing.draft.removeRange(all.sought.from, all.sought.to), all.sought.from)
        run(own, "", "")
    }

    /** What the skill at [path] says goes into the message where its name was begun, to be read and changed before it goes. */
    private fun says(sought: Sought, path: String) {
        if (room.early()) return
        val typed = writing.draft.substring(sought.from, sought.to)
        writing.shut = Shut(sought.from, writing.draft)
        room.host.scope.launch {
            val told = try { room.line.skill(path) }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (refusal: ChatRefusal) { return@launch run { room.problem = refusal.words } }
                catch (_: Exception) { return@launch run { room.problem = room.app(R.string.chat_not_sent) } }
            val words = told?.trim()?.ifEmpty { null } ?: return@launch run { room.problem = room.app(R.string.skill_unread) }
            // More may have been written meanwhile, before it or behind it.
            val now = writing.draft
            val at = listOfNotNull(writing.shut?.at, sought.from).firstOrNull { now.startsWith(typed, it) } ?: now.indexOf(typed)
            if (at >= 0) writing.fill(now.replaceRange(at, at + typed.length, words), at + words.length)
        }
    }

    /** Runs [slash] with the words after it. Only what it takes leaves the field: [typed], which names it, and those words where it is for
     * them, once they have arrived. */
    private fun run(slash: Slash, words: String, typed: String) {
        // What is done to the conversation as it stands is not done to one that has gone on: the words stay where they are.
        if ((slash.run == Slash.Run.Clear || slash.run == Slash.Run.Compact || slash.run == Slash.Run.Plan && words.isEmpty()) && room.early()) return
        writing.feels(Felt.Heard)
        when (slash.run) {
            Slash.Run.Clear -> if (!room.beginsAnew) opens(FootPage.Clear) else {
                room.notAnew()?.let { why ->
                    room.problem = why
                    return
                }
                writing.leaves(typed)
                return writing.beginsAnew(!room.saysNothing)
            }
            Slash.Run.Compact -> return writing.give(JSONObject().put("do", "compact").apply { if (words.isNotEmpty()) put("words", words) })
            Slash.Run.Plan -> {
                val mode = room.state?.option("mode")
                val access = Access.of(room.state)?.plan
                val plan = access?.id ?: room.state?.let(Slash::planChoice)?.id ?: return
                val on = access?.on ?: (mode?.value == plan)
                if (words.isEmpty()) room.option("mode", if (on) access?.back ?: mode?.choices?.first()?.id ?: plan else plan)
                else {
                    writing.say(words, now = !says.working, first = if (on) null else JSONObject().put("do", "option").put("id", "mode").put("value", plan))
                    return writing.leaves(writing.draft)
                }
            }
            Slash.Run.Model -> opens(FootPage.Starts)
            Slash.Run.Fork -> room.host.goOnFrom(room, null, GoOn.Fork)
            Slash.Run.Side -> {
                val all = writing.draft
                return room.host.goOnFrom(room, null, GoOn.Side, first = words.ifEmpty { null }) { writing.leaves(all) }
            }
            Slash.Run.Status -> opens(FootPage.About)
            Slash.Run.Usage -> opens(FootPage.Agent)
            Slash.Run.Context -> opens(FootPage.Context)
            Slash.Run.Agents -> opens(FootPage.Agents)
            Slash.Run.Mcp -> opens(FootPage.Servers)
            Slash.Run.Todos -> opens(FootPage.Steps)
            Slash.Run.Changes -> state.openChanges()
        }
        writing.leaves(typed)
    }

    /** What a keyboard's keys do in the field: Return says it, with Ctrl or ⌘ after the turn, with Shift it begins a line. In an empty field
     * Return is for the card over it: it answers a question, and with Ctrl or ⌘ it allows; ← and → go to the question before, and on again. → and Tab
     * take what the agent proposes, as in its own prompt. ↑ in an empty field takes up the last message that waits, to be changed, and where none does brings back what was said last. Esc closes the list over the field,
     * takes the field back from all of the height, leaves a message that is being changed, folds a question to a line and opens it, and in an empty field stops the agent; before all that it throws away what is being said, and calls off
     * what waits for its files to go. */
    fun key(event: KeyEvent): Boolean {
        if (event.type != KeyEventType.KeyDown) return false
        val held = event.nativeKeyEvent.repeatCount > 0
        when (event.key) {
            Key.Enter, Key.NumPadEnter -> {
                if (event.isShiftPressed) return false
                val more = event.isCtrlPressed || event.isMetaPressed
                // Held down it goes once.
                if (held) return true
                if (writing.clear && !room.talk.busy) (if (more) card.command else card.enter)?.invoke() else send(now = says.now && !more, after = more)
            }
            Key.DirectionUp -> {
                if (writing.draft.isNotEmpty() || writing.editing != null) return false
                if (held || room.unread.takeUpLast()) return true
                room.items.lastOrNull { it.kind == "user" && it.text.isNotBlank() }?.let { room.type(it.text) }
            }
            Key.DirectionLeft, Key.DirectionRight -> {
                if (!writing.clear || event.isShiftPressed || event.isCtrlPressed || event.isAltPressed || event.isMetaPressed) return false
                val turns = (if (event.key == Key.DirectionLeft) card.back else card.forth ?: room.proposed?.let { { room.useProposed() } }) ?: return false
                if (!held) turns()
            }
            Key.Tab -> {
                if (held || event.isShiftPressed || event.isCtrlPressed || event.isAltPressed || event.isMetaPressed || room.proposed == null) return false
                room.useProposed()
            }
            Key.Escape -> when {
                held -> Unit
                room.talk.busy -> room.talk.drop()
                writing.held != null -> writing.stay()
                offers != null -> writing.shut = Shut(offers.sought.from, writing.draft)
                writing.full -> writing.full = false
                writing.editing != null -> writing.leave()
                card.fold != null -> card.fold?.invoke()
                writing.empty && says.working && says.stops -> room.stop()
                else -> return false
            }
            else -> return false
        }
        return true
    }
}

/** The words of the field, over its [hints], or over what is [proposed] to be said, with the way to do so; it is [named] the same whatever those say. A line for the shell has letters of one width,
 * and the keyboard changes nothing in it. */
@Composable
private fun ChatField(room: ChatRoom, pickers: ChatPickers, hints: List<String>, proposed: String?, named: String, focus: FocusRequester, does: ChatDoes, says: Saying,
    opens: (WordPiece) -> (() -> Unit)?, focused: (Boolean) -> Unit) {
    val writing = room.writing
    val field = writing.field
    val pieces = writing.pieces
    val drawn = rememberDrawn(pieces)
    var writes by remember { mutableStateOf(false) }
    val line = says.line
    // What the keyboard writes is told as it is written; what is taken back with Ctrl-Z comes by no keyboard, and is seen here.
    LaunchedEffect(writing) { snapshotFlow { field.text.toString() }.collect { writing.typed(it) } }
    val keys by rememberUpdatedState(does)
    val swipe = rememberProposedSwipe()
    CopiesWords(pieces, { FieldOver.copied(it, writing, room.host) }) { BasicTextField(field, Modifier.fillMaxWidth().alpha(if (writing.held == null) 1f else HELD).takesFiles(pickers, room.takesFiles).keepsFocus(field, asks = false, focus) {
        writes = it
        focused(it)
    }.onPreviewKeyEvent { keys.key(it) }
        .semantics { contentDescription = named }.testTag("chat-field"),
        inputTransformation = remember(room, writing) { InputTransformation {
            if (writing.pasted(this)) return@InputTransformation
            spaceTakes(room.proposed.takeUnless { room.talk.busy })
            if (!writing.runs) goOnInList()
            writing.pieces.hold(this)
            writing.typed(asCharSequence().toString())
        } },
        textStyle = Type.body.copy(color = ink.text, fontFamily = if (line) FontFamily.Monospace else null), cursorBrush = SolidColor(Brand.blue),
        // The pill says how many are seen.
        lineLimits = TextFieldLineLimits.MultiLine(1),
        keyboardOptions = if (line) KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, imeAction = ImeAction.Go) else KeyboardOptions(KeyboardCapitalization.Sentences),
        // Of a line Return is its end, as in a shell.
        onKeyboardAction = if (line) KeyboardActionHandler { keys.send(now = true) } else null,
        outputTransformation = drawn.output, onTextLayout = { drawn.laid = it }, scrollState = drawn.scroll,
        decorator = { words ->
            Row(verticalAlignment = if (writing.full) Alignment.Top else Alignment.CenterVertically) {
                Box(Modifier.weight(1f).takesBySwipe(swipe, proposed, { writing.feels(Felt.Heard) }, room::useProposed).padding(vertical = AROUND)) {
                    if (proposed != null) ProposedHint(proposed, swipe) else if (field.text.isEmpty()) PillHint(hints)
                    // Where nobody writes yet a tap is for that, wherever it is.
                    PieceSigns(drawn, { piece -> if (writes) opens(piece) else null }, words)
                }
                if (proposed != null) RoundTarget(G.ArrowUpLeft, t(R.string.foot_use), Color.Transparent, ink.muted, Modifier.semantics { stateDescription = visibleText(proposed) },
                    "chat-proposed", enabled = true, chosen = null) { room.useProposed() }
            }
        }) }
}

/** Brings the keyboard up for a field where something was put into it to go on with: a waiting message, a turn gone back to, an "@"; or as its page opens to be
 * written in. [calls] counts how often that was asked, and [called] is told that it was heeded. A field that is not [there] yet has it once it is. */
@Composable
internal fun KeyboardOnCall(calls: Int, focus: FocusRequester, there: Boolean = true, called: () -> Boolean) {
    val keyboard = fieldKeyboard()
    LaunchedEffect(calls, there) { if (there && called()) keyboard.to(focus) }
}

/** An older chat leaves a message its files where it is changed: none can be added there. */
private val ChatRoom.takesFiles get() = writing.editing.let { it == null || it.out || "move" in state?.can.orEmpty() }

/** "+": what goes with the words, and the two ways to name something in them. */
@Composable
private fun AddMenu(room: ChatRoom, pickers: ChatPickers, talker: Talker) {
    val writing = room.writing
    val can = room.state?.can.orEmpty()
    val changing = writing.editing
    val files = room.takesFiles
    val pictures = can.isEmpty() || "images" in can
    val camera = hasCamera()
    // On a phone on its side the words leave the microphone no room in the field.
    val talks = talker.there && !writing.empty && crowded()
    var open by remember { mutableStateOf(false) }
    Box {
        HeadControl(G.Plus, t(R.string.foot_add), tag = "chat-add") { open = true }
        MenuPopup(open, { open = false }) {
            group {
                item(t(R.string.foot_mention), G.AtSign, "chat-mention") { writing.begin('@') }
                if (changing == null) item(t(R.string.foot_command), G.Command, "chat-command") { writing.begin('/') }
                if (talks) item(t(R.string.talk_start), G.Mic, "chat-talk", onClick = talker::press)
            }
            chosenBy(pickers, files, pictures, camera)
        }
    }
}

/** The ways to choose what goes with words: what the person copied, a photo, the camera and any file. */
internal fun MenuRows.chosenBy(pickers: ChatPickers, files: Boolean, pictures: Boolean, camera: Boolean) = group {
    item(t(R.string.foot_paste), G.ClipboardPaste, "chat-paste") { pickers.paste(files) }
    if (files && pictures) item(t(R.string.foot_photo), G.Image, "chat-photo") { pickers.photo() }
    if (files && pictures && camera) item(t(R.string.foot_camera), G.Camera, "chat-camera") { pickers.photograph() }
    if (files) item(t(R.string.foot_file), G.File, "chat-file") { pickers.file() }
}

@Composable
internal fun hasCamera(): Boolean = LocalContext.current.let { app -> remember(app) { app.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) } }

/** The one round button: it sends, puts in the queue, runs a line, or stops, and once a stop is on its way it is a ring until the turn ends. Where it becomes another while a
 * finger is on its way to it, or by the first of two taps, that press is for what it was, and does nothing. */
@Composable
private fun RoundAct(room: ChatRoom, says: Saying, over: Over, enabled: Boolean, busy: Boolean, does: ChatDoes? = null, press: (Act) -> Unit) {
    // Beside the microphone that listens it sends what is said, and stops nobody else before there are words.
    val act = says.act(over).let { if (room.talk.busy && says.empty) (if (says.now || room.asks.heard) Act.Send else Act.Queue) else it }
    val turned = remember { Turned() }
    turned.to(act, says.ends)
    val name = when (act) {
        Act.None -> return
        Act.Stop, Act.Stopping -> if (says.ends) t(R.string.foot_end_agent, room.agentName()) else t(R.string.chat_stop)
        Act.Queue -> t(R.string.foot_queue)
        Act.Run -> t(R.string.foot_run)
        Act.Send -> t(R.string.chat_send)
    }
    val stop = act == Act.Stop || act == Act.Stopping
    val button = @Composable { more: More? ->
        RoundButton(name, when (act) { Act.Queue -> "chat-queue-button"; Act.Run -> "chat-run"; Act.Stop -> "chat-stop"; Act.Stopping -> "chat-stopping"; else -> "chat-send" },
            able = if (stop) act == Act.Stop else enabled && !busy, waits = if (stop) act == Act.Stopping else busy, stop, if (act == Act.Run) G.Play else G.ArrowUp, more = more.takeUnless { stop }) {
            if (!turned.justNow) press(act)
        }
    }
    if (does == null) button(null) else SendingWays(says, does, content = button)
}

/** The round button at the end of a field: it sends what is written, or [stop]s. It [waits] for a file that is being read, or for the turn to end. One that does something else
 * while nothing can be sent is grey and yet takes a press: it is not [lit]. */
@Composable
internal fun RoundButton(name: String, tag: String, able: Boolean, waits: Boolean, stop: Boolean = false, sign: G = G.ArrowUp, lit: Boolean = able, more: More? = null, press: () -> Unit) {
    val reads = t(if (stop) R.string.agent_stopping else R.string.foot_file_waits)
    val source = remember { MutableInteractionSource() }
    val ground = when { stop -> ink.text; lit || waits -> Brand.blue; else -> ink.text.copy(alpha = .07f) }
    Box(Modifier.size(Measure.target).combinedClickable(source, null, able, role = Role.Button, onLongClickLabel = more?.name, onLongClick = more?.open, onClick = press).semantics {
        contentDescription = name
        if (waits) stateDescription = reads
    }.testTag(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(ground).indication(source, LocalIndication.current), contentAlignment = Alignment.Center) {
            val tint = if (stop) ink.base else Brand.onBlue
            if (waits) TurningRing(size = 18.dp, tint = tint, track = tint.copy(alpha = .3f))
            else if (stop) Box(Modifier.size(12.dp).clip(RoundedCornerShape(3.dp)).background(tint))
            else Glyph(sign, tint = if (lit) tint else ink.text.copy(alpha = .35f), size = if (sign == G.Play) 16.dp else 20.dp)
        }
    }
}

/** When the button became another one: one that stops for one that sends, one that ends the agent, a ring, or the other way round. Whether it sends or puts in the queue is one to the
 * finger. */
internal class Turned(private val clock: () -> Long = SystemClock::elapsedRealtime) {
    private var was: Any? = null
    private var at: Long? = null
    /** A press now was meant for what stood there before. */
    val justNow get() = at?.let { clock() - it < WHILE } == true

    fun to(act: Act, ends: Boolean) {
        val now: Any = when (act) { Act.Send, Act.Queue, Act.Run -> Act.Send; Act.Stop -> act to ends; else -> act }
        if (was != null && was != now) at = clock()
        was = now
    }

    companion object {
        const val WHILE = 700L
    }
}

/** From the edge of the window to the field, and to what stands over it. */
internal val FOOT_SIDE = 12.dp
