package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import org.json.JSONArray
import org.json.JSONObject

/** One place that a search found: its [line], as it is there, and where in that the match lies. */
internal data class SearchHit(val line: Int?, val text: String, val marks: List<IntRange>)

/** What a search found (0.53): its places by their files, in the order they were found, and how many more only the computer has. */
internal data class SearchHits(val files: List<Pair<String, List<SearchHit>>>, val more: Int) {
    companion object {
        /** None where the step was not told whole yet, or its agent told no places. */
        fun of(step: JSONObject): SearchHits? {
            val all = step.optJSONArray("hits") ?: return null
            val files = LinkedHashMap<String, MutableList<SearchHit>>()
            for (at in 0 until all.length()) {
                val one = all.optJSONObject(at) ?: continue
                val path = (one.opt("path") as? String)?.ifEmpty { null } ?: continue
                files.getOrPut(path, ::ArrayList) += hit(one)
            }
            return if (files.isEmpty()) null else SearchHits(files.map { (path, hits) -> path to hits.toList() }, step.optInt("more").coerceAtLeast(0))
        }

        /** A line without what it is set in from the left, so that its words are seen; its marks go along. */
        private fun hit(one: JSONObject): SearchHit {
            val whole = one.opt("text") as? String ?: ""
            val words = whole.trimEnd()
            val out = words.length - words.trimStart().length
            val said = visible(words.drop(out), breaks = false)
            // Where a sign had to be written out the places are not the same any more.
            val marks = if (said.length != words.length - out) emptyList() else one.optJSONArray("marks").pairs().mapNotNull { (from, to) ->
                val begins = (from - out).coerceAtLeast(0)
                val ends = (to - out).coerceAtMost(said.length)
                if (begins < ends) begins until ends else null
            }
            return SearchHit(one.optInt("line").takeIf { it > 0 }, said, marks)
        }

        private fun JSONArray?.pairs(): List<Pair<Int, Int>> = if (this == null) emptyList() else (0 until length()).mapNotNull { at ->
            optJSONArray(at)?.takeIf { it.length() == 2 }?.let { it.optInt(0, -1) to it.optInt(1, -1) }?.takeIf { (from, to) -> from in 0..to }
        }
    }
}

/** Whether a step that was opened has places to be asked for: it found something and they are not here. */
internal fun findsPlaces(item: ChatItem) = item.state == "done" && !item.json.has("hits") && item.json.optJSONObject("found")?.let { it.optInt("hits") > 0 || it.optInt("files") > 0 } == true

/** Asks for the places of a search as it is opened, once. */
@Composable
internal fun HitsAsked(room: ChatRoom, item: ChatItem) {
    val asks = findsPlaces(item) && room.there
    LaunchedEffect(item.id, asks) { if (asks) room.whole(item.id) }
}

/** What a search found, under its step: each file, and in it the lines with what was looked for lit. A press on one opens the file there. */
@Composable
internal fun HitsBody(room: ChatRoom, session: Session, item: ChatItem, hits: SearchHits, link: (String) -> Unit) {
    var all by rememberSaveable(item.id) { mutableStateOf(false) }
    var opened by rememberSaveable(item.id) { mutableStateOf(emptyList<String>()) }
    val folder = room.folder(session)
    val files = if (all) hits.files else hits.files.take(FILES)
    Column(Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("hits-${item.id}")) {
        files.forEachIndexed { at, (path, places) ->
            val target = pathFrom(folder, path)
            Row(Modifier.hangs(8.dp).fillMaxWidth().clickable(role = Role.Button) { link(target) }.testTag("hits-file-$at").heightIn(min = Measure.target).padding(horizontal = 8.dp),
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Text(visible(path, breaks = false), Modifier.weight(1f), color = ink.text, style = Type.code, maxLines = 1, overflow = TextOverflow.StartEllipsis)
                val lines = places.count { it.line != null }
                if (lines > 0) Count("$lines", ink.muted)
            }
            val shown = places.filter { it.line != null || it.text.isNotEmpty() }
            val some = if (path in opened) shown else shown.take(PLACES)
            for (hit in some) HitLine(hit) { link(target + hit.line?.let { "#L$it" }.orEmpty()) }
            val rest = shown.size - some.size
            if (rest > 0) WordButton(pluralStringResource(R.plurals.hits_more, rest, rest), "hits-more-$at") { opened = opened + path }
        }
        val rest = hits.files.size - files.size
        if (rest > 0) WordButton(pluralStringResource(R.plurals.hits_more_files, rest, rest), "hits-files-${item.id}") { all = true }
        else if (hits.more > 0) Text(pluralStringResource(R.plurals.hits_there, hits.more, hits.more), Modifier.padding(vertical = 6.dp), color = ink.muted, style = Type.second)
    }
}

@Composable
private fun HitLine(hit: SearchHit, press: () -> Unit) {
    val words = remember(hit) { buildAnnotatedString {
        append(hit.text)
        for (mark in hit.marks) addStyle(SpanStyle(background = FOUND_TINT), mark.first, mark.last + 1)
    } }
    val said = if (hit.line == null) hit.text else t(R.string.hits_line, hit.line, hit.text)
    Row(Modifier.hangs(8.dp).fillMaxWidth().clickable(role = Role.Button, onClick = press).semantics { contentDescription = said }.heightIn(min = 36.dp)
        .padding(horizontal = 8.dp, vertical = 6.dp), Arrangement.spacedBy(10.dp)) {
        if (hit.line != null) Text("${hit.line}", Modifier.alignByBaseline().clearAndSetSemantics {}, color = ink.quiet, style = Work.count, maxLines = 1, softWrap = false)
        Text(words, Modifier.weight(1f).alignByBaseline().clearAndSetSemantics {}, color = ink.muted, style = Type.code, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** So many files stand there before a press, and so many places in each. */
private const val FILES = 6
private const val PLACES = 3
