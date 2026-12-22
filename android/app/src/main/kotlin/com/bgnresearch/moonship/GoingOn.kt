package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.kit.BodyAndFoot
import kotlinx.coroutines.delay

// The line of a plan that ran out (0.29, going_on.rs): over the field while the chat is quiet. It waits for its plan, which
// is no failure: said in the warning's ink, by the way its plan's stop waits (`planStop`, or of a program before it `usedUp`
// and `goOn`), with what can be done then, as the window has it (`app/talk/going_on.rs`).

/** What it waits for in one line: "Plan used up until 15:30". */
@Composable
internal fun planStopTitle(room: ChatRoom): String {
    val stop = room.state?.planStop ?: return ""
    val now = System.currentTimeMillis()
    val clock = planClock(now / 1000)
    return planLine(stop, now / 1000) { ResetWords.at(it, now, clock.zone, clock.locale, ending = false) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun GoingOn(room: ChatRoom, modifier: Modifier) {
    val chat = room.state ?: return
    val stop = chat.planStop ?: return
    if (chat.working || room.follows) return
    val forks = "fork" in chat.can
    val host = room.host
    val profile = host.profileOf(room)
    val fallback = profile?.let { host.startsInstead(it) }?.takeIf { !it.hidden && host.canChat(it.program) }
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(stop) { while (true) { delay(15_000); now = System.currentTimeMillis() } }
    val clock = planClock(now / 1000)
    val seconds = now / 1000
    fun time(at: Long) = ResetWords.at(at, now, clock.zone, clock.locale, ending = false)
    // Whose plan it is: the profile's name, else its agent's ("Claude Code"); the limit's own name is not one.
    val name = profile?.name?.ifEmpty { null } ?: profile?.title?.ifEmpty { null } ?: room.hello?.name?.ifEmpty { null }
    val until = stop.until.takeIf { it > 0 }
    val goes = "go-on" in chat.can
    var picking by remember(room) { mutableStateOf(false) }
    // Going on with another agent starts from this conversation (`--from`), which a chat that cannot fork has not.
    val carry: List<Pair<String, () -> Unit>> = if (!forks) emptyList() else listOf(
        (fallback?.let { t(R.string.going_continue_with, it.title) } ?: t(R.string.going_continue_any)) to {
            if (fallback != null) host.goOnFrom(room, null, GoOn.Continue, fallback, room.app(R.string.going_go_on_words)) else picking = true
        })
    val goNow: Pair<String, () -> Unit> = t(R.string.going_now) to { room.goOnNow() }
    val case = stop.caseAt(seconds)
    // 0.31, as T3 Code's card: used up until a time told, a switch says whether it goes on by itself then; Go on now,
    // Don't go on and Continue with … beside it. Nothing here says "Failed": the turn waits.
    val switchable = goes && until != null && (case == PlanStop.Case.UsedUp || case == PlanStop.Case.GoesOn)
    if (room.setAside == stop) return
    val dont: Pair<String, () -> Unit> = t(R.string.going_dont) to {
        if (case == PlanStop.Case.GoesOn) room.goOn("off")
        room.setAside = stop
    }
    val buttons = when (case) {
        // Where it cannot be known, it did not go on, and says why.
        PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation -> if (until != null && until <= seconds) listOf(goNow) + carry else carry
        PlanStop.Case.Passed -> listOf(goNow) + carry
        PlanStop.Case.Anew -> listOf(goNow) + carry
        PlanStop.Case.GoesOn, PlanStop.Case.UsedUp -> listOf(goNow, dont) + carry
    }
    // While the switch says when, the first line says what holds: used up until then.
    val long = if (switchable) planLong(stop.copy(case = PlanStop.Case.UsedUp), seconds, name, ::time) else planLong(stop, seconds, name, ::time)
    val short = planLine(stop.copy(case = if (switchable) PlanStop.Case.UsedUp else stop.case), seconds, ::time) + "."
    val under = if (case == PlanStop.Case.UsedUp || case == PlanStop.Case.GoesOn)
        (listOfNotNull(profile?.name?.ifEmpty { null }, stop.limit.ifEmpty { null }).joinToString(" · ").let { if (it.isEmpty()) "" else "$it. " } +
            t(R.string.going_waits)) else null
    BoxWithConstraints(modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth()) {
        val narrow = maxWidth < 360.dp
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.warning.copy(alpha = if (ink.dark) .13f else .09f))
            .padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = 8.dp).testTag("going-on")) {
            // What can be done stays in sight, however little room there is over the field.
            BodyAndFoot(Modifier.weight(1f, fill = false).fillMaxWidth(), fade = 16.dp, beside = true, foot = {
                Column(Modifier.fillMaxWidth()) {
                    if (switchable && until != null) Row(Modifier.fillMaxWidth().padding(top = 6.dp).heightIn(min = 44.dp)
                        .toggleable(case == PlanStop.Case.GoesOn, role = Role.Switch) { on -> room.goOn(if (on) "reset" else "off") }
                        .testTag("going-switch"), verticalAlignment = Alignment.CenterVertically) {
                        Text(t(R.string.going_by_itself, time(until)), Modifier.weight(1f), color = ink.text, fontSize = 14.5.sp)
                        androidx.compose.material3.Switch(case == PlanStop.Case.GoesOn, onCheckedChange = null)
                    }
                    if (buttons.isNotEmpty()) FlowRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        for ((index, button) in buttons.withIndex()) Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp))
                            .background(ink.text.copy(alpha = .08f)).clickable(role = Role.Button, onClick = button.second)
                            .padding(horizontal = 13.dp).testTag("going-$index"), contentAlignment = Alignment.Center) {
                            Text(button.first, color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                                overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }) {
                Row(verticalAlignment = Alignment.Top) {
                    Box(Modifier.padding(top = 2.dp)) { Glyph(G.Clock3, tint = ink.warning, size = 15.dp) }
                    Spacer(Modifier.width(8.dp))
                    Column(Modifier.weight(1f)) {
                        Text(if (narrow) short else long, color = ink.text, fontSize = 14.5.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
                        under?.let { Text(it, Modifier.padding(top = 2.dp), color = ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp) }
                    }
                }
            }
        }
    }
    if (picking) ContinuePicker(room, null, room.app(R.string.going_go_on_words)) { picking = false }
}
