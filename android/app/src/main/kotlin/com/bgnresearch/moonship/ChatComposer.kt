package com.bgnresearch.moonship

import android.content.pm.PackageManager
import android.os.SystemClock
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fieldKeyboard
import com.bgnresearch.moonship.kit.keepsFocus
import org.json.JSONObject

/** The one row at a chat's foot: the round way to its Terminal, and the field with "+", the words, who answers, and the round button that
 * sends them or stops the agent. [says] is what becomes of the words now, and [over] what stands in the plane over them. */
@Composable
internal fun ChatComposer(state: WorkspaceState, session: Session, room: ChatRoom, says: Saying, over: Over, typing: Boolean, focus: FocusRequester,
    does: ChatDoes, opens: (FootPage) -> Unit, focused: (Boolean) -> Unit) {
    val writing = room.writing
    val pickers = chatPickers(room)
    // Words begun now are for the card that stands: its no, or the answer of one's own. Ones begun before it are not, and the field says so to
    // whoever hears it.
    val none by remember(writing) { derivedStateOf { writing.field.text.isEmpty() } }
    val card = room.asks.taking?.takeUnless { it.away }?.takeIf { if (none) writing.clear else says.instead }
    val hints = when (card?.no) {
        true -> listOf(t(R.string.foot_instead))
        false -> listOf(t(R.string.card_own), t(R.string.card_own_short))
        null -> listOf(t(R.string.foot_message))
    }
    KeyboardOnCall(writing.calls, focus, called = writing::called)
    FootRow(state, session) { fills ->
        ChatPill(writing.field, hints, typing, fills,
            files = { ChatEnclosed(room) },
            add = { AddMenu(room, pickers) },
            who = { WhoAnswers(room, opens = opens) },
            act = { RoundAct(says.act(over), !says.empty && room.writes && !room.ended, writing.waits) { act -> if (act == Act.Stop) room.stop() else does.send(says.now) } }) {
            ChatField(room, hints, focus, does, says, focused)
        }
    }
}

/** The foot of a conversation that takes no words here: the way to its Terminal, and Stop while it works. */
@Composable
internal fun StopRow(state: WorkspaceState, session: Session, room: ChatRoom, says: Saying, over: Over) = FootRow(state, session) { fills ->
    Spacer(fills)
    if (says.act(over) == Act.Stop) RoundAct(Act.Stop, enabled = true, busy = false) { room.stop() }
}

/** The round switch, and beside it what the foot is for. The two stand in line at the last of the words, however many there are. */
@Composable
private fun FootRow(state: WorkspaceState, session: Session, content: @Composable (Modifier) -> Unit) {
    val switch = state.otherForm(session) != null
    // One height at every session's foot, until the words need more lines.
    val around = (Measure.foot - Measure.target) / 2
    Row(Modifier.fillMaxWidth().padding(start = if (switch) 8.dp else FOOT_SIDE, end = FOOT_SIDE, top = around, bottom = around).testTag("chat-composer"),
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

    /** Says what is written: [now], or after the turn. Where it names one of Moonship's own commands that is run. */
    fun send(now: Boolean) {
        if (writing.empty || writing.waits || !room.writes || room.ended) return
        val command = if (writing.alone) room.ours(writing.draft) else null
        // The words stay: they may be meant as they are, with more to them.
        val none = if (writing.alone) Slash.none(writing.draft, room.hello?.agent.orEmpty(), room.state, room.commands) else null
        when {
            none != null -> room.problem = room.app(none, room.hello?.name?.ifEmpty { null } ?: room.app(R.string.chat_agent))
            command == null -> room.send(now)
            else -> run(command.first, command.second, command.first.name)
        }
    }

    /** [one] of what is offered takes the place of the word at the caret. One of Moonship's own that takes no words runs at once, where nothing
     * else is written. */
    fun choose(all: Suggestions, one: Suggestion) {
        val own = one.command
        if (own != null && own.hint == null && writing.alone && writing.draft.trim() == all.sought.word) return run(own, "", all.sought.word)
        val (words, caret) = inPlace(writing.draft, all.sought, one.value)
        writing.fill(words, caret)
    }

    /** Runs [slash] with the words after it. Only what it takes leaves the field: [typed], which names it, and those words where it is for
     * them, once they have arrived. */
    private fun run(slash: Slash, words: String, typed: String) {
        when (slash.run) {
            Slash.Run.Clear -> opens(FootPage.Clear)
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
     * Return is for the card over it: it answers a question, and with Ctrl or ⌘ it allows; ← and → go to the question before, and on again. ↑ in an
     * empty field brings back what was said last. Esc closes the list over the field, leaves a message that is being changed, folds a question to a
     * line and opens it, and in an empty field stops the agent. */
    fun key(event: KeyEvent): Boolean {
        if (event.type != KeyEventType.KeyDown) return false
        val held = event.nativeKeyEvent.repeatCount > 0
        when (event.key) {
            Key.Enter, Key.NumPadEnter -> {
                if (event.isShiftPressed) return false
                val more = event.isCtrlPressed || event.isMetaPressed
                // Held down it goes once.
                if (held) return true
                if (writing.clear) (if (more) card.command else card.enter)?.invoke() else send(now = says.now && !more)
            }
            Key.DirectionUp -> {
                if (writing.draft.isNotEmpty() || writing.editing != null) return false
                room.items.lastOrNull { it.kind == "user" && it.text.isNotBlank() }?.let { room.type(it.text) }
            }
            Key.DirectionLeft, Key.DirectionRight -> {
                if (!writing.clear || event.isShiftPressed || event.isCtrlPressed || event.isAltPressed || event.isMetaPressed) return false
                val turns = (if (event.key == Key.DirectionLeft) card.back else card.forth) ?: return false
                if (!held) turns()
            }
            Key.Escape -> when {
                held -> Unit
                offers != null -> writing.shut = Shut(offers.sought.from, writing.draft)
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

@Composable
private fun ChatField(room: ChatRoom, hints: List<String>, focus: FocusRequester, does: ChatDoes, says: Saying, focused: (Boolean) -> Unit) {
    val writing = room.writing
    val field = writing.field
    // What the keyboard writes is told as it is written; what is taken back with Ctrl-Z comes by no keyboard, and is seen here.
    LaunchedEffect(writing) { snapshotFlow { field.text.toString() }.collect { writing.typed(it) } }
    val keys by rememberUpdatedState(does)
    BasicTextField(field, Modifier.fillMaxWidth().keepsFocus(field, asks = false, focus, told = focused).onPreviewKeyEvent { keys.key(it) }
        .semantics { contentDescription = hints.first() }.testTag("chat-field"),
        inputTransformation = remember(writing) { InputTransformation { writing.typed(asCharSequence().toString()) } },
        textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.MultiLine(1, LINES),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        decorator = { words ->
            Box(Modifier.padding(vertical = AROUND)) {
                if (field.text.isEmpty()) PillHint(hints)
                words()
            }
        })
}

/** Brings the keyboard up for a field where something was put into it to go on with: a waiting message, a turn gone back to, an "@"; or as its page opens to be
 * written in. [calls] counts how often that was asked, and [called] is told that it was heeded. A field that is not [there] yet has it once it is. */
@Composable
internal fun KeyboardOnCall(calls: Int, focus: FocusRequester, there: Boolean = true, called: () -> Boolean) {
    val keyboard = fieldKeyboard()
    LaunchedEffect(calls, there) { if (there && called()) keyboard.to(focus) }
}

/** "+": what goes with the words, and the two ways to name something in them. */
@Composable
private fun AddMenu(room: ChatRoom, pickers: ChatPickers) {
    val writing = room.writing
    val can = room.state?.can.orEmpty()
    val changing = writing.editing
    // An older chat leaves a message its files where it is changed: none can be added there.
    val files = changing == null || changing.out || "move" in can
    val pictures = can.isEmpty() || "images" in can
    val camera = hasCamera()
    var open by remember { mutableStateOf(false) }
    Box {
        HeadControl(G.Plus, t(R.string.foot_add), tag = "chat-add") { open = true }
        MenuPopup(open, { open = false }) {
            group {
                item(t(R.string.foot_mention), G.AtSign, "chat-mention") { writing.begin('@') }
                if (changing == null) item(t(R.string.foot_command), G.Command, "chat-command") { writing.begin('/') }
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

/** The one round button: it sends, puts in the queue, or stops. Where it becomes the other while a finger is on its way to it, or by the first
 * of two taps, that press is for what it was, and does nothing. */
@Composable
private fun RoundAct(act: Act, enabled: Boolean, busy: Boolean, press: (Act) -> Unit) {
    val turned = remember { Turned() }
    turned.to(act)
    if (act == Act.None) return
    val stop = act == Act.Stop
    val able = stop || enabled && !busy
    RoundButton(t(when (act) { Act.Stop -> R.string.chat_stop; Act.Queue -> R.string.foot_queue; else -> R.string.chat_send }),
        when (act) { Act.Stop -> "chat-stop"; Act.Queue -> "chat-queue-button"; else -> "chat-send" }, able, busy && !stop, stop) { if (!turned.justNow) press(act) }
}

/** The round button at the end of a field: it sends what is written, or [stop]s. It [waits] for a file that is being read. */
@Composable
internal fun RoundButton(name: String, tag: String, able: Boolean, waits: Boolean, stop: Boolean = false, press: () -> Unit) {
    val reads = t(R.string.foot_file_waits)
    val source = remember { MutableInteractionSource() }
    val ground = when { stop -> ink.text; able || waits -> Brand.blue; else -> ink.text.copy(alpha = .07f) }
    Box(Modifier.size(Measure.target).clickable(source, null, able, role = Role.Button, onClick = press).semantics {
        contentDescription = name
        if (waits) stateDescription = reads
    }.testTag(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(ground).indication(source, LocalIndication.current), contentAlignment = Alignment.Center) {
            if (waits) TurningRing(size = 18.dp, tint = Brand.onBlue, track = Brand.onBlue.copy(alpha = .3f))
            else if (stop) Box(Modifier.size(12.dp).clip(RoundedCornerShape(3.dp)).background(ink.base))
            else Glyph(G.ArrowUp, tint = if (able) Brand.onBlue else ink.text.copy(alpha = .35f), size = 20.dp)
        }
    }
}

/** When the button turned from one that stops into one that sends, or back. */
private class Turned {
    private var stops: Boolean? = null
    private var at = 0L
    val justNow get() = SystemClock.elapsedRealtime() - at < 350

    fun to(act: Act) {
        val now = act == Act.Stop
        if (stops != null && stops != now) at = SystemClock.elapsedRealtime()
        stops = now
    }
}

/** From the edge of the window to the field, and to what stands over it. */
internal val FOOT_SIDE = 12.dp
