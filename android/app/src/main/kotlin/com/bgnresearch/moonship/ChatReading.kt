package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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

/** The clock of [host], read once a second or as seldom as [every] says: what it tells began by that one, and this phone's may be minutes off. */
@Composable
internal fun clockOf(host: Computer, every: Long = 1_000): Long {
    fun read() = System.currentTimeMillis() + (host.clockOffset ?: 0) * 1_000
    var now by remember(host) { mutableLongStateOf(read()) }
    LaunchedEffect(host, every) { while (true) { delay(every); now = read() } }
    return now
}

/** Milliseconds since [began] (by the computer's clock, as `began` is told), else since this phone first saw it run. */
@Composable
internal fun since(room: ChatRoom, item: ChatItem): Long? {
    val now = clockOf(room.host)
    val began = item.json.optLong("began", 0)
    return if (began > 0) (now - began).coerceAtLeast(0) else room.running(item.id)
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
 * step in the conversation, also where only messages show. The steps of the turn's plan stand under it. */
@Composable
internal fun GoingSheet(room: ChatRoom, dismiss: () -> Unit) {
    val going = room.background()
    val steps = room.plan()?.let(::planSteps).orEmpty()
    LaunchedEffect(going.isEmpty() && steps.isEmpty()) { if (going.isEmpty() && steps.isEmpty()) dismiss() }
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
            if (steps.isNotEmpty()) {
                Text(t(R.string.todos_title, steps.count { it.optString("state") == "done" }, steps.size), Modifier.padding(top = 16.dp, bottom = 4.dp),
                    color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                PlanList(steps)
            }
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
