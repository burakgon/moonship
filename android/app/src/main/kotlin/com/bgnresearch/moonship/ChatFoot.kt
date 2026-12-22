package com.bgnresearch.moonship

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem

/** What stands under the conversation: the plan of the running turn and the composer. */
@Composable
internal fun ChatFoot(state: WorkspaceState, session: Session, room: ChatRoom, tall: androidx.compose.ui.unit.Dp) {
    // What the agent asks, by its kind: a question takes the composer's place, an approval stands over it.
    val ask: ChatAsk.Allow? = when (val asked = room.asked) {
        is ChatAsk.Question -> return QuestionFoot(room, asked.item, tall)
        is ChatAsk.Allow -> asked
        null -> null
    }
    // On a short screen (a phone on its side) what stands over the composer scrolls in its own room,
    // and the conversation keeps the rest.
    val most = tall * .6f
    val crowded = crowdedWhileWriting()
    // Each card is met at its beginning, wherever the one before it was scrolled to.
    val scroll = remember(ask?.item?.id) { ScrollState(0) }
    Box(Modifier.heightIn(max = most)) {
        Column(Modifier.verticalScroll(scroll)) {
            if (!crowded) {
                WorkStrip(room)
                GoingOn(room)
                Blocked(room)
            }
            if (ask != null) key(ask.item.id) { AllowCard(room, ask, most) }
        }
        // Over the foot of the room, taking no room of its own: what of the asked command is out of sight.
        if (ask != null && room.codeBoxCut) HiddenLines(room, ask.item, Modifier.align(Alignment.BottomCenter))
    }
    if (room.writes) ChatComposer(state, session, room) else if (room.state?.working == true) StopAlone(room)
}

/** The conversation waits for the question, and it stands in the composer's place: it has most of the room, and nearly all
 * while one's own words are written. Its title and its buttons stay in sight, its choices scroll between them; where that
 * leaves them no room (a phone on its side) it scrolls whole. */
@Composable
private fun QuestionFoot(room: ChatRoom, card: ChatItem, tall: androidx.compose.ui.unit.Dp) {
    val writing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val most = tall * if (writing) .95f else .75f
    val whole = most < 280.dp
    Column(Modifier.heightIn(max = most).then(if (whole) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        WorkStrip(room)
        Blocked(room)
        QuestionCard(room, card, whole)
    }
}

/** The foot of a conversation that takes no words here: what can be done is to stop it. */
@Composable
private fun StopAlone(room: ChatRoom) {
    val label = t(R.string.chat_stop)
    Box(Modifier.fillMaxWidth().padding(end = 18.dp, bottom = 16.dp), contentAlignment = Alignment.CenterEnd) {
        Box(Modifier.size(38.dp).clip(CircleShape).background(ink.text).clickable(role = Role.Button) { room.stop() }
            .semantics { contentDescription = label }.testTag("chat-stop"), contentAlignment = Alignment.Center) {
            Box(Modifier.size(13.dp).clip(RoundedCornerShape(3.5.dp)).background(ink.base))
        }
    }
}

/** One strip over the field (0.29, the window's own): at its left what goes on by itself, "1 agent · 2 shells", the time of
 * the oldest and "Asks you" where one of them waits for an answer; at its right the plan's step on now and "2 of 4". Each
 * opens a list. In a narrow column the two stand one over the other; with neither there is no strip. */
@Composable
internal fun WorkStrip(room: ChatRoom) {
    val going = room.background()
    val plan = room.plan()?.takeIf { planSteps(it).isNotEmpty() }
    if (going.isEmpty() && plan == null) return
    var list by remember(room) { mutableStateOf(false) }
    var steps by remember(room) { mutableStateOf(false) }
    val density = LocalDensity.current
    val typing = WindowInsets.ime.getBottom(density) > 0
    val measurer = rememberTextMeasurer()
    val (words, asks) = goingWords(room, going)
    val count = plan?.let { planCount(it) }
    val asking = t(R.string.strip_asks)
    BoxWithConstraints(Modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth()) {
        // Side by side where each half keeps its words whole; in a narrower column (a folding phone's cover, 443 dp) one over
        // the other. While one types there, each says less, "1 agent · 1 shell" and "2 of 4", and the two stand in one row
        // where that fits.
        val narrow = maxWidth < 480.dp
        val short = narrow && typing && going.isNotEmpty() && plan != null && with(density) {
            fun wide(text: String, size: Float, strong: Boolean = false) = measurer.measure(text,
                TextStyle(fontSize = size.sp, fontWeight = if (strong) FontWeight.Medium else null), maxLines = 1).size.width.toDp()
            // Each half: its padding, its sign, its words and gaps, the arrow.
            val left = 28.dp + 15.dp + 8.dp + wide(words, 14.5f) + (if (asks) 8.dp + wide(asking, 13f, true) else 0.dp) + 8.dp + 14.dp
            val right = 28.dp + 15.dp + 8.dp + wide(count ?: "", 14.5f) + 8.dp + 14.dp
            left + right + 1.dp <= maxWidth
        }
        val shape = RoundedCornerShape(14.dp)
        val ground = ink.text.copy(alpha = .06f)
        if (!short && (narrow || going.isEmpty() || plan == null)) Column(Modifier.fillMaxWidth().clip(shape).background(ground)) {
            if (going.isNotEmpty()) GoingHalf(room, going, Modifier.fillMaxWidth()) { list = true }
            if (going.isNotEmpty() && plan != null) HorizontalDivider(color = ink.hairline)
            if (plan != null) PlanHalf(plan, Modifier.fillMaxWidth()) { steps = true }
        } else if (plan != null) Row(Modifier.fillMaxWidth().clip(shape).background(ground), verticalAlignment = Alignment.CenterVertically) {
            GoingHalf(room, going, Modifier.weight(1f), short) { list = true }
            Box(Modifier.width(1.dp).height(24.dp).background(ink.hairline))
            PlanHalf(plan, if (short) Modifier else Modifier.weight(1f), short) { steps = true }
        }
    }
    if (list) GoingSheet(room) { list = false }
    if (steps && plan != null) PlanSheet(plan) { steps = false }
}

/** "1 agent · 2 shells", and whether a question of one of them waits. */
@Composable
private fun goingWords(room: ChatRoom, going: List<ChatItem>): Pair<String, Boolean> {
    val agents = going.count { it.json.optString("verb") == "agent" }
    val shells = going.size - agents
    val words = listOfNotNull(
        agents.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.strip_agents, it, it) },
        shells.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.strip_shells, it, it) },
    ).joinToString(", ")
    val ids = going.mapTo(HashSet()) { it.id }
    return words to room.items.any { it.kind == "ask" && it.state == "open" && (it.within in ids || it.json.optString("step") in ids) }
}

/** "2 of 4", or "All done" once every step is. */
@Composable
private fun planCount(plan: ChatItem): String {
    val steps = planSteps(plan)
    val done = steps.count { it.optString("state") == "done" }
    if (done == steps.size) return t(R.string.strip_all_done)
    val now = steps.indexOfFirst { it.optString("state") == "doing" }.takeIf { it >= 0 }
        ?: steps.indexOfFirst { it.optString("state") == "next" }.coerceAtLeast(0)
    return t(R.string.chat_plan_of, now + 1, steps.size)
}

/** What goes on by itself; [short] while one types in a narrow column: without the time of the oldest. */
@Composable
private fun GoingHalf(room: ChatRoom, going: List<ChatItem>, modifier: Modifier, short: Boolean = false, open: () -> Unit) {
    val (words, asks) = goingWords(room, going)
    val oldest = going.minByOrNull { it.json.optLong("began", Long.MAX_VALUE) } ?: going.first()
    val time = since(room, oldest)?.takeIf { it >= 1_000 && !short }?.let { duration(it) }
    Row(modifier.heightIn(min = 44.dp).clickable(role = Role.Button, onClick = open).padding(horizontal = 14.dp).testTag("chat-going"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        WorkSign(size = 15.dp)
        // The words take what the time and "Asks you" leave, and give way only to them: the arrow keeps the end.
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(words, Modifier.weight(1f, fill = false), color = ink.text, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (time != null) Text(time, color = ink.quiet, fontSize = 13.sp, maxLines = 1)
            if (asks) Text(t(R.string.strip_asks), color = ink.warning, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
        Glyph(G.ChevronUp, tint = ink.quiet, size = 14.dp)
    }
}

/** The plan's step on now and "2 of 4"; [short] while one types in a narrow column: "2 of 4" alone. */
@Composable
private fun PlanHalf(plan: ChatItem, modifier: Modifier, short: Boolean = false, open: () -> Unit) {
    val steps = planSteps(plan)
    val done = steps.count { it.optString("state") == "done" }
    val all = done == steps.size
    val now = steps.indexOfFirst { it.optString("state") == "doing" }.takeIf { it >= 0 }
        ?: steps.indexOfFirst { it.optString("state") == "next" }.coerceAtLeast(0)
    Row(modifier.heightIn(min = 44.dp).clickable(role = Role.Button, onClick = open).padding(horizontal = 14.dp).testTag("chat-plan"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (all) Glyph(G.CircleCheck, tint = ink.good, size = 15.dp) else WorkSign(size = 15.dp)
        if (short) Text(planCount(plan), color = ink.text, fontSize = 14.5.sp, maxLines = 1)
        else {
            // "Step 2 of 3 · Fold the field under the keys" (0.31): where it is first, then what.
            Text(if (all) t(R.string.strip_all_done) else t(R.string.chat_plan_step, now + 1, steps.size) + " · " + said(steps[now].optString("text")),
                Modifier.weight(1f), color = ink.text, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Glyph(G.ChevronUp, tint = ink.quiet, size = 14.dp)
    }
}
