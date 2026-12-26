package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.max
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.fades
import org.json.JSONObject

/** What a choice would look like, as the agent drew or wrote it: in letters of one width, with its blanks and its line breaks as they are. */
internal class ChatPreview private constructor(val lines: List<String>) {
    /** The one that is looked at: a [choice] of the question [ask] that has the id [question]. */
    data class Look(val ask: String, val question: String, val choice: String)

    companion object {
        /** That of a [choice], if it has one to see. The marks that begin and end code are left out: all of it is shown as such. */
        fun of(choice: JSONObject): ChatPreview? {
            val told = (choice.opt("preview") as? String)?.ifBlank { null } ?: return null
            val lines = told.replace("\r\n", "\n").replace("\t", "    ").split('\n')
                .filterNot { line -> line.trimStart().let { it.startsWith("```") || it.startsWith("~~~") } }.map { visible(it, breaks = false).trimEnd() }
            return lines.dropWhile { it.isEmpty() }.dropLastWhile { it.isEmpty() }.ifEmpty { null }?.let(::ChatPreview)
        }
    }
}

/** The choices of a question. */
internal fun choicesOf(question: JSONObject): List<JSONObject> = question.optJSONArray("choices")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()

private val PREVIEW = TextStyle(fontFamily = FontFamily.Monospace, lineHeight = 1.25.em)
/** Its letters where the widest line has room, and as small as they get where it has not. */
private val PREVIEW_LETTERS = 10.dp
private val PREVIEW_INSET = 8.dp
private val PREVIEW_HIGH = 80.dp

/** It in small under its choice, as wide as the row has room, fading at its foot where there is more. A press shows all of it, and chooses nothing. */
@Composable
internal fun PreviewPicture(preview: ChatPreview, tag: String, open: () -> Unit) {
    val says = t(R.string.card_look)
    val measurer = rememberTextMeasurer(cacheSize = 0)
    val density = LocalDensity.current
    BoxWithConstraints(Modifier.padding(top = 8.dp, bottom = 2.dp).fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(Plane.field)
        .clickable(role = Role.Button, onClick = open).semantics { contentDescription = says }.testTag(tag), contentAlignment = Alignment.CenterStart) {
        // It is a picture: larger letters make it no larger.
        val whole = with(density) { PREVIEW.copy(fontSize = PREVIEW_LETTERS.toSp()) }
        val widest = remember(preview, density) { measurer.measure(preview.lines.joinToString("\n"), whole, softWrap = false).size.width.coerceAtLeast(1) }
        val scale = with(density) { (maxWidth - PREVIEW_INSET * 2).toPx() / widest }.coerceIn(.2f, 1f)
        val line = PREVIEW_LETTERS * 1.25f * scale
        val high = line * preview.lines.size + PREVIEW_INSET * 2
        val shown = preview.lines.take((PREVIEW_HIGH / line).toInt() + 2).joinToString("\n")
        Box(Modifier.fillMaxWidth().height(max(Measure.target, minOf(high, PREVIEW_HIGH))).fades(32.dp, vertical = true, { 1f }, { if (high > PREVIEW_HIGH) 0f else 1f })
            .padding(horizontal = PREVIEW_INSET), contentAlignment = if (high < Measure.target) Alignment.CenterStart else Alignment.TopStart) {
            Text(shown, Modifier.padding(top = if (high < Measure.target) 0.dp else PREVIEW_INSET).clearAndSetSemantics {}, color = ink.muted, style = PREVIEW.copy(fontSize = with(density) { (PREVIEW_LETTERS * scale).toSp() }),
                softWrap = false)
        }
    }
}

/** All of it, to be moved both ways, with the others beside it to be gone through by a swipe; the one in sight can be chosen. It goes with its question. */
@Composable
internal fun PreviewSheet(room: ChatRoom, look: ChatPreview.Look) {
    val asks = room.asks
    val card = (asks.card as? ChatAsk.Question)?.takeIf { it.item.id == look.ask && it.front(asks.draft(it)).optString("id") == look.question }
    LaunchedEffect(card == null) { if (card == null) asks.looks = null }
    if (card == null) return
    val question = card.front(asks.draft(card))
    val all = remember(card.item) { choicesOf(question).mapNotNull { choice -> ChatPreview.of(choice)?.let { choice to it } } }
    val pages = rememberPagerState(all.indexOfFirst { it.first.optString("id") == look.choice }.coerceAtLeast(0)) { all.size }
    val now = all.getOrNull(pages.currentPage)?.first ?: return
    val chosen = now.optString("id") in asks.draft(card).chosen[look.question].orEmpty()
    WholeSheet(ChoiceWords.of(now.optString("name"), "").name.joinToString("") { it.text }, { asks.looks = null }, "choice-look",
        about = if (all.size > 1) t(R.string.chat_plan_of, pages.currentPage + 1, all.size) else null) {
        HorizontalPager(pages, Modifier.fillMaxWidth().weight(1f).testTag("choice-pages"), key = { all[it].first.optString("id") }) { page ->
            // One that has more to its side goes there first, and then to the next.
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState())) {
                SelectionContainer { Text(all[page].second.lines.joinToString("\n"), Modifier.padding(horizontal = Measure.margin, vertical = Measure.gap), color = ink.text, style = Type.code, softWrap = false) }
            }
        }
        val foot = Modifier.padding(horizontal = Measure.margin, vertical = Measure.gap)
        // Of several that can be chosen one goes out again by the same press.
        if (chosen) PlainAnswer(t(R.string.card_chosen), foot, "choice-chosen", enabled = question.optBoolean("many")) { asks.choose(now.optString("id")) }
        else MainAnswer(t(R.string.card_choose_this), foot, "choice-choose", enabled = card.item.id !in asks.answering) { asks.choose(now.optString("id")) }
    }
}
