package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/* Lines over a chat's field that ask nothing: what weighs on the computer, who else works on the same task, and what the agent's extensions say of themselves. */

/** Who was given the same task as the agent of this chat, itself among them; none where nobody was, or a person chose among them. */
internal fun ChatRoom.abreast(): List<WorkspaceInfo> = host.projects.listing.let { all -> all.workspace(terminal)?.let(all::abreast) }.orEmpty()

/** The agent takes much of the memory of a computer that is short of it, with the way to put it to sleep where it can be now. */
@Composable
internal fun MemoryLine(room: ChatRoom, modifier: Modifier) {
    val memory = room.weighs ?: return
    val fleet = LocalFleet.current
    val words = saidSentences(memory)
    val sleeps = room.host.sleeping.offer(listOf(room.terminal)) is SleepOffer.Put
    WordsAndEnd(Type.second, modifier.testTag("chat-memory"), end = if (!sleeps) null else ({
        WaitAction(t(R.string.sleep_put), "chat-memory-sleep") { room.host.sleeping.put(fleet, listOf(room.terminal), alone = true, ofList = false) }
    })) {
        Row(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.TriangleExclamationPoint, tint = ink.warning, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.text, style = Type.second)
        }
    }
}

/** What is said of the memory it takes. One that sleeps takes none. */
internal val ChatRoom.weighs: String? get() = state?.memory?.text?.takeIf { host.facts[terminal]?.sleep.let { it != Sleep.Asleep && it != Sleep.Waking } }

/** "3 others work on this", with the way to all of them beside each other. */
@Composable
internal fun AbreastLine(room: ChatRoom, modifier: Modifier) {
    val others = room.abreast().size - 1
    if (others < 1) return
    val fleet = LocalFleet.current
    val words = pluralStringResource(R.plurals.abreast_others, others, others)
    WordsAndEnd(Type.second, modifier.testTag("chat-abreast"), end = {
        WaitAction(t(R.string.abreast_compare), "abreast-compare", enabled = room.host.interactive) { fleet.open(AbreastPage(room.host, room.terminal)) }
    }) {
        Row(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.GitCompareArrows, tint = ink.muted, size = 16.dp.grown()) }
            Text(words, color = ink.text, style = Type.second)
        }
    }
}

/** "Pi · indexing · 3 tests left": quiet, and in one line until a press has each of them on its own. */
@Composable
internal fun StatusLine(room: ChatRoom, modifier: Modifier) {
    val all = room.state?.status.orEmpty().map { visible(it.text, breaks = false) }.filter { it.isNotBlank() }
    if (all.isEmpty()) return
    var open by rememberSaveable(room.terminal) { mutableStateOf(false) }
    val name = room.agentName()
    val stands = folded(open)
    Column(modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button) { open = !open }.semantics { stateDescription = stands }.testTag("chat-status")
        .heightIn(min = Measure.target).padding(horizontal = 4.dp, vertical = 4.dp), Arrangement.Center) {
        if (!open) Text((listOf(name) + all).joinToString(" · "), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
        else {
            Text(name, color = ink.muted, style = Type.second)
            for (one in all) Text(one, color = ink.text, style = Type.second)
        }
    }
}

/** Nothing over the field asks for a look: what waits, who asks, what weighs or did not go. */
internal val ChatRoom.quiet: Boolean get() = around.open.isEmpty() && around.asking.isEmpty() && carrySays(state?.carry, state?.carried) == null && weighs == null &&
    abreast().size < 2 && unsent == null && writing.note == null && writing.problem == null
