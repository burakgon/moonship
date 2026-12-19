package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import kotlinx.coroutines.delay

/** What goes on by itself in a chat (0.29): sub-agents, and commands that run in the background, not yet ended. */
internal fun ChatRoom.background(): List<ChatItem> = items.filter { item ->
    item.kind == "step" && item.state == "doing" && item.within == null &&
        (item.json.optBoolean("background") || item.json.optString("verb") == "agent")
}

/** The plan of the last turn: while it runs, and after it with "All done". */
internal fun ChatRoom.plan(): ChatItem? {
    val last = items.lastOrNull { it.kind == "turn" }?.id ?: return null
    return items.lastOrNull { it.kind == "plan" && it.turn == last }
}

internal fun planSteps(plan: ChatItem) = plan.json.optJSONArray("steps")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()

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

/** Milliseconds since [began] (by the computer's clock, as `began` is told), else since this phone first saw it run. */
@Composable
private fun since(room: ChatRoom, item: ChatItem): Long? {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(item.id) { while (true) { delay(1_000); now = System.currentTimeMillis() } }
    val began = item.json.optLong("began", 0)
    return if (began > 0) (now - began).coerceAtLeast(0) else room.running(item.id)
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

/** Every step of the plan, ticked, turning or still to come. */
@Composable
internal fun PlanSheet(plan: ChatItem, dismiss: () -> Unit) {
    val steps = planSteps(plan)
    val done = steps.count { it.optString("state") == "done" }
    Sheet(t(R.string.todos_title, done, steps.size), dismiss) { PlanList(steps) }
}

@Composable
internal fun PlanList(steps: List<org.json.JSONObject>) {
    Column(Modifier.testTag("plan-list")) {
        for (step in steps) Row(Modifier.fillMaxWidth().heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically) {
            when (step.optString("state")) {
                "doing" -> WorkSign(size = 16.dp)
                "done" -> Glyph(G.CircleCheck, tint = ink.good, size = 16.dp)
                else -> Glyph(G.Circle, tint = ink.quiet, size = 16.dp)
            }
            Spacer(Modifier.width(12.dp))
            Text(said(step.optString("text")), color = if (step.optString("state") == "done") ink.muted else ink.text, fontSize = 15.sp,
                lineHeight = 21.sp)
        }
    }
}

/** What goes on by itself, each with its time and Stop where it stops alone; Stop All under two or more. A row opens that
 * step in the conversation, also where only messages show. */
@Composable
private fun GoingSheet(room: ChatRoom, dismiss: () -> Unit) {
    val going = room.background()
    LaunchedEffect(going.isEmpty()) { if (going.isEmpty()) dismiss() }
    Sheet(t(R.string.strip_title), dismiss) {
        Column(Modifier.testTag("going-list")) {
            for (item in going) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
                .clickable(role = Role.Button) {
                    room.opened[stripKey(item.id)] = true
                    room.opened[item.id] = true
                    room.goTo = "s" + item.id
                    dismiss()
                }.testTag("going-${item.id}"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (item.json.optString("verb") == "agent") Glyph(G.Bot, tint = ink.quiet, size = 16.dp) else Sign(S.Prompt, tint = ink.quiet, size = 16.dp)
                Column(Modifier.weight(1f)) {
                    Text(said(item.title.ifEmpty { item.json.optString("verb") }), color = ink.text, fontSize = 15.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis)
                    Text(item.json.optString("short").ifEmpty { item.json.optString("what") }, color = ink.muted, fontSize = 13.sp,
                        fontFamily = FontFamily.Monospace, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                since(room, item)?.takeIf { it >= 1_000 }?.let { Text(duration(it), color = ink.quiet, fontSize = 13.sp) }
                if (item.json.optBoolean("stop")) StepStop(room, item)
            }
            val stoppable = going.filter { it.json.optBoolean("stop") }
            if (stoppable.size >= 2) Action(t(R.string.strip_stop_all), Modifier.padding(top = 8.dp).fillMaxWidth().testTag("going-stop-all"),
                secondary = true) { for (item in stoppable) room.act(item, "stop") }
        }
    }
}

/** Stop beside a step that goes on by itself and can be stopped alone: the conversation goes on. */
@Composable
internal fun StepStop(room: ChatRoom, item: ChatItem) {
    val label = t(R.string.step_stop)
    Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { room.act(item, "stop") }
        .semantics { contentDescription = label }.padding(horizontal = 10.dp).testTag("step-stop-${item.id}"), contentAlignment = Alignment.Center) {
        Text(label, color = ink.danger, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

/** A command that runs: its last five lines, live, in a box under it. */
@Composable
internal fun LiveLines(item: ChatItem) {
    val lines = remember(item.out) { item.out.trimEnd('\n').lines().takeLast(5) }
    if (lines.all { it.isBlank() }) return
    Column(Modifier.padding(start = 28.dp, top = 2.dp, bottom = 6.dp).fillMaxWidth().clip(RoundedCornerShape(10.dp))
        .background(ink.text.copy(alpha = .05f)).padding(horizontal = 11.dp, vertical = 8.dp).testTag("live-${item.id}")) {
        for (line in lines) Text(line.ifEmpty { " " }, color = ink.muted, fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, lineHeight = 18.sp,
            maxLines = 1, overflow = TextOverflow.Ellipsis, softWrap = false)
    }
}

/** A compaction, as a quiet break: "Conversation compacted · 412K → 38K tokens". */
@Composable
internal fun CompactRow(item: ChatItem) {
    val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
    val before = (item.json.opt("before") as? Number)?.toLong()?.takeIf { it > 0 }
    val after = (item.json.opt("after") as? Number)?.toLong()?.takeIf { it >= 0 }
    val words = if (before != null && after != null) t(R.string.compacted_from, shortCount(before, locale), shortCount(after, locale))
        else t(R.string.compacted)
    Row(Modifier.fillMaxWidth().padding(vertical = 14.dp).testTag("note-${item.id}"), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f).height(1.dp).background(ink.hairline))
        Text(words, Modifier.padding(horizontal = 10.dp), color = ink.quiet, fontSize = 13.sp, maxLines = 2)
        Box(Modifier.weight(1f).height(1.dp).background(ink.hairline))
    }
}

/** While the agent compacts the conversation. */
@Composable
internal fun CompactingRow() {
    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp).testTag("compacting"), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        WorkSign(size = 15.dp)
        Text(t(R.string.compacting), color = ink.muted, fontSize = 14.5.sp)
    }
}

/** How much of the work a chat shows, from the tab's menu: one choice for every chat on this phone. */
@Composable
internal fun ShowsChoices(dismiss: () -> Unit) {
    val prefs = prefs
    Text(t(R.string.shows_title), Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 2.dp), color = ink.quiet, fontSize = 13.sp)
    for ((value, words) in listOf(Shows.EVERYTHING to R.string.shows_everything, Shows.HIDE to R.string.shows_hide,
        Shows.MESSAGES to R.string.shows_messages)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { prefs.chatSteps(value); dismiss() }
            .padding(horizontal = 16.dp).testTag("shows-$value"), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
                if (prefs.chatSteps == value) Glyph(G.Check, tint = ink.tint, size = 18.dp)
            }
            Spacer(Modifier.width(12.dp))
            Text(t(words), color = ink.text, fontSize = 16.sp)
        }
    }
}
