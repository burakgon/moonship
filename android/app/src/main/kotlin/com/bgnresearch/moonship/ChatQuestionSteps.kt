package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.toMiddle
import org.json.JSONObject

/** One of several questions of a card. */
internal data class QuestionStep(
    /** The word or two its agent has for it, else its number. */
    val name: String,
    /** What was given for it, in one line; none where nothing was. */
    val answer: String?,
    /** The person passed over it. */
    val skipped: Boolean) {
    companion object {
        /** An answer longer than that is cut in its step. */
        private const val MOST = 24

        /** What was given for each of the questions of [ask]: [draft], and for the one in front also the [words] and [files] that stand in the field. [count] says how many files. */
        fun of(ask: ChatAsk.Question, draft: QuestionDraft, words: String?, files: Int, count: (Int) -> String): List<QuestionStep> = ask.all.mapIndexed { at, question ->
            val id = question.optString("id")
            val front = at == ask.at(draft)
            val own = (draft.own[id].orEmpty().ifBlank { words.orEmpty().takeIf { front }.orEmpty() }).split(Regex("\\s+")).filter(String::isNotEmpty).joinToString(" ")
            val beside = draft.files[id].orEmpty().size + if (front) files else 0
            val said = chosenIn(question, draft) + listOfNotNull(own.ifEmpty { null }?.let { visible(it, breaks = false) }, count(beside).takeIf { beside > 0 })
            QuestionStep(headerOf(question) ?: "${at + 1}", said.joinToString(", ").ifEmpty { null }?.let(::short), said.isEmpty() && id in draft.skipped)
        }

        fun short(words: String): String = if (words.length > MOST) words.take(MOST - 1).trimEnd() + "…" else words
    }
}

/** The names of what is chosen for [question], as they are read. */
internal fun chosenIn(question: JSONObject, draft: QuestionDraft): List<String> {
    val chosen = draft.chosen[question.optString("id")].orEmpty()
    val names = choicesOf(question).associate { it.optString("id") to it.optString("name") }
    return chosen.map { ChoiceWords.of(names[it] ?: it, "").name.said }
}

/** The word or two that name one of several questions. */
internal fun headerOf(question: JSONObject): String? = visible((question.opt("header") as? String).orEmpty().trim(), breaks = false).ifEmpty { null }
    ?.let { if (it.length > HEADER) it.take(HEADER - 1).trimEnd() + "…" else it }

/** As many letters of it as stand beside a count. */
private const val HEADER = 20

/** The questions of one card by their short names: each with a tick once it has an answer and, but for the one in front, whose choices say it, with that answer. So all that is given is in
 * sight before it is sent, and a press goes to any of them as it was left. What has no room is scrolled to. */
@Composable
internal fun QuestionSteps(steps: List<QuestionStep>, at: Int, go: (Int) -> Unit) = OneRow {
    val state = rememberLazyListState(at)
    val wide by remember { derivedStateOf { state.layoutInfo.viewportSize.width } }
    LaunchedEffect(at, steps, wide) { state.bringsToMiddle(at) }
    LazyRow(Modifier.fillMaxWidth().layout { row, room ->
        // A finger has more of each than is seen, and that lies in the gaps over and under them.
        val more = FINGER.roundToPx()
        val placed = row.measure(room)
        layout(placed.width, placed.height - more * 2) { placed.place(0, -more) }
    }.testTag("question-steps").selectableGroup().fades(20.dp, vertical = false, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }),
        state, PaddingValues(vertical = FINGER), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        itemsIndexed(steps) { place, step -> Step(step, place, steps.size, front = place == at) { go(place) } }
    }
}

private val FINGER = 8.dp

private suspend fun LazyListState.bringsToMiddle(at: Int) {
    fun placed() = layoutInfo.visibleItemsInfo.firstOrNull { it.index == at }
    if (placed() == null) scrollToItem(at)
    val here = placed() ?: return
    scrollBy(toMiddle(here.offset, here.size, layoutInfo.viewportStartOffset, layoutInfo.viewportEndOffset))
}

@Composable
private fun Step(step: QuestionStep, place: Int, count: Int, front: Boolean, press: () -> Unit) {
    val says = listOfNotNull(step.name, t(R.string.chat_plan_of, place + 1, count), if (step.skipped) t(R.string.chat_skipped) else step.answer).joinToString(", ")
    Row(Modifier.clip(CircleShape).then(if (front) Modifier.background(Plane.field) else Modifier.border(1.dp, Plane.line, CircleShape))
        .selectable(front, role = Role.Tab, onClick = press).testTag("question-step-$place").semantics { contentDescription = says }.heightIn(min = 32.dp).padding(horizontal = 12.dp),
        Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
        if (step.answer != null || step.skipped) Glyph(if (step.skipped) G.Minus else G.Check, tint = ink.muted, size = 14.dp.grown())
        Text(step.name, Modifier.clearAndSetSemantics {}, color = if (front) ink.text else ink.muted, style = Type.second.copy(fontWeight = if (front) FontWeight.SemiBold else FontWeight.Medium),
            maxLines = 1, softWrap = false)
        if (!front && step.answer != null) Text(step.answer, Modifier.clearAndSetSemantics {}, color = ink.muted, style = Type.second, maxLines = 1, softWrap = false)
    }
}
