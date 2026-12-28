package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatHold
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Hand
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.InHand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Notices
import com.bgnresearch.moonship.kit.PartRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.liftedIn
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** One that waits can go before its turn: into the turn at work, where the agent reads what is said meanwhile, or past what holds them all. Past what is on its way, as a
 * repository, nothing can. */
internal val ChatState.goes: Boolean get() = "move" in can && (stands != null || working && "steer" in can && (waitsFor == null || waitsFor == ChatHold.Folder))
/** What waits does so for its repository, or for the yes to its folder: that is told over the conversation or asked over the field. */
internal val ChatState.brought: Boolean get() = waitsFor == ChatHold.Clone || waitsFor == ChatHold.Trust

/** What waits at the end of a conversation, row by row in the order it will be said. */
internal sealed interface WaitRow {
    val key: String

    /** Why nothing of it goes by itself ([held]), or how many there are, with what can be done with them all. */
    data class Head(val held: String?, val count: Int) : WaitRow { override val key get() = "waits" }
    /** A message in the agent's queue; [place] is where in it. */
    data class Waits(val item: ChatItem, val place: Int) : WaitRow { override val key get() = "w" + item.id }
    /** Where the one that is being changed in the field goes back to. */
    data class Changing(val item: String) : WaitRow { override val key get() = "w$item" }
    /** The next few stand; the rest, [more] of them, by a press. None are left out where all are shown. */
    data class Rest(val more: Int) : WaitRow { override val key get() = "waits-rest" }
    /** Said here and not yet taken by the chat: on its way, waiting for the connection, or refused. */
    data class Unsent(val outgoing: Outgoing) : WaitRow { override val key get() = "o" + outgoing.key }
}

/** The rows of what waits: the agent's [queue], of which [most] show unless [all] are asked for, with the one that is being changed
 * ([changing] is it and its place) and those on their way back from that where they belong; then what the chat has not taken yet. */
internal fun waitRows(queue: List<ChatItem>, held: String?, changing: Pair<String, Int>?, outbox: List<Outgoing>, all: Boolean, most: Int): List<WaitRow> {
    val back = outbox.filter { it.takes != null || it.place != null }
    val line = queue.mapIndexedTo(ArrayList<WaitRow>()) { place, item ->
        if (changing?.first == item.id) WaitRow.Changing(item.id)
        else back.firstOrNull { it.takes == item.id }?.let { WaitRow.Unsent(it) } ?: WaitRow.Waits(item, place)
    }
    if (changing != null && line.none { it is WaitRow.Changing }) line.add(changing.second.coerceIn(0, line.size), WaitRow.Changing(changing.first))
    for (outgoing in back) if (line.none { it is WaitRow.Unsent && it.outgoing.key == outgoing.key })
        line.add((outgoing.place ?: line.size).coerceIn(0, line.size), WaitRow.Unsent(outgoing))
    val rows = ArrayList<WaitRow>()
    if (line.isNotEmpty() && (held != null || queue.size > 1)) rows += WaitRow.Head(held, queue.size)
    // The one that is being changed is never folded away: its way out is there.
    val shown = if (all || line.size <= most) line else line.filterIndexed { at, row -> at < most || row is WaitRow.Changing || row is WaitRow.Unsent }
    rows += shown
    if (line.size > most && (all || shown.size < line.size)) rows += WaitRow.Rest(line.size - shown.size)
    outbox.filter { it !in back }.mapTo(rows) { WaitRow.Unsent(it) }
    return rows
}

/** Whether all that waits is shown, for as long as the chat is open. */
private const val ALL = "waits"

internal fun ChatRoom.waitRows(most: Int): List<WaitRow> {
    val all = waiting
    // What waits for a file says so itself.
    val stands = state?.stands?.takeUnless { why -> why.startsWith("Waits for ") && all.any { it.awaits.isNotEmpty() } }
    // One that begins a new conversation in a Terminal is in the chat a while before that has begun, and is answered then.
    val unsent = outbox.filterNot { out -> out.anew && items.asReversed().any { it.kind == "user" && it.json.optString("key") == out.key } }
    return waitRows(all, stands, editing?.let { it.item to it.place }, unsent, opened[ALL] == true, most)
}

/** [rows] at the end of a list that is laid out from its end; [carry] moves the messages among them. */
internal fun LazyListScope.waits(room: ChatRoom, rows: List<WaitRow>, carry: QueueCarry? = null) = items(rows.asReversed(), key = { it.key }, contentType = { it::class }) { row ->
    Box(carry?.run { Modifier.inLine(this@items, row.key) } ?: Modifier) { WaitLine(room, row, carry) }
}

/** One row of what waits; [lifted], as it lies in the hand. */
@Composable
private fun WaitLine(room: ChatRoom, row: WaitRow, carry: QueueCarry?, lifted: Boolean = false) = when (row) {
    is WaitRow.Head -> WaitHead(room, row)
    is WaitRow.Waits -> WaitingMessage(room, row, carry, lifted)
    is WaitRow.Changing -> ChangingMessage(room, row)
    is WaitRow.Rest -> Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.CenterEnd) {
        WaitAction(if (row.more == 0) t(R.string.queue_fewer) else pluralStringResource(R.plurals.queue_more, row.more, row.more), "queue-all") {
            room.opened[ALL] = row.more > 0
        }
    }
    is WaitRow.Unsent -> UnsentMessage(room, row, carry, lifted)
}

/** The message in the hand, over the conversation, whose rows keep [sides] free: on a ground of its own, no larger than it needs. */
@Composable
internal fun InHand(room: ChatRoom, hand: Hand, sides: Dp) = InHand(hand) { load ->
    if (load is QueueCarry.Carried) Box(Modifier.fillMaxWidth().padding(horizontal = sides - LIFTED).offset(y = -LIFTED), contentAlignment = Alignment.TopEnd) {
        Box(Modifier.liftedIn(hand, chatGround(), if (ink.dark) Plane.raised else chatGround(), CORNER + LIFTED).padding(LIFTED)) { WaitLine(room, load.row, null, lifted = true) }
    }
}

/** Over what waits: that it is paused, and since when, with Clear All and Resume; or how many wait, to be sent all at once. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WaitHead(room: ChatRoom, row: WaitRow.Head) {
    // An older chat only lets the queue go on.
    val each = "move" in room.state?.can.orEmpty()
    val waiting = room.waiting
    if (row.held == null && room.state?.goes != true) return
    Row(Modifier.fillMaxWidth().padding(top = 20.dp).testTag("chat-queue-list"), horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
        AtFirstLine(Type.row, Modifier.padding(top = 14.dp)) {
            Glyph(if (row.held == null) G.Clock3 else G.CirclePause, tint = if (row.held == null) ink.muted else ink.warning, size = 18.dp.grown())
        }
        WordsAndEnd(Type.row, Modifier.weight(1f), around = 14.dp, below = (-14).dp, hang = ACTION, end = {
            FlowRow {
                if (row.held == null) WaitAction(t(R.string.queue_send_all), "queue-send-all", enabled = room.there) { room.taken.now(waiting.filter { it.state != "failed" }) }
                else {
                    // Undo stands over the field then.
                    if (each && row.count > 1) WaitAction(t(R.string.queue_clear_all), "queue-clear-all", quiet = true, enabled = room.there) { room.taken.takeOut(waiting) }
                    WaitAction(t(if (each) R.string.queue_resume else R.string.chat_send_waiting), "chat-go", enabled = room.there) { room.go() }
                }
            }
        }) {
            NameText(row.held?.let { said(it) } ?: pluralStringResource(R.plurals.queue_waiting, row.count, row.count), Modifier.padding(vertical = 14.dp),
                color = if (row.held == null) ink.muted else ink.warning)
        }
    }
}

/** A message that waits for the turn's end, where it will be said: dashed, for it has not been. A press on it opens what can be done with it; held, it is moved among the others. */
@Composable
private fun WaitingMessage(room: ChatRoom, row: WaitRow.Waits, carry: QueueCarry?, lifted: Boolean) {
    val message = row.item
    val can = room.state?.can.orEmpty()
    val each = "move" in can
    val lost = message.state == "failed"
    val state = room.state
    val held = state?.held != null
    val goes = state?.goes == true
    val brought = state?.brought == true
    val count = room.waiting.size
    val other = room.editing != null
    val takes = {
        room.taken.open(message.id, false)
        room.writing.change(message)
    }
    val leaves = { room.taken.takeOut(listOf(message)) }
    // While the chat has not answered what was asked about it, nothing is asked again; nor of a copy, for by the time that is heard the message may have gone. Its words are copied there all the same.
    val quiet = room.taken.asks(message)
    val asked = quiet || room.kept.shows
    val there = room.there
    val names = message.objects("files").map { it.optString("name").ifEmpty { it.optString("path").substringAfterLast('/') } }
    val context = LocalContext.current
    // One the person did not write says who sent it before its words.
    val who = sender(message)?.let { saidSender(it) }
    val up = t(R.string.queue_up)
    val down = t(R.string.queue_down)
    // For TalkBack: a finger takes it there.
    val steps = if (!each || !there) emptyList() else listOfNotNull(up.takeIf { row.place > 0 }?.let { CustomAccessibilityAction(it) { room.move(message.id, row.place - 1); true } },
        down.takeIf { row.place < count - 1 }?.let { CustomAccessibilityAction(it) { room.move(message.id, row.place + 1); true } })
    WaitBubble(message.text, names, "waiting-${message.id}", more = "waiting-more-${message.id}", lifted = lifted, steps = steps,
        meant = { room.taken.meant() }, quiet = quiet, hold = { close -> carry?.lift(row, close) }, whole = room.taken.opened(message.id),
        turn = { room.taken.open(message.id, it) }, who = who, dots = !brought, menu = {
        group {
            if (!lost) item(t(R.string.queue_edit), G.Pencil, "waiting-change-${message.id}", note = if (other) t(R.string.wait_change_first) else null, enabled = !other && !asked, onClick = takes)
            if (message.text.isNotEmpty()) item(t(R.string.copy), G.Copy, "waiting-copy") { context.copy(message.text) }
        }
        group { item(t(R.string.queue_remove), G.Trash, "waiting-remove-${message.id}", danger = true, enabled = !asked, onClick = leaves) }
    }) {
        val meant = message.meant
        // In a language whose names take an ending, that of where they are.
        val turkish = LocalConfiguration.current.locales[0].language == "tr"
        val why = when {
            lost -> said(message.json.optString("why")).ifEmpty { t(R.string.chat_not_sent) }
            message.changing != null -> t(R.string.wait_changed_on, BranchWords.on(visibleText(message.changing!!), turkish))
            message.awaits.isNotEmpty() -> message.awaits.let { all ->
                val from = BranchWords.from(visibleText(all[0].from), turkish)
                if (all.size == 1) t(R.string.wait_file, visibleText(all[0].name), from) else pluralStringResource(R.plurals.wait_files, all.size, all.size, from)
            }
            meant != null -> t(R.string.wait_meant, visibleText(abbreviate(meant)), visibleText(abbreviate(room.line.folder.orEmpty())))
            state?.waitsFor == ChatHold.Edit && other -> t(R.string.wait_yours)
            brought -> null
            held || room.sleeps || state?.asksFirst == true -> t(R.string.wait_held)
            else -> t(R.string.wait_turn)
        }
        if (why != null) WaitState(why, if (lost) ink.danger else if (meant != null) ink.warning else ink.muted, "waiting-state-${message.id}")
        if (brought && !lost && message.changing == null) WaitAction(t(R.string.queue_edit), "waiting-change-${message.id}", quiet = true, enabled = !other && !asked, press = takes)
        if (brought) WaitAction(t(R.string.queue_remove), "waiting-remove-${message.id}", quiet = true, enabled = !asked, press = leaves)
        else if (meant != null) WaitAction(t(R.string.chat_send), "waiting-now-${message.id}", enabled = there && !asked) { if (room.taken.meant()) room.taken.now(listOf(message)) }
        else if (goes && !lost) WaitAction(t(R.string.foot_send_now), "waiting-now-${message.id}", enabled = there && !asked) { if (room.taken.meant()) room.taken.now(listOf(message)) }
    }
}

/** The place of the message that is in the field to be changed, and its way back there as it was. */
@Composable
private fun ChangingMessage(room: ChatRoom, row: WaitRow.Changing) {
    WaitBubble(t(R.string.wait_changing), emptyList(), "waiting-${row.item}", tint = Brand.word, menu = null) {
        WaitAction(t(R.string.foot_cancel_edit), "waiting-leave") { room.writing.leave() }
    }
}

/** What was said and the chat has not taken: on its way, waiting for the connection, or refused, and then with why. */
@Composable
private fun UnsentMessage(room: ChatRoom, row: WaitRow.Unsent, carry: QueueCarry?, lifted: Boolean) {
    val outgoing = row.outgoing
    val writing = room.writing
    val why = outgoing.why
    val context = LocalContext.current
    val there = room.connected && room.ready
    // Most are taken in a blink, and say nothing of it.
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(700)
        slow = true
    }
    val names = outgoing.files.map { it.name } + outgoing.kept.map { it.optString("name") }
    var whole by remember { mutableStateOf(false) }
    val over = writing.over(outgoing)
    // One that waits for the connection, or for its files, is still the person's own. By the press it may be on its way.
    val waits = (!there || over != null) && writing.waitsHere(outgoing)
    WaitBubble(KeyPlace.named(outgoing.text), names, "outgoing-${outgoing.key}", more = "unsent-more", lifted = lifted, hold = { close -> carry?.lift(row, close) }, whole = whole, turn = { whole = it },
        menu = if (why == null && !waits) null else ({
        group {
            item(t(R.string.queue_edit), G.Pencil, "unsent-edit") { if (why != null || writing.waitsHere(outgoing)) writing.recall(outgoing) }
            if (outgoing.text.isNotEmpty()) item(t(R.string.copy), G.Copy, "unsent-copy") { context.copy(outgoing.text) }
        }
        group { item(t(R.string.queue_remove), G.Trash, "unsent-drop", danger = true) { if (why != null) writing.forget(outgoing) else room.taken.takeBack(outgoing) } }
    })) {
        when {
            why != null -> {
                WaitState(said(why), ink.danger, "unsent-why")
                WaitAction(t(R.string.chat_try_again), "unsent-again") { writing.retry(outgoing) }
            }
            !there -> WaitState(if (room.host.online) t(R.string.chat_waits) else t(R.string.chat_goes_when, visibleText(room.host.profile.name)), ink.muted, "waits-${outgoing.key}")
            slow && over != null -> WaitState(t(R.string.chat_sending_part, percent(over.toDouble(), LocalConfiguration.current.locales[0])), ink.muted, "sending-${outgoing.key}") {
                PartRing(over, size = 14.dp.grown())
            }
            slow -> WaitState(t(R.string.chat_sending), ink.muted, "sending-${outgoing.key}")
        }
    }
}

/** The words of a chat whose tab was closed before they went, on this computer or here: they can be taken along. */
@Composable
internal fun Unsent(host: Computer, notices: Notices) {
    val words = host.unsent
    val says = t(R.string.foot_closed_unsent)
    val copy = t(R.string.copy)
    val context = LocalContext.current
    LaunchedEffect(words) {
        if (words == null) return@LaunchedEffect
        host.unsent = null
        notices.say(Notice(says, copy, failed = true, tag = "chat-unsent", actionTag = "chat-unsent-copy") { context.copy(words) })
    }
}

/** Words that have not been said yet, in the place of a message at the right: its outline dashed. Under them what they wait for, with what can
 * be done at once, and the rest in the [menu] at "…". Held, the words are taken up ([hold]) with their menu; TalkBack has [steps] for that. [lifted], they are as wide as they
 * need, and stand off from nothing. A touch that is not [meant] for them does nothing; [quiet], something is asked about them already. Of a long one the first rows stand, and an
 * arrow at their end opens it where it stands ([turn]), to about as much as the screen has ([whole]). [who] sent it, where that is not the person. Without [dots] what the menu
 * has stands under it by its name, and the menu comes at the words alone. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WaitBubble(words: String, files: List<String>, tag: String, tint: Color = ink.text, more: String = "", lifted: Boolean = false,
    steps: List<CustomAccessibilityAction> = emptyList(), meant: () -> Boolean = { true }, quiet: Boolean = false, hold: ((close: () -> Unit) -> Unit)? = null,
    whole: Boolean = false, turn: (whole: Boolean) -> Unit = {}, who: String? = null, dots: Boolean = true, menu: (MenuRows.() -> Unit)?, under: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    // The same menu, beside the words themselves: who holds them sees what is held.
    var shown by remember { mutableStateOf(false) }
    val opens = t(R.string.more)
    Column(if (lifted) Modifier else Modifier.fillMaxWidth().padding(top = WAITS_APART), horizontalAlignment = Alignment.End) {
        Box {
            Column(Modifier.atMost(.84f).clip(RoundedCornerShape(CORNER)).then(if (menu == null) Modifier else Modifier.combinedClickable(null, if (shown) null else LocalIndication.current, onClickLabel = opens,
                role = Role.Button, onLongClick = {
                    shown = true
                    hold?.invoke { shown = false }
                }) { if (meant()) shown = true }.semantics { customActions = steps }).dashed(ink.text.copy(alpha = .3f)).testTag(tag).padding(horizontal = 15.dp, vertical = 10.dp),
                horizontalAlignment = Alignment.End) {
                for (name in files.take(FILES)) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    AtFirstLine(Type.second, width = 16.dp) { Glyph(G.File, tint = ink.muted, size = 14.dp.grown()) }
                    Text(name, color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                }
                if (files.size > FILES) Text("+${files.size - FILES}", color = ink.muted, style = Type.second)
                val quotes = remember(words) { quotesOf(words) }
                if (quotes != null) QuotedWords(quotes.all, Modifier.padding(bottom = 6.dp))
                val own = quotes?.own ?: words
                if (own.isNotBlank()) Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
                    var goesOn by remember { mutableStateOf(false) }
                    Text(if (who == null) own.trim() else "$who: ${own.trim()}", Modifier.weight(1f, fill = false), color = tint, style = Type.body, maxLines = if (whole) 24 else if (largeText) 6 else 3,
                        overflow = TextOverflow.Ellipsis, onTextLayout = { goesOn = it.hasVisualOverflow })
                    if (whole || goesOn) {
                        val turns = t(if (whole) R.string.queue_less else R.string.home_show_all)
                        AtFirstLine(Type.body, Modifier.clickable(remember { MutableInteractionSource() }, ripple(bounded = false, radius = 20.dp), role = Role.Button) { turn(!whole) }
                            .semantics { contentDescription = turns }.testTag("$tag-whole"), width = 20.dp) {
                            Glyph(if (whole) G.ChevronUp else G.ChevronDown, tint = ink.quiet, size = 16.dp.grown())
                        }
                    }
                }
            }
            if (menu != null) MenuPopup(shown, { shown = false }, rows = menu)
        }
        // Its height is one whatever stands in it, but for large words, which may take a second row.
        FlowRow(horizontalArrangement = Arrangement.End, itemVerticalAlignment = Alignment.CenterVertically) {
            under()
            if (menu != null && dots) Box {
                HeadControl(G.Ellipsis, opens, tag = more, enabled = !quiet) { if (meant()) open = true }
                MenuPopup(open, { open = false }, rows = menu)
            }
        }
    }
}

@Composable
private fun WaitState(words: String, tint: Color, tag: String, sign: @Composable () -> Unit = { if (tint != ink.danger) Glyph(G.Clock3, tint = tint, size = 14.dp.grown()) }) =
    Row(Modifier.heightIn(min = Measure.target).padding(vertical = 6.dp).testTag(tag), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        sign()
        NameText(words, color = tint, style = Type.second)
    }

/** What can be done at once about words that wait, by its name beside or under them. */
@Composable
internal fun WaitAction(words: String, tag: String, quiet: Boolean = false, enabled: Boolean = true, press: () -> Unit) =
    Box(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(enabled, role = Role.Button, onClick = press).testTag(tag)
        .padding(horizontal = ACTION, vertical = 6.dp), contentAlignment = Alignment.Center) {
        Text(words, color = if (!enabled) ink.quiet else if (quiet) ink.muted else Brand.word, style = Type.second.copy(fontWeight = FontWeight.SemiBold))
    }

/** As wide as it needs, and at most that [share] of the width there is. */
private fun Modifier.atMost(share: Float) = layout { what, room ->
    val own = what.measure(room.copy(minWidth = 0, maxWidth = (room.maxWidth * share).roundToInt()))
    layout(own.width, own.height) { own.place(0, 0) }
}

private fun Modifier.dashed(tint: Color) = drawBehind {
    val line = 1.5.dp.toPx()
    drawRoundRect(tint, Offset(line / 2, line / 2), Size(size.width - line, size.height - line), CornerRadius(CORNER.toPx() - line / 2),
        Stroke(line, pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))))
}

private val CORNER = 20.dp
/** What is between one that waits and what stands over it. */
internal val WAITS_APART = 16.dp
/** What is around one that is lifted. */
private val LIFTED = 6.dp
/** On both sides of what is pressed. */
private val ACTION = 10.dp
/** More files than these are counted. */
private const val FILES = 3
