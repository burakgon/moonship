package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.scrolls

/** A question of the agent's over the field, one at a time: its choices as rows, Skip and Answer. What is written in the field under it is the
 * answer of one's own; Answer takes it, and so does the field's Send. */
@Composable
internal fun QuestionCard(room: ChatRoom, ask: ChatAsk.Question, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val draft = asks.draft(ask)
    val at = ask.at(draft)
    val front = ask.all[at]
    val question = front.optString("id")
    val many = front.optBoolean("many")
    val chosen = draft.chosen[question].orEmpty()
    val own = draft.own[question]?.trim()?.ifEmpty { null }
    val ready = settled(room, card)
    val can = asks.answers(ask)
    val title = visible(front.optString("title").ifEmpty { card.title }, breaks = false)
    val agent = asker(room)
    val head = headOf(agent, title, folded)
    val scroll = rememberScrollState()
    fun finish(skip: Boolean) { if (ready && asks.takesPress) asks.finish(skip) }
    fun choose(choice: String) { if (asks.takesPress) asks.choose(choice) }
    val enter: () -> Unit = { if (can) finish(skip = false) }
    Keyed(keys, enter = enter.takeIf { !folded }, command = null)
    AskPlane(Status.Question, head, modifier, if (folded) "card-folded" else "question-${card.id}",
        trailing = place(card, at)?.let { (number, count) -> t(R.string.chat_plan_of, number, count) }, folded = folded, unfold = unfold,
        spoken = if (head == title) t(R.string.card_asks_what, agent, title) else null, scrolls = false, answers = {
            Refused(asks.notTaken[card.id], card.id)
            // With nothing to go on to, passing it over stops the agent.
            val stops = at == ask.all.lastIndex && card.json.optString("skip") == "stop"
            AnswerPair(t(if (stops) R.string.chat_stop else R.string.card_skip), t(R.string.card_answer), { finish(skip = true) }, { finish(skip = false) },
                plainEnabled = ready, mainEnabled = ready && can, plainTag = "question-skip", mainTag = "question-answer")
            ToTerminal(room, card, main = false)
        }) {
        Column(Modifier.fillMaxWidth().heightIn(max = most(200.dp)).scrolls(scroll).then(if (many) Modifier else Modifier.selectableGroup())) {
            if (head != title) NameText(title, Modifier.padding(bottom = 6.dp))
            val choices = front.optJSONArray("choices")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()
            for ((index, choice) in choices.withIndex()) {
                val id = choice.optString("id")
                // The agent's own words: no table knows them.
                ChoiceRow(visible(choice.optString("name"), breaks = false), choice.optString("about").ifEmpty { null }?.let { visible(it, breaks = false) },
                    id in chosen, many, ready, "choice-$id", line = index > 0) { choose(id) }
            }
            // Words of an answer that did not count, while something else is written in the field: they are given with the next, or go there.
            if (own != null) ChoiceRow("“$own”", null, on = true, many, ready, "choice-own", line = choices.isNotEmpty()) { if (asks.takesPress) asks.takeBack() }
        }
    }
}

/** One choice: what it is called, what the agent says about it, and whether it is chosen. A line leads from one to the next. */
@Composable
private fun ChoiceRow(name: String, about: String?, on: Boolean, many: Boolean, enabled: Boolean, tag: String, line: Boolean, press: () -> Unit) {
    val mark = 20.dp
    if (line) Box(Modifier.padding(start = mark.grown() + BESIDE).fillMaxWidth().height(1.dp).background(Plane.line))
    // TalkBack says a box as ticked or not, a round one as chosen or not.
    Box(Modifier.fillMaxWidth().then(if (many) Modifier.toggleable(on, enabled, Role.Checkbox) { press() } else Modifier.selectable(on, enabled, Role.RadioButton, onClick = press))
        .testTag(tag).heightIn(min = Measure.target).padding(vertical = 8.dp), contentAlignment = Alignment.CenterStart) {
        Row(horizontalArrangement = Arrangement.spacedBy(BESIDE)) {
            AtFirstLine(Type.row, width = mark) { ChoiceMark(on, many) }
            Column(Modifier.weight(1f)) {
                NameText(name)
                if (about != null) NameText(about, Modifier.padding(top = 2.dp), color = ink.muted, style = Type.second)
            }
        }
    }
}

private val BESIDE = 12.dp

/** The ring of the one choice there can be, or the box of one among several: blue where it is chosen. */
@Composable
private fun ChoiceMark(on: Boolean, many: Boolean) {
    val size = 20.dp.grown()
    val shape = if (many) RoundedCornerShape(size / 4) else CircleShape
    Box(Modifier.size(size).clip(shape).then(if (on && many) Modifier.background(Brand.blue) else Modifier.border(if (on) 2.dp else 1.5.dp, if (on) Brand.blue else ink.quiet, shape)),
        contentAlignment = Alignment.Center) {
        if (on && many) Glyph(G.Check, tint = Brand.onBlue, size = size * .7f)
        else if (on) Box(Modifier.size(size / 2).clip(CircleShape).background(Brand.blue))
    }
}
