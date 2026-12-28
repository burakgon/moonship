package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.scrolls
import org.json.JSONObject

/** A question of the agent's over the field, one at a time: its choices as rows, Skip and Answer, and the way back to the one before; of several their short names stand over it, each
 * with what was answered, and lead to it. What is written in the field under it is the answer of one's own, or stands beside the choice where the card takes both, and its files with it;
 * Answer takes it, and so does the field's Send. Its arrow folds it to a line, and the field is for a message then. */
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
    val files = draft.files[question].orEmpty()
    val ready = settled(room, card)
    val can = asks.answers(ask)
    // A file for it is still being read, or the last words of what is said for it are on their way: they go with it.
    val waits = room.writing.waits
    val ends = asks.heard && room.talk.sends
    val written = front.optString("title").ifEmpty { card.title }
    var wide by remember { mutableIntStateOf(0) }
    val least = leastTable()
    val asked = remember(written, wide) { AskedWords.of(written) { wide == 0 || least(it) <= wide } }
    val begins = remember(written) { AskedWords.begins(written) }
    val agent = asker(room)
    val several = ask.all.size > 1
    val last = ask.last(draft)
    val whose = remember(card.json) { AskedFor.of(card.json) }
    val head = if (folded) begins else asked.title?.said ?: t(R.string.card_asks, agent)
    val link = LocalChatLink.current
    val scroll = rememberScrollState()
    fun finish(skip: Boolean) { if (ready && asks.takesPress && (skip || !waits)) asks.finish(skip) }
    fun choose(choice: String) { if (asks.takesPress) asks.choose(choice) }
    Keyed(keys, CardKeys.Does(enter = { if (can) finish(skip = false) }.takeIf { !folded }, back = asks::back.takeIf { !folded && at > 0 }, forth = asks::forth.takeIf { !folded },
        fold = { if (folded) unfold() else asks.fold(true) }))
    // While one writes, what was chosen stands at the end of its line: the words go with that.
    val picked = if (folded) chosenIn(front, draft).joinToString(", ").ifEmpty { null }?.let(QuestionStep::short) else null
    AskPlane(Status.Question, head, modifier, if (folded) "card-folded" else "question-${card.id}",
        trailing = picked ?: place(card, at)?.takeIf { !several || folded }?.let { (number, count) -> listOfNotNull(headerOf(front), t(R.string.chat_plan_of, number, count)).joinToString(" · ") } ?: cardOf(room, card),
        folded = folded, unfold = unfold,
        spoken = if (folded || asked.title != null) t(R.string.card_asks_what, agent, head) else null, scrolls = false, fold = { asks.fold(true) },
        named = asked.title?.let { title -> { MdText(spans(title, link), link, style = Type.heading) } }, answers = {
            Refused(asks.notTaken[card.id], card.id)
            // With nothing to go on to, passing it over stops the agent.
            val stops = (last || !several) && card.json.optString("skip") == "stop"
            AnswerPair(t(if (stops) R.string.chat_stop else R.string.card_skip), t(if (last) R.string.card_answer else R.string.next), { finish(skip = true) },
                { finish(skip = false) }, plainEnabled = ready, mainEnabled = ready && can, busy = waits || ends, plainTag = "question-skip", mainTag = "question-answer",
                onBack = asks::back.takeIf { at > 0 }, backTag = "question-back")
            ToTerminal(room, card, main = false)
        }) {
        val choices = choicesOf(front)
        val looks = remember(front) { choices.map(ChatPreview::of) }
        if (whose != null) AskedForLine(room, whose)
        if (several) {
            val resources = LocalResources.current
            val here = room.instead
            QuestionSteps(QuestionStep.of(ask, draft, here, if (here == null) 0 else room.writing.files.size) { resources.getQuantityString(R.plurals.chat_files, it, it) }, at) { if (ready) asks.go(it) }
        }
        // With more to read over them, or to see under them, the choices have somewhat more room.
        Column(Modifier.fillMaxWidth().heightIn(max = if (asked.rest.isEmpty() && looks.all { it == null }) most(200.dp) else most(320.dp, .45f)).scrolls(scroll)
            .then(if (many) Modifier else Modifier.selectableGroup()).onSizeChanged { wide = it.width }) {
            if (asked.rest.isNotEmpty()) ChatMarkdownView(asked.rest, link, Modifier.padding(bottom = 8.dp))
            // A press on a file that is named there is a press on its choice.
            CompositionLocalProvider(LocalCodeFiles provides null) {
                for ((index, choice) in choices.withIndex()) {
                    val id = choice.optString("id")
                    // The agent's own words: no table knows them.
                    val words = remember(choice) { ChoiceWords.of(choice.optString("name"), choice.optString("about")) }
                    ChoiceRow(words, id in chosen, many, ready, "choice-$id", line = index > 0, look = looks[index]?.let { look ->
                        { PreviewPicture(look, "choice-look-$id") { asks.looks = ChatPreview.Look(card.id, question, id) } }
                    }) { choose(id) }
                }
            }
            // While something else is written in the field: they are given with the rest, or go there. No marks are read in them.
            if (own != null || files.isNotEmpty()) {
                val names = files.joinToString(", ") { visible(it.name, breaks = false) }
                val words = if (own == null) ChoiceWords(listOf(MdSpan(names)), emptyList(), false)
                    else ChoiceWords(listOf(MdSpan("“$own”")), if (names.isEmpty()) emptyList() else listOf(MdSpan(names)), false)
                ChoiceRow(words, on = true, many || chosen.isNotEmpty(), ready, "choice-own", line = choices.isNotEmpty()) { if (asks.takesPress) asks.takeBack() }
            }
        }
    }
}

/** How wide a table is at the least: anything narrower moves it sideways. */
@Composable
private fun leastTable(): (MdBlock.Table) -> Int {
    val measurer = rememberTextMeasurer(cacheSize = 0)
    val density = LocalDensity.current
    return remember(measurer, density) {
        { table ->
            with(density) {
                tableLeast(table, TABLE_GAP.roundToPx(), TABLE_WORD.roundToPx()) { word -> measurer.measure(word, TABLE_HEAD, softWrap = false, maxLines = 1).size.width + 1 }
            }
        }
    }
}

/** Which of the cards that wait for an answer this is, where there are several: "1 of 3". */
@Composable
internal fun cardOf(room: ChatRoom, card: ChatItem): String? {
    val all = openAsks(room.state?.asks.orEmpty(), room.items)
    val at = all.indexOfFirst { it.id == card.id }
    return if (all.size > 1 && at >= 0) t(R.string.chat_plan_of, at + 1, all.size) else null
}

/** One choice: what it is called, what the agent says about it, what it would [look] like, and whether it is chosen. A line leads from one to the next. */
@Composable
private fun ChoiceRow(choice: ChoiceWords, on: Boolean, many: Boolean, enabled: Boolean, tag: String, line: Boolean, look: (@Composable () -> Unit)? = null, press: () -> Unit) {
    val mark = 20.dp
    if (line) Box(Modifier.padding(start = mark.grown() + BESIDE).fillMaxWidth().height(1.dp).background(Plane.line))
    // TalkBack says a box as ticked or not, a round one as chosen or not.
    Box(Modifier.fillMaxWidth().then(if (many) Modifier.toggleable(on, enabled, Role.Checkbox) { press() } else Modifier.selectable(on, enabled, Role.RadioButton, onClick = press))
        .testTag(tag).heightIn(min = Measure.target).padding(vertical = 8.dp), contentAlignment = Alignment.CenterStart) {
        Row(horizontalArrangement = Arrangement.spacedBy(BESIDE)) {
            AtFirstLine(Type.row, width = mark) { ChoiceMark(on, many) }
            Column(Modifier.weight(1f)) {
                // The mark stands behind the name, or under it where that has no room.
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    MdText(spans(choice.name, {}), {}, style = Type.row)
                    if (choice.recommended) Text(t(R.string.card_recommended), Modifier.clip(CircleShape).background(ink.text.copy(alpha = .07f)).padding(horizontal = 7.dp, vertical = 1.dp),
                        color = ink.muted, style = Type.small, maxLines = 1, softWrap = false)
                }
                if (choice.about.isNotEmpty()) MdText(spans(choice.about, {}), {}, Modifier.padding(top = 2.dp), style = Type.second, color = ink.muted)
                look?.invoke()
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
