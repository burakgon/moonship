package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.layout.positionInWindow
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.BodyAndFoot
import com.bgnresearch.moonship.kit.Voice
import com.bgnresearch.moonship.kit.scrolls
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.delay
import org.json.JSONObject

internal fun ChatItem.objects(name: String): List<JSONObject> =
    json.optJSONArray(name)?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()

/** A card that appears while someone types takes no press for 1.5 seconds (CONTRACT §4, rule 6), and none while an answer to it is
 * on its way. */
@Composable
private fun settled(room: ChatRoom, card: ChatItem, same: String = card.id): Boolean {
    var ready by remember(same) { mutableStateOf(room.draft.isBlank()) }
    LaunchedEffect(same) {
        if (!ready) {
            delay(1_500)
            ready = true
        }
    }
    return ready && card.id !in room.answering
}

@Composable
private fun CardFrame(tag: String, modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp))
        .background(ink.card).border(1.dp, ink.hairline, RoundedCornerShape(26.dp))
        .padding(start = 17.dp, end = 17.dp, top = 17.dp, bottom = 15.dp).testTag(tag), content = content)
}

/** What a card asks, at its head. TalkBack says it once as the card comes, and again for each next question in it; [asked] is what
 * tells one card from another that asks in the same words. */
@Composable
private fun CardTitle(text: String, asked: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        // Beside the first line, however many there are.
        Box(Modifier.heightIn(min = with(LocalDensity.current) { 22.sp.toDp() }), contentAlignment = Alignment.Center) { AskSign(size = 20.dp) }
        Text(text, Modifier.semantics { heading() }.tells(text, voice = remember(asked) { Voice() }), color = ink.text, fontSize = 17.sp, lineHeight = 22.sp,
            fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun CardButton(text: String, main: Boolean, enabled: Boolean, modifier: Modifier = Modifier,
    /** There is nothing to send yet. */
    idle: Boolean = false, onClick: () -> Unit) {
    // An agent's own answer can be long: its button grows, and shows all of it.
    Box(modifier.heightIn(min = 46.dp).clip(RoundedCornerShape(15.dp))
        .background(if (main) ink.text.copy(alpha = if (idle) .35f else 1f) else ink.text.copy(alpha = .10f))
        .clickable(enabled = enabled && !idle, role = Role.Button, onClick = onClick), contentAlignment = Alignment.Center) {
        Text(text, Modifier.padding(horizontal = 12.dp, vertical = 11.dp), color = (if (main) ink.base else ink.text).copy(alpha = if (enabled || idle) 1f else .45f),
            fontSize = 16.sp, lineHeight = 21.sp, fontWeight = if (main) FontWeight.SemiBold else FontWeight.Medium, textAlign = TextAlign.Center)
    }
}

/** A card's two answers side by side, equally high whatever each of them says. */
@Composable
private fun CardPair(content: @Composable RowScope.() -> Unit) {
    Row(Modifier.padding(top = 10.dp).fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp), content = content)
}

/** An approval stands above the composer: what is asked, the command or file
 * itself, the agent's own answers. What is written under it in the composer
 * goes along as "don't, do this instead". */
@Composable
internal fun AllowCard(room: ChatRoom, ask: ChatAsk.Allow, space: androidx.compose.ui.unit.Dp, modifier: Modifier) {
    val card = ask.item
    val ready = settled(room, card)
    val main = ask.main
    val no = ask.no
    // Nothing of what is asked is hidden: it wraps, never ends in an ellipsis, and shows its control and bidirectional
    // characters as what they are. Allowing waits until its end has been in view; a press first scrolls there.
    // Two ends: the command's, inside its own box, and the card's, under the reason.
    var codeSeen by remember(card.id) { mutableStateOf(!card.json.has("code")) }
    var cardSeen by remember(card.id) { mutableStateOf(false) }
    val codeEnd = remember(card.id) { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    val end = remember(card.id) { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    val scope = rememberCoroutineScope()
    DisposableEffect(card.id) {
        room.showAskEnd = { scope.launch { codeEnd.bringIntoView() } }
        onDispose { room.showAskEnd = null; room.hiddenLines = 0 }
    }
    // Past 64 KB the card comes cut: fetched whole before Allow counts. Past 4 MB even that is cut, and says so.
    val cut = card.json.optBoolean("cut") && room.fetched[card.id] != true
    LaunchedEffect(card.id, cut) { if (cut) room.whole(card.id) }
    fun allow(id: String) = when {
        !room.takesPress -> Unit
        cut -> room.whole(card.id)
        !codeSeen -> { scope.launch { codeEnd.bringIntoView() }; Unit }
        !cardSeen -> { scope.launch { end.bringIntoView() }; Unit }
        else -> room.answer(card, id, null)
    }
    // A no is one at once. Only words written for this card go with it: others stay in the field.
    fun refuse(id: String) { if (room.takesPress) room.answer(card, id, room.instead) }
    val foot = @Composable {
        Column(Modifier.fillMaxWidth()) {
            Refused(room, card)
            if (no != null || main != null) CardPair {
                if (no != null) CardButton(said(no.optString("name")), false, ready, Modifier.weight(1f).fillMaxHeight().testTag("deny-${card.id}")) {
                    refuse(no.optString("id"))
                }
                if (main != null) CardButton(said(main.optString("name")), true, ready, Modifier.weight(1f).fillMaxHeight().testTag("allow-main-${card.id}")) {
                    allow(main.optString("id"))
                }
            }
            for (choice in ask.others) Row(Modifier.padding(top = 10.dp)) {
                CardButton(visible(said(choice.optString("name")), breaks = false), false, ready, Modifier.weight(1f).testTag("standing-${choice.optString("id")}")) {
                    if (choice.optBoolean("no")) refuse(choice.optString("id")) else allow(choice.optString("id"))
                }
            }
            // Some of what is asked in the agent's own Terminal is only answered there.
            val there = main == null && no == null && ask.others.isEmpty()
            if (there || room.notTaken[card.id] != null) ToTerminal(room, card, main = there)
        }
    }
    CardFrame("allow-${card.id}", modifier) {
        BodyAndFoot(Modifier.weight(1f, fill = false).fillMaxWidth(), own = true, beside = true, foot = foot) {
            Box {
                Column(Modifier.fillMaxWidth().scrolls()) {
                    CardTitle(visible(said(card.title), breaks = false).ifEmpty { t(R.string.chat_allow_title) }, card.id)
                    card.json.optString("what").takeIf { it.isNotEmpty() }?.let {
                        Text(visible(said(it), breaks = false), Modifier.padding(top = 4.dp, start = 29.dp), color = ink.muted, fontSize = 14.sp)
                    }
                    // The box keeps to part of the room over the composer, so that what it says of its hidden lines stays near it.
                    // An edit's change as a diff (a new file all its lines), else the command or a tool's input as it is given.
                    val diff = card.json.optString("diff")
                    val code = card.json.optString("code")
                    if (diff.isNotEmpty() || code.isNotEmpty()) {
                        val added = ink.good
                        val removed = ink.danger
                        val quiet = ink.quiet
                        // A diff's lines are a file's lines: its breaks are plain; a command's show as ␊.
                        val text = remember(diff, code, added) { if (diff.isNotEmpty()) diffText(visible(diff, breaks = false), added, removed, quiet)
                            else androidx.compose.ui.text.AnnotatedString(given(card.json, code)) }
                        AskedCode(room, card, text, codeEnd, (space * .45f).coerceIn(64.dp, 260.dp)) { codeSeen = true }
                    }
                    if (card.json.optBoolean("cut") && room.fetched[card.id] == true) Text(t(R.string.chat_cut_whole), Modifier.padding(top = 8.dp),
                        color = ink.muted, fontSize = 13.5.sp)
                    card.json.optString("why").takeIf { it.isNotEmpty() }?.let {
                        Text(visible(saidLines(it), breaks = false), Modifier.padding(top = 10.dp), color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp)
                    }
                    card.json.optString("partial").takeIf { it.isNotEmpty() }?.let {
                        Text(said(it), Modifier.padding(top = 8.dp), color = ink.warning, fontSize = 14.sp, lineHeight = 19.sp)
                    }
                    // The end of what is asked: once it has been on the screen, Allow counts.
                    Box(Modifier.fillMaxWidth().height(1.dp).bringIntoViewRequester(end).onGloballyPositioned {
                        if (!cardSeen && it.boundsInWindow().height > 0f) cardSeen = true
                    })
                }
                // Over the end of what scrolls, taking no room of its own: what of the asked command is out of sight.
                if (room.codeBoxCut) HiddenLines(room, card, Modifier.align(Alignment.BottomCenter))
            }
        }
    }
}

/** Why an answer did not go, over the buttons it was given with. */
@Composable
private fun Refused(room: ChatRoom, card: ChatItem) {
    room.notTaken[card.id]?.let {
        Text(if (it == QuestionKeeper.LINGERS) t(R.string.chat_question_lingers) else said(it), Modifier.padding(top = 10.dp).testTag("refused-${card.id}"), color = ink.warning, fontSize = 14.sp, lineHeight = 19.sp)
    }
}

/** The way to where a card can be answered, if its agent asks in a Terminal of its own. */
@Composable
private fun ToTerminal(room: ChatRoom, card: ChatItem, main: Boolean) {
    val action = card.json.optJSONObject("action")?.takeIf { it.optString("id") == ChatRoom.TERMINAL } ?: return
    Row(Modifier.padding(top = 10.dp)) {
        CardButton(said(action.optString("name")), main, true, Modifier.weight(1f).testTag("ask-terminal-${card.id}")) { room.showTerminal() }
    }
}

/** The command or arguments asked about, whole: in a box that scrolls in itself past 12 lines, saying how many lines are
 * out of sight below. */
@Composable
private fun AskedCode(
    room: ChatRoom, card: ChatItem, text: androidx.compose.ui.text.AnnotatedString,
    end: androidx.compose.foundation.relocation.BringIntoViewRequester, most: androidx.compose.ui.unit.Dp, seen: () -> Unit,
) {
    var laid by remember { mutableStateOf<androidx.compose.ui.text.TextLayoutResult?>(null) }
    Box(Modifier.padding(top = 12.dp).onGloballyPositioned { box ->
        // Whether the card cuts the box itself: then the line goes over the end of what scrolls in it.
        room.codeBoxCut = box.boundsInWindow().bottom < box.positionInWindow().y + box.size.height - 1f
    }) {
    Column(Modifier.fillMaxWidth().heightIn(max = most).clip(RoundedCornerShape(13.dp))
        .background(ink.text.copy(alpha = .06f)).verticalScroll(rememberScrollState()).padding(horizontal = 13.dp, vertical = 11.dp)) {
        Text(text, Modifier.fillMaxWidth().testTag("allow-code-${card.id}").onGloballyPositioned { at ->
            // Lines of the command, not of the screen, that start below what is on the screen: through the box's own
            // scroll and the room's over the composer alike.
            val layout = laid ?: return@onGloballyPositioned
            val seenPart = at.boundsInWindow()
            val shown = if (seenPart.height <= 0f) 0
                else layout.getLineEnd(layout.getLineForVerticalPosition((seenPart.bottom - at.positionInWindow().y - 1f).coerceAtLeast(0f)))
            room.hiddenLines = text.indices.count { text[it] == '\n' && it + 1 >= shown && it + 1 < text.length } +
                (if (shown == 0) 1 else 0)
        }, color = ink.text, fontFamily = FontFamily.Monospace, fontSize = 14.sp, lineHeight = 20.sp, onTextLayout = { laid = it })
        Box(Modifier.fillMaxWidth().height(1.dp).bringIntoViewRequester(end).onGloballyPositioned {
            if (it.boundsInWindow().height > 0f) seen()
        })
    }
    if (!room.codeBoxCut) HiddenLines(room, card, Modifier.align(Alignment.BottomCenter))
    }
}

/** How many lines of the asked command are out of sight, where that is always in sight. */
@Composable
private fun HiddenLines(room: ChatRoom, card: ChatItem, modifier: Modifier) {
    val below = room.hiddenLines
    if (below <= 0) return
    Row(modifier.padding(bottom = 8.dp).clip(RoundedCornerShape(16.dp)).background(ink.card).border(1.dp, ink.hairline, RoundedCornerShape(16.dp))
        .clickable(role = Role.Button) { room.showAskEnd?.invoke() }.padding(horizontal = 13.dp, vertical = 7.dp)
        .testTag("allow-more-${card.id}"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(pluralStringResource(R.plurals.chat_more_lines, below, below), color = ink.text, fontSize = 13.5.sp)
        Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp)
    }
}

/** A diff with its added lines green, removed red and its hunks quiet. */
internal fun diffText(diff: String, added: Color, removed: Color, quiet: Color) = androidx.compose.ui.text.buildAnnotatedString {
    for ((index, line) in diff.split('\n').withIndex()) {
        if (index > 0) append('\n')
        val color = when {
            line.startsWith("@@") || line.startsWith("+++") || line.startsWith("---") -> quiet
            line.startsWith("+") -> added
            line.startsWith("-") -> removed
            else -> null
        }
        if (color == null) append(line) else { pushStyle(androidx.compose.ui.text.SpanStyle(color = color)); append(line); pop() }
    }
}

/** What an approval is for, as it is: its own line breaks as ␊. Those of a tool's input as JSON are its layout, and
 * those of one read from the agent's screen (`"drawn":true`) are the screen's: neither is part of what is given. */
internal fun given(card: org.json.JSONObject, code: String): String =
    visible(code, breaks = !card.optBoolean("drawn") && !code.trimStart().let { it.startsWith("{") || it.startsWith("[") })

/** What a program will be given, as it is: line breaks as ␊ (and a break), other control characters as their pictures,
 * bidirectional and invisible marks as ‹U+202E›. [breaks] false keeps a line break as a plain break. */
internal fun visible(text: String, breaks: Boolean): String = buildString {
    for (c in text) when {
        c == '\n' -> append(if (breaks) "␊\n" else "\n")
        c == '\r' -> append('␍')
        c.code < 0x20 -> append((0x2400 + c.code).toChar())
        c.code == 0x7f -> append('␡')
        c.code in 0x80..0x9f || c in "\u061c\u200b\u200c\u200d\u200e\u200f\u2060\ufeff" || c.code in 0x202a..0x202e || c.code in 0x2066..0x2069 ->
            append("‹U+%04X›".format(c.code))
        else -> append(c)
    }
}

/** What a question card asks now: of several, the one it stands at. */
internal fun ChatRoom.questionTitle(card: ChatItem): String {
    val questions = card.objects("questions")
    return questions.getOrNull(questionDraft(card.id).at.coerceIn(0, maxOf(questions.lastIndex, 0)))?.optString("title").orEmpty().ifEmpty { card.title }
}

/** A question takes the composer's place: one question at a time, "1 of 2";
 * choices, "Something else…", Skip and Answer. */
@Composable
internal fun QuestionCard(room: ChatRoom, card: ChatItem, modifier: Modifier) {
    // 0.31: the same question, shown again under a new id or after a moment, takes keys at once and keeps all that was chosen
    // and written: it is kept with the conversation (ChatRoom.answers), by what it asks, not here by its id.
    val print = remember(card.json) { questionPrint(card.json) } ?: card.id
    val ready = settled(room, card, print)
    val questions = card.objects("questions")
    if (questions.isEmpty()) return
    val draft = room.questionDraft(card.id)
    fun change(next: QuestionDraft) = room.questionChanged(card.id, next)
    val at = draft.at.coerceIn(0, questions.lastIndex)
    val chosen = draft.chosen
    val own = draft.own
    val writing = draft.writing
    val question = questions[at]
    val id = question.optString("id")
    val many = question.optBoolean("many")
    val picked = chosen[id].orEmpty()
    fun finish(skip: Boolean) {
        if (!room.takesPress) return
        val now = room.questionDraft(card.id)
        val kept = if (skip) now.chosen - id else now.chosen
        if (at < questions.lastIndex) {
            change(now.copy(at = at + 1, chosen = kept, writing = false))
            return
        }
        if (skip) change(now.copy(chosen = kept))
        val answers = questions.associate { q ->
            val qid = q.optString("id")
            qid to (kept[qid].orEmpty() + listOfNotNull(now.own[qid]?.trim()?.ifEmpty { null }))
        }
        room.answer(card, answers)
    }
    // The next question shows from its title, where the foot had scrolled to the buttons.
    val top = remember(card.id) { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    LaunchedEffect(at) { if (at > 0) top.bringIntoView() }
    val head = @Composable {
        Row(Modifier.fillMaxWidth().bringIntoViewRequester(top), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.weight(1f).alignByBaseline()) { CardTitle(question.optString("title").ifEmpty { card.title }, print) }
            place(card, at)?.let { (number, count) ->
                Text(t(R.string.chat_plan_of, number, count), Modifier.alignByBaseline().testTag("question-place"), color = ink.muted, fontSize = 13.5.sp)
            }
        }
    }
    val foot = @Composable {
        Column(Modifier.fillMaxWidth()) {
            Refused(room, card)
            CardPair {
                // With nothing to go on to, passing it over stops the agent.
                val stops = card.json.optString("skip") == "stop"
                CardButton(t(if (stops) R.string.chat_stop else R.string.chat_skip), false, ready, Modifier.weight(1f).fillMaxHeight().testTag("question-skip")) { finish(skip = true) }
                val can = picked.isNotEmpty() || !own[id].isNullOrBlank()
                CardButton(t(if (at < questions.lastIndex) R.string.chat_next else R.string.chat_answer), true, ready,
                    Modifier.weight(1f).fillMaxHeight().testTag("question-answer"), idle = !can) { finish(skip = false) }
            }
            ToTerminal(room, card, main = false)
        }
    }
    CardFrame("question-${card.id}", modifier) {
        val choicesScroll = remember(card.id, at) { androidx.compose.foundation.ScrollState(0) }
        BodyAndFoot(Modifier.weight(1f, fill = false).fillMaxWidth(), own = true, beside = true, head = head, foot = foot) {
            Column(Modifier.fillMaxWidth().scrolls(choicesScroll).padding(top = 10.dp)) {
                val choices = question.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
                for ((index, choice) in choices.withIndex()) {
                    val cid = choice.optString("id")
                    val on = cid in picked
                    Option(index + 1, choice.optString("name"), choice.optString("about").ifEmpty { null }, on, many, "choice-$cid") {
                        if (!room.takesPress) return@Option
                        // From what is chosen now: two presses within one frame both count.
                        val d = room.questionDraft(card.id)
                        val now = d.chosen[id].orEmpty()
                        val next = d.chosen + (id to if (many) (if (cid in now) now - cid else now + cid) else listOf(cid))
                        change(if (many) d.copy(chosen = next) else d.copy(chosen = next, own = d.own - id, writing = false))
                    }
                }
                if (question.optBoolean("own")) {
                    val words = own[id].orEmpty()
                    val on = writing || words.isNotEmpty()
                    val focus = remember(card.id, at) { androidx.compose.ui.focus.FocusRequester() }
                    LaunchedEffect(writing, at) { if (writing) focus.requestFocus() }
                    val write = {
                        if (writing) focus.requestFocus()
                        val d = room.questionDraft(card.id)
                        change(d.copy(writing = true, chosen = if (many) d.chosen else d.chosen - id))
                        Unit
                    }
                    Option(choices.size + 1, t(R.string.chat_something_else), null, on, many, "choice-own", if (!on) null else ({
                        BasicTextField(words, { typed -> val d = room.questionDraft(card.id); change(d.copy(own = d.own + (id to typed))) }, Modifier.fillMaxWidth().focusRequester(focus).testTag("own-words"),
                            textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 21.sp), cursorBrush = SolidColor(ink.tint),
                            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                                capitalization = androidx.compose.ui.text.input.KeyboardCapitalization.Sentences,
                                imeAction = androidx.compose.ui.text.input.ImeAction.Done)) { inner ->
                            Box { if (words.isEmpty()) Text(t(R.string.chat_something_else), color = ink.quiet, fontSize = 16.sp, lineHeight = 21.sp); inner() }
                        }
                    }), write)
                }
            }
        }
    }
}

@Composable
private fun Option(number: Int, name: String, about: String?, on: Boolean, many: Boolean, tag: String,
    /** One's own words stand where the name of a choice does. */
    field: (@Composable () -> Unit)? = null, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 0.dp).clip(RoundedCornerShape(15.dp))
        .background(if (on) ink.text.copy(alpha = .08f) else Color.Transparent)
        // TalkBack says a box as ticked or not, a round one as chosen or not.
        .then(if (many) Modifier.toggleable(on, role = Role.Checkbox) { choose() } else Modifier.selectable(on, role = Role.RadioButton, onClick = choose))
        .padding(horizontal = 12.dp, vertical = 11.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.padding(top = 0.dp).size(22.dp).clip(if (many) RoundedCornerShape(6.dp) else CircleShape)
            .then(if (on) Modifier.background(ink.text) else Modifier.border(1.5.dp, ink.quiet, if (many) RoundedCornerShape(6.dp) else CircleShape)),
            contentAlignment = Alignment.Center) {
            if (on && many) Glyph(G.Check, tint = ink.base, size = 14.dp)
            else if (on) Box(Modifier.size(8.dp).clip(CircleShape).background(ink.base))
        }
        Column(Modifier.weight(1f)) {
            if (field != null) field() else Text(name, color = ink.text, fontSize = 16.sp, lineHeight = 21.sp)
            if (about != null) Text(about, color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        }
        Text("$number", color = ink.quiet, fontSize = 13.sp)
    }
}

/** What keeps the agent from going on, where none of its own notes says so with a way on. */
internal enum class Hindrance { SignIn, Limit }

internal val ChatRoom.blocked: Hindrance?
    get() {
        val chat = state ?: return null
        fun noted(action: String) = items.any { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == action }
        val limit = chat.limitUntil
        return when {
            chat.signin && !noted("signin") -> Hindrance.SignIn
            // Where the chat tells of its plan's stop, that says it, with what can be done.
            limit != null && limit > System.currentTimeMillis() && chat.planStop == null && "go-on" !in chat.can && "fork" !in chat.can &&
                !noted("continue-at-reset") -> Hindrance.Limit
            else -> null
        }
    }

/** The agent can't go on: its limit, or it is not signed in. */
@Composable
internal fun Blocked(room: ChatRoom) {
    val chat = room.state ?: return
    when (room.blocked) {
        // Signing in happens in the agent's own program: the chat goes on as a Terminal for it.
        Hindrance.SignIn -> Line(t(R.string.chat_signin, room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)), t(R.string.chat_signin_action), "chat-signin") {
            room.showTerminal()
        }
        Hindrance.Limit -> Line(t(R.string.chat_limit, said(chat.limitName ?: ""), timeOfDay(chat.limitUntil ?: 0)), null, "chat-limit") {}
        null -> Unit
    }
}

@Composable
private fun Line(words: String, action: String?, tag: String, act: () -> Unit) {
    Row(Modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp))
        .background(ink.warning.copy(alpha = .10f)).padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically) {
        Text(words, Modifier.weight(1f).padding(vertical = 6.dp), color = ink.text, fontSize = 14.5.sp, lineHeight = 20.sp)
        if (action != null) Box(Modifier.clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button, onClick = act)
            .padding(horizontal = 10.dp, vertical = 8.dp).testTag("$tag-action")) {
            Text(action, color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}
