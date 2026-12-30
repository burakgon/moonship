package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

// Why a turn failed (0.51): the program says it in one plain sentence, with the agent's own words beside it and what helps, the most useful first. Some of that it does itself;
// the rest is this app's: it knows the accounts, the list of models and the Terminal.

/** Of which kind a failure is and, of a plan that is used up, which of its limits and until when, in ms by the computer's clock. */
internal class ChatFailure(val kind: String, val name: String?, val until: Long?) {
    /** That is no failure to mend: it is waited for. */
    val limit get() = kind == "limit"

    companion object {
        fun of(item: ChatItem): ChatFailure? = item.json.optJSONObject("failure")?.takeIf { item.kind == "note" }
            ?.let { told -> ChatFailure(told.optString("kind"), told.opt("name") as? String, (told.opt("until") as? Number)?.toLong()?.takeIf { it > 0 }) }
    }
}

/** What this app does itself of what helps. */
internal object Helps {
    const val SIGN_IN = "sign-in"
    /** The agent's own sign-in, right in the chat (0.57): its program begins it. */
    const val SIGN_IN_HERE = "sign-in-here"
    const val ACCOUNT = "other-account"
    const val MODEL = "other-model"
    const val GO_ON = "go-on"
    /** Its program is too old (0.53): what is to be updated on its computer opens. */
    const val UPDATE = "update-agent"
}

/** What of an action can be done here and now: nothing stands on a button that does nothing. [elsewhere] where another account or agent can go on with the conversation. */
internal fun helps(id: String, can: Set<String>, model: ChatOption?, elsewhere: Boolean, limited: Boolean): Boolean = when (id) {
    // "Go On at 18:00" only while the limit holds.
    Helps.GO_ON, "continue-at-reset" -> limited
    Helps.ACCOUNT -> elsewhere
    Helps.MODEL -> model != null && !model.locked && model.choices.count { it.why == null } > 1
    "compact" -> "compact" in can
    else -> true
}

/** Who else can go on with this conversation: the other accounts of its own agent before the other agents. None where the conversation cannot be handed over, or has nothing to hand. */
internal fun ChatRoom.others(): List<AgentProfile> {
    if ("fork" !in state?.can.orEmpty() || items.none { it.kind == "turn" && it.json.has("end") }) return emptyList()
    val own = host.profileOf(this)
    return othersFirst(host.agentProfiles.orEmpty().filter { !it.hidden && host.canChat(it.program) }, own)
}

/** [all] but [own], those of its agent first, each in the order it had. */
internal fun othersFirst(all: List<AgentProfile>, own: AgentProfile?): List<AgentProfile> = all.filter { it.id != own?.id }.sortedBy { it.agent != own?.agent }

/** What can be done about what [item] says, where it can be done here: the most useful one is a capsule, the others are words beside it. */
@Composable
internal fun NoteActs(room: ChatRoom, item: ChatItem) {
    val limited = (room.state?.limitUntil ?: 0) > System.currentTimeMillis()
    val elsewhere by remember(room) { derivedStateOf { room.others().isNotEmpty() } }
    val acts = offers(item).filter { helps(it.optString("id"), room.state?.can.orEmpty(), room.state?.option("model"), elsewhere, limited) }
    val until = ChatFailure.of(item)?.until
    if (acts.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(Measure.margin), verticalArrangement = Arrangement.spacedBy(Measure.gap), itemVerticalAlignment = Alignment.CenterVertically) {
        acts.forEachIndexed { index, action ->
            val id = action.optString("id")
            // Nobody can wake an agent while its computer is away, nor do anything about what stands here from before: by the time that is told of, the conversation has gone on.
            val enabled = if (id == "wake") room.host.interactive else room.there || room.ownAct(id)
            val press = if (id == Helps.UPDATE) LocalFleet.current.let { fleet -> { fleet.openUpdates(room.host) } } else ({ room.act(item, id) })
            // The computer names the time by its own clock, which can be that of another country.
            val name = if (until != null && (id == Helps.GO_ON || id == "continue-at-reset")) t(R.string.card_go_on_at, timesOf(room.host)(until / 1_000, true)) else said(action.optString("name"))
            if (index == 0) PlainAnswer(name, tag = "act-${item.id}", enabled = enabled, wide = false, onClick = press)
            else WordButton(name, "act-${item.id}-$id", enabled = enabled, press = press)
        }
    }
    room.signsSay(item.id)?.let { says -> saidSentences(says).let { Text(it, Modifier.testTag("note-signs-${item.id}").tells(it), color = ink.muted, style = Type.second) } }
    room.actProblem[item.id]?.let { Text(said(it), Modifier.testTag("act-problem-${item.id}"), color = ink.muted, style = Type.second) }
}

/** Why a turn failed: the sentence, the agent's own words under it as far as two lines hold them and all of them at a press, and what helps. That a plan is used up is said over the
 * field for as long as that holds, and stands here once it is over. */
@Composable
internal fun FailureRow(room: ChatRoom, item: ChatItem, failure: ChatFailure, spot: ChatSpot?) {
    val stands by remember(room) { derivedStateOf { room.hindrance == Hindrance.Plan } }
    if (failure.limit && stands) return
    val told = saidThere()
    val words = remember(item, told) { noteWords(item, told) }
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("note-${item.id}"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val lines = remember { TextLines() }
        // A limit is told by this phone's clock and in its words.
        Text(if (failure.limit) limitWords(room, failure) else words.first(), Modifier.markable(spot?.plus(0), lines), color = if (failure.limit) ink.warning else ink.danger, style = Type.row, onTextLayout = lines)
        words.getOrNull(1)?.let { OwnWords(item.id, it, spot?.plus(1)) }
        NoteActs(room, item)
    }
}

@Composable
private fun limitWords(room: ChatRoom, failure: ChatFailure): String {
    val name = said(PlanStop.called(failure.name))
    return if (failure.until == null) t(R.string.failed_limit, name) else t(R.string.chat_limit, name, timesOf(room.host)(failure.until / 1_000, false))
}

/** What the agent itself said of it: a line or two, for most of it is a number and an address, and the rest at a press. */
@Composable
private fun OwnWords(id: String, words: String, spot: ChatSpot?) {
    var open by rememberSaveable(id) { mutableStateOf(false) }
    var cut by remember(id, words) { mutableStateOf(false) }
    val lines = remember { TextLines() }
    val opens = open || cut
    Row(Modifier.fillMaxWidth().then(if (opens) Modifier.heightIn(min = Measure.target).clickable(onClickLabel = t(if (open) R.string.card_fold else R.string.kit_unfold), role = Role.Button) { open = !open }
        else Modifier).testTag("own-words-$id"), Arrangement.spacedBy(Measure.gap)) {
        Text(words, Modifier.weight(1f, fill = false).markable(spot, lines), color = ink.muted, style = Type.second, maxLines = if (open) Int.MAX_VALUE else SHORT, overflow = TextOverflow.Ellipsis,
            onTextLayout = {
                lines(it)
                if (!open) cut = it.hasVisualOverflow
            })
        if (opens) AtFirstLine(Type.second, width = 14.dp) { Glyph(G.ChevronRight, Modifier.rotate(if (open) 90f else 0f), tint = ink.muted, size = 14.dp.grown()) }
    }
}

/** So many lines of the agent's own words stand there before a press. */
private const val SHORT = 2

/** The models of this chat, where the one it has does not answer: each with what it is, or why it cannot be taken. */
@Composable
internal fun ModelsSheet(room: ChatRoom, close: () -> Unit) {
    val model = room.state?.option("model") ?: return
    Sheet(t(R.string.new_tab_model), close) {
        Column(Modifier.fillMaxWidth().testTag("models")) {
            SheetCard(apart = 0.dp, side = 0.dp) {
                for (choice in model.choices) row(choice.id) {
                    val chosen = choice.id == model.value
                    val can = room.there && !model.locked && choice.why == null
                    Row(Modifier.fillMaxWidth().selectable(chosen, can, Role.RadioButton) {
                        close()
                        if (!chosen) room.option("model", choice.id)
                    }.testTag("model-${choice.id}").heightIn(min = Measure.target).padding(horizontal = Measure.inset, vertical = 10.dp), Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
                        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                            NameText(said(choice.name.ifEmpty { choice.id }), color = if (can) ink.text else ink.quiet, style = Type.body)
                            (choice.why ?: choice.about)?.let { NameText(saidSentences(it), color = if (can) ink.muted else ink.quiet, style = Type.second) }
                        }
                        if (chosen) Glyph(G.Check, tint = ink.text, size = 18.dp.grown())
                    }
                }
            }
        }
    }
}
