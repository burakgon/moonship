package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.delay

/** What goes on by itself in a chat (0.29): sub-agents, and commands that run in the background, not yet ended. */
internal fun List<ChatItem>.goingOn(): List<ChatItem> = filter { it.goesOn }

/** One of these. */
internal val ChatItem.goesOn: Boolean
    get() = state == "doing" && kind == "step" && within == null && (json.optBoolean("background") || json.optString("verb") == "agent")

/** Those of what goes on by itself that are sub-agents at work. */
internal fun List<ChatItem>.helpers(): List<ChatItem> = filter { it.json.optString("verb") == "agent" }

/** The sub-agents that ended beside those at work, in a turn of theirs or after the first of them began: the failed, then the stopped, then the done, in each the
 * newest first (0.48). */
internal fun List<ChatItem>.endedBeside(): List<ChatItem> {
    fun agent(item: ChatItem) = item.kind == "step" && item.within == null && item.json.optString("verb") == "agent"
    val first = indexOfFirst { agent(it) && it.state == "doing" }
    if (first < 0) return emptyList()
    val turns = subList(first, size).filter { agent(it) && it.state == "doing" }.mapNotNullTo(HashSet()) { it.turn }
    val beside = withIndex().filter { (at, item) -> agent(item) && (at > first || item.turn?.let(turns::contains) == true) }.map { it.value }.asReversed()
    return listOf("failed", "stopped", "done").flatMap { end -> beside.filter { it.state == end } }
}

/** All of those turns of sub-agents at work that were told folded, while the list of them is looked at: who ended in them is not here without that. */
@Composable
internal fun WholeTurnsOf(room: ChatRoom, helpers: List<ChatItem>) {
    val apart = helpers.mapNotNull { it.turn }.filter { it in room.turns.left }.distinct()
    LaunchedEffect(room, apart, room.ready) { if (room.ready) for (turn in apart) room.turns.bring(turn) }
}

/** The list that its agent keeps in the last turn. */
internal fun List<ChatItem>.lastPlan(): ChatItem? {
    val last = lastOrNull { it.kind == "turn" }?.id ?: return null
    return lastOrNull { it.kind == "plan" && it.turn == last }
}

internal fun planSteps(plan: ChatItem) = plan.json.optJSONArray("steps")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()

/** The clock of [host], read once a second or as seldom as [every] says: what it tells began by that one, and this phone's may be minutes off. */
@Composable
internal fun clockOf(host: Computer, every: Long = 1_000): Long = ticking(host, every) { System.currentTimeMillis() + (host.clockOffset ?: 0) * 1_000 }

/** The clock that what [room]'s chat tells is counted by, each second. While nobody tells how it goes on, it stands at when that was known last. */
@Composable
internal fun clockOf(room: ChatRoom): Long = room.kept.asOf?.let { room.clockThen() } ?: ticking(room, 1_000, room::clock)

/** This phone's own clock, read as seldom as [every] says. */
@Composable
internal fun phoneClock(every: Long): Long = ticking(Unit, every, System::currentTimeMillis)

@Composable
private fun ticking(whose: Any, every: Long, read: () -> Long): Long {
    var now by remember(whose) { mutableLongStateOf(read()) }
    // All of them go on together, with the clock's own seconds: the page is drawn once for it and not once for each.
    LaunchedEffect(whose, every) { while (true) { delay(every - Math.floorMod(read(), every)); now = read() } }
    return now
}

/** Milliseconds a step of [room]'s has been going on; none where nobody knows since when. */
@Composable
internal fun since(room: ChatRoom, item: ChatItem): Long? = room.since(item)?.let { (clockOf(room) - it).coerceAtLeast(0) }

/** Stop beside something that goes on by itself and can be stopped alone, while the conversation goes on. [what] is what it stops, for who hears it. Pressed once,
 * it waits until that has ended, or until the agent says that it did not stop it. */
@Composable
internal fun StepStop(room: ChatRoom, item: ChatItem, what: String, modifier: Modifier = Modifier) {
    var asked by remember(item.id, room.host.connectionId) { mutableStateOf(false) }
    val problem = room.actProblem[item.id]
    LaunchedEffect(problem) { if (problem != null) asked = false }
    // All that a workflow began ends with it: that is asked first.
    val whole = remember(item) { FlowPart.of(item.json).isNotEmpty() }
    var asks by remember(item.id, room.host.connectionId) { mutableStateOf(false) }
    val stop = {
        asked = true
        room.act(item, "stop")
    }
    RoundStop(t(R.string.about_stop, what), room.there && !asked, modifier.testTag("step-stop-${item.id}")) { if (whole) asks = true else stop() }
    if (asks) Confirm(t(R.string.flow_stop_title), t(R.string.flow_stop_body), t(R.string.stop), { asks = false }, danger = true) {
        asks = false
        if (room.there && room.live(item).state == "doing") stop()
    }
}

/** One Stop for several sub-agents that were begun together: all of those that can be stopped now. */
@Composable
internal fun CrewStop(room: ChatRoom, id: String, items: List<ChatItem>) {
    var asked by remember(id, room.host.connectionId) { mutableStateOf(emptySet<String>()) }
    // One that did not stop, or was begun since, can be stopped yet.
    val left = items.filter { it.id !in asked || room.actProblem[it.id] != null }
    RoundStop(t(R.string.crew_stop_all), room.there && left.isNotEmpty(), Modifier.testTag("crew-stop-$id")) {
        asked = asked + left.map { it.id }
        room.stopAll(left)
    }
}

/** A square in a circle, under a whole finger, called [name] for who hears it. */
@Composable
private fun RoundStop(name: String, able: Boolean, modifier: Modifier, stop: () -> Unit) {
    val press = remember { MutableInteractionSource() }
    Box(modifier.size(Measure.target).clickable(press, indication = null, enabled = able, role = Role.Button, onClick = stop)
        .semantics { contentDescription = name }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(32.dp).clip(CircleShape).background(Plane.field).indication(press, LocalIndication.current), contentAlignment = Alignment.Center) {
            Box(Modifier.size(10.dp).clip(RoundedCornerShape(2.5.dp)).background(ink.text.copy(alpha = if (able) 1f else .35f)))
        }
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
    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("note-${item.id}"), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f).height(1.dp).background(Plane.line))
        Text(words, Modifier.padding(horizontal = 10.dp), color = ink.muted, style = Type.second, textAlign = TextAlign.Center)
        Box(Modifier.weight(1f).height(1.dp).background(Plane.line))
    }
}

/** What the chat waits for, in a line of its own. */
@Composable
internal fun WaitRow(words: String, modifier: Modifier) = WorkRow(modifier.fillMaxWidth(), { TurningRing(size = Work.mark.grown()) }) {
    Text(words, color = ink.muted, style = Type.row)
}
