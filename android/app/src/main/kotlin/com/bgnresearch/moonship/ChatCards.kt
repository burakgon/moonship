package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.background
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import kotlinx.coroutines.delay
import org.json.JSONObject

private fun ChatItem.objects(name: String): List<JSONObject> =
    json.optJSONArray(name)?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()

/** A card that appears while someone types takes no press for 1.5 seconds (CONTRACT §4, rule 6). */
@Composable
private fun settled(card: ChatItem, typing: Boolean): Boolean {
    var ready by remember(card.id) { mutableStateOf(!typing) }
    LaunchedEffect(card.id) {
        if (!ready) {
            delay(1_500)
            ready = true
        }
    }
    return ready
}

@Composable
private fun CardFrame(tag: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp))
        .background(ink.card).border(1.dp, ink.hairline, RoundedCornerShape(26.dp))
        .padding(start = 17.dp, end = 17.dp, top = 17.dp, bottom = 15.dp).testTag(tag)
        .semantics { liveRegion = LiveRegionMode.Polite }, content = content)
}

@Composable
private fun CardTitle(text: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        AskSign(size = 20.dp)
        Text(text, Modifier.semantics { heading() }, color = ink.text, fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun CardButton(text: String, main: Boolean, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(modifier.height(46.dp).clip(RoundedCornerShape(15.dp))
        .background(if (main) ink.text else ink.text.copy(alpha = .10f))
        .clickable(enabled = enabled, role = Role.Button, onClick = onClick), contentAlignment = Alignment.Center) {
        Text(text, Modifier.padding(horizontal = 10.dp), color = (if (main) ink.base else ink.text).copy(alpha = if (enabled) 1f else .45f),
            fontSize = 16.sp, fontWeight = if (main) FontWeight.SemiBold else FontWeight.Medium, maxLines = 1)
    }
}

/** An approval stands above the composer: what is asked, the command or file
 * itself, the agent's own answers. What is written in the composer goes
 * along as "don't, do this instead". */
@Composable
internal fun AllowCard(room: ChatRoom, card: ChatItem) {
    val ready = settled(card, room.draft.isNotBlank())
    val choices = card.objects("choices")
    val main = choices.firstOrNull { it.optBoolean("main") } ?: choices.firstOrNull { !it.optBoolean("no") && !it.optBoolean("standing") }
    val no = choices.firstOrNull { it.optBoolean("no") }
    val standing = choices.filter { it.optBoolean("standing") }
    CardFrame("allow-${card.id}") {
        CardTitle(card.title.ifEmpty { t(R.string.chat_allow_title) })
        card.json.optString("what").takeIf { it.isNotEmpty() }?.let { Text(it, Modifier.padding(top = 4.dp, start = 29.dp), color = ink.muted, fontSize = 14.sp) }
        card.json.optString("code").takeIf { it.isNotEmpty() }?.let { code ->
            Text(code, Modifier.padding(top = 12.dp).fillMaxWidth().heightIn(max = 160.dp).clip(RoundedCornerShape(13.dp))
                .background(ink.text.copy(alpha = .06f)).verticalScroll(rememberScrollState()).padding(horizontal = 13.dp, vertical = 11.dp),
                color = ink.text, fontFamily = FontFamily.Monospace, fontSize = 14.sp, lineHeight = 20.sp)
        }
        card.json.optString("why").takeIf { it.isNotEmpty() }?.let { Text(it, Modifier.padding(top = 10.dp), color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp) }
        room.answerProblem[card.id]?.let { Text(it, Modifier.padding(top = 10.dp), color = ink.warning, fontSize = 14.sp) }
        Row(Modifier.padding(top = 10.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (no != null) CardButton(no.optString("name"), false, ready, Modifier.weight(1f).testTag("deny-${card.id}")) {
                room.answer(card, no.optString("id"), room.draft.trim().ifEmpty { null })
            }
            if (main != null) CardButton(main.optString("name"), true, ready, Modifier.weight(1f).testTag("allow-main-${card.id}")) {
                room.answer(card, main.optString("id"), null)
            }
        }
        for (choice in standing) Row(Modifier.padding(top = 10.dp)) {
            CardButton(choice.optString("name"), false, ready, Modifier.weight(1f).testTag("standing-${choice.optString("id")}")) {
                room.answer(card, choice.optString("id"), null)
            }
        }
    }
}

/** A question takes the composer's place: one question at a time, "1 of 2";
 * choices, "Something else…", Skip and Answer. */
@Composable
internal fun QuestionCard(room: ChatRoom, card: ChatItem) {
    val ready = settled(card, room.draft.isNotBlank())
    val questions = card.objects("questions")
    if (questions.isEmpty()) return
    var at by remember(card.id) { mutableIntStateOf(0) }
    val chosen = remember(card.id) { mutableStateMapOf<String, List<String>>() }
    val own = remember(card.id) { mutableStateMapOf<String, String>() }
    var writing by remember(card.id) { mutableStateOf(false) }
    val question = questions[at.coerceIn(0, questions.lastIndex)]
    val id = question.optString("id")
    val many = question.optBoolean("many")
    val picked = chosen[id].orEmpty()
    fun finish(skip: Boolean) {
        if (skip) chosen.remove(id)
        if (at < questions.lastIndex) {
            at++
            writing = false
            return
        }
        val answers = questions.associate { q ->
            val qid = q.optString("id")
            qid to (chosen[qid].orEmpty() + listOfNotNull(own[qid]?.trim()?.ifEmpty { null }))
        }
        room.answer(card, answers)
    }
    // The next question shows from its title, where the foot had scrolled to the buttons.
    val top = remember(card.id) { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    LaunchedEffect(at) { if (at > 0) top.bringIntoView() }
    CardFrame("question-${card.id}") {
        Row(Modifier.bringIntoViewRequester(top), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { CardTitle(question.optString("title").ifEmpty { card.title }) }
            if (questions.size > 1) Text(t(R.string.chat_plan_of, at + 1, questions.size), color = ink.quiet, fontSize = 13.5.sp)
        }
        room.answerProblem[card.id]?.let { Text(it, Modifier.padding(top = 8.dp), color = ink.warning, fontSize = 14.sp) }
        // The foot scrolls as a whole where the card is taller than its room.
        Column(Modifier.padding(top = 10.dp)) {
            val choices = question.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
            for ((index, choice) in choices.withIndex()) {
                val cid = choice.optString("id")
                val on = cid in picked
                Option(index + 1, choice.optString("name"), choice.optString("about").ifEmpty { null }, on, many, "choice-$cid") {
                    // From what is chosen now: two presses within one frame both count.
                    val now = chosen[id].orEmpty()
                    chosen[id] = if (many) (if (cid in now) now - cid else now + cid) else listOf(cid)
                    if (!many) { own.remove(id); writing = false }
                }
            }
            if (question.optBoolean("own")) {
                val words = own[id].orEmpty()
                val on = writing || words.isNotEmpty()
                Option(choices.size + 1, if (on) null else t(R.string.chat_something_else), null, on, many, "choice-own") {
                    writing = true
                    if (!many) chosen.remove(id)
                }
                if (on) BasicTextField(words, { own[id] = it }, Modifier.fillMaxWidth().padding(start = 46.dp, end = 8.dp, bottom = 8.dp).testTag("own-words"),
                    textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 21.sp), cursorBrush = SolidColor(ink.tint)) { inner ->
                    Box { if (words.isEmpty()) Text(t(R.string.chat_something_else), color = ink.quiet, fontSize = 16.sp); inner() }
                }
            }
        }
        Row(Modifier.padding(top = 10.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            CardButton(t(R.string.chat_skip), false, ready, Modifier.weight(1f).testTag("question-skip")) { finish(skip = true) }
            val can = picked.isNotEmpty() || !own[id].isNullOrBlank()
            CardButton(t(if (at < questions.lastIndex) R.string.chat_next else R.string.chat_answer), true, ready && can,
                Modifier.weight(1f).testTag("question-answer")) { finish(skip = false) }
        }
    }
}

@Composable
private fun Option(number: Int, name: String?, about: String?, on: Boolean, many: Boolean, tag: String, choose: () -> Unit) {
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
            Text(name ?: "", color = if (name == null) ink.quiet else ink.text, fontSize = 16.sp, lineHeight = 21.sp)
            if (about != null) Text(about, color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        }
        Text("$number", color = ink.quiet, fontSize = 13.sp)
    }
}

/** The agent can't go on: its limit, or it is not signed in. */
@Composable
internal fun Blocked(room: ChatRoom) {
    val chat = room.state ?: return
    val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    val limit = chat.limitUntil
    when {
        // Signing in happens in the agent's own program: the chat goes on as a Terminal for it.
        chat.signin && room.items.none { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "signin" } ->
            Line(t(R.string.chat_signin, name), t(R.string.chat_signin_action), "chat-signin") { room.changeForm("terminal") }
        // The agent's own note says it, with its action, where there is one.
        limit != null && limit > System.currentTimeMillis() &&
            room.items.none { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "continue-at-reset" } -> {
            val time = java.text.DateFormat.getTimeInstance(java.text.DateFormat.SHORT).format(java.util.Date(limit))
            Line(t(R.string.chat_limit, chat.limitName ?: "", time), null, "chat-limit") {}
        }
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

/** Going on as a Terminal, or back, stops what runs: said first, asked once. */
@Composable
internal fun FormQuestion(room: ChatRoom, form: String) {
    val doing = room.state?.doing
    val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    androidx.compose.material3.AlertDialog(
        onDismissRequest = { room.formQuestion = null },
        containerColor = ink.card,
        title = { Text(t(if (form == "terminal") R.string.chat_as_terminal_title else R.string.chat_as_chat_title)) },
        text = {
            Text(room.formProblem ?: if (doing != null) t(R.string.chat_form_stops_doing, name, doing) else t(R.string.chat_form_stops, name),
                color = if (room.formProblem != null) ink.danger else ink.muted)
        },
        confirmButton = {
            androidx.compose.material3.TextButton({ room.form(form) }, Modifier.testTag("form-confirm"), enabled = !room.formStopping) {
                Text(t(if (form == "terminal") R.string.chat_as_terminal else R.string.chat_as_chat), color = ink.danger)
            }
        },
        dismissButton = { androidx.compose.material3.TextButton({ room.formQuestion = null }) { Text(t(R.string.cancel), color = ink.text) } },
    )
}
