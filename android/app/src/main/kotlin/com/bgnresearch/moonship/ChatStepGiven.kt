package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import org.json.JSONArray
import org.json.JSONObject

/** The lines a step read of a file (0.53): from [first] on, as they were then. */
internal class ReadLines(val first: Int, val lines: List<String>) {
    companion object {
        fun of(step: JSONObject): ReadLines? {
            val from = step.optJSONObject("lines")?.optInt("from", 0)?.takeIf { it > 0 } ?: return null
            val text = (step.opt("read") as? String)?.ifEmpty { null } ?: return null
            return ReadLines(from, text.removeSuffix("\n").lines())
        }
    }
}

/** What a tool was given, name by name (0.53): a text as it is, and anything else as it is written. */
internal fun givenRows(step: JSONObject): List<Pair<String, String>> = when (val given = step.opt("input")) {
    is JSONObject -> given.keys().asSequence().map { it to written(given.opt(it)) }.toList()
    is JSONArray -> listOf("" to given.toString(2))
    else -> emptyList()
}

private fun written(value: Any?): String = when (value) {
    is JSONObject -> value.toString(2)
    is JSONArray -> value.toString(2)
    null, JSONObject.NULL -> "null"
    else -> "$value"
}

/** A page that a search of the web found (0.53). */
internal data class FoundLink(val title: String, val url: String) {
    companion object {
        fun all(step: JSONObject): List<FoundLink> = step.optJSONArray("links")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty().mapNotNull { one ->
            val url = one.optString("url").trim()
            if (webLink(url)) FoundLink(one.optString("title").trim().ifEmpty { url }, url) else null
        }
    }
}

/** Whether there is more to a step than its chat was told: it is asked for as the step is opened. */
internal fun asksWhole(item: ChatItem) = item.state != "doing" && (item.json.optJSONObject("lines") != null && !item.json.has("read") && !item.json.has("error") || item.json.opt("input") == true)

internal fun givesMore(item: ChatItem) = item.json.optJSONObject("lines") != null || item.json.has("input") || item.json.has("links")

/** Asks for that once. */
@Composable
internal fun WholeAsked(room: ChatRoom, item: ChatItem) {
    val asks = asksWhole(item) && room.there
    LaunchedEffect(item.id, asks) { if (asks) room.whole(item.id) }
}

/** The lines an agent read, each by its number, which leads to it in the file. */
@Composable
internal fun ReadBody(room: ChatRoom, item: ChatItem, target: String, read: ReadLines, link: (String) -> Unit) = Column(Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("read-${item.id}")) {
    val shown = read.lines.take(READ)
    val wide = "${read.first + shown.size - 1}".length
    Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { link("$target#L${read.first}") }.testTag("read-open-${item.id}")) {
        Column(Modifier.padding(end = 10.dp)) { for (at in shown.indices) Text("${read.first + at}".padStart(wide), Modifier.clearAndSetSemantics {}, color = ink.quiet, style = Type.code, maxLines = 1, softWrap = false) }
        Column(Modifier.weight(1f).horizontalScroll(rememberScrollState())) { for (line in shown) Text(visible(line, breaks = false).ifEmpty { " " }, color = ink.muted, style = Type.code, maxLines = 1, softWrap = false) }
    }
    val rest = read.lines.size - shown.size
    if (rest > 0) WordButton(androidx.compose.ui.res.pluralStringResource(R.plurals.chat_more_lines, rest, rest), "read-more-${item.id}", arrow = true) { link("$target#L${read.first + shown.size}") }
}

/** What a tool was given, each by its name. */
@Composable
internal fun GivenBody(item: ChatItem) {
    val rows = remember(item) { givenRows(item.json) }
    if (rows.isEmpty()) return
    Column(Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("given-${item.id}"), Arrangement.spacedBy(6.dp)) {
        for ((name, value) in rows) Column {
            if (name.isNotEmpty()) Text(visible(name, breaks = false), color = ink.quiet, style = Type.small)
            Text(visible(value.take(GIVEN), breaks = true) + if (value.length > GIVEN) "…" else "", color = ink.muted, style = Type.code, maxLines = 12, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The pages a search of the web found, each a press away. */
@Composable
internal fun LinksBody(item: ChatItem, links: List<FoundLink>, link: (String) -> Unit) = Column(Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("links-${item.id}")) {
    links.forEachIndexed { at, one ->
        Column(Modifier.hangs(8.dp).fillMaxWidth().clickable(role = Role.Button) { link(one.url) }.testTag("links-$at").heightIn(min = Measure.target).padding(horizontal = 8.dp, vertical = 6.dp), Arrangement.Center, Alignment.Start) {
            Text(visible(one.title, breaks = false), color = ink.text, style = Type.second, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(visible(one.url.substringAfter("://").trimEnd('/'), breaks = false), color = ink.muted, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** So many lines of a file stand in a chat, and so many letters of what a tool was given. */
private const val READ = 40
private const val GIVEN = 4_000
