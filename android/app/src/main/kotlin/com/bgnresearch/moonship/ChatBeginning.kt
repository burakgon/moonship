package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Placeable
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Type

/** How wide the rows are at most, and how much room there is at both sides of the words. */
private val WIDE = 520.dp
private val SIDE = 32.dp

/** Those to go on with instead. A helper's chat, and one in which something is written already, have none. */
private fun ChatRoom.instead(session: Session): List<Conversation> {
    val book = host.conversations
    if (!book.able || !untouched || outer != null || writing.unsaid || session.holdsWords || state?.clone != null || host.sidebar.parents[session.id] != null) return emptyList()
    val place = line.folder?.ifEmpty { null } ?: session.workspaceFolder
    return instead(book.rows.orEmpty(), ChatStart.agent(host.facts[terminal], hello?.agent), place, whole = host.projects.listing.workspace(session.id)?.id?.isNotEmpty() == true)
}

/** A conversation nothing was said in yet: who answers, where it works and with which model, in the middle of the room, and under that the last conversations of its agent
 * there (0.55), as long as nothing is written: one that is gone on with takes the place of this one. As much of it as has a place there. */
@Composable
internal fun ChatBeginning(room: ChatRoom, session: Session, fleet: Fleet?, above: Dp) {
    val host = room.host
    val workspace = host.projects.listing.workspace(session.id)
    val folder = room.line.folder?.ifEmpty { null } ?: session.workspaceFolder
    val place = listOf(workspace?.project?.ifEmpty { null } ?: folder.trimEnd('/').substringAfterLast('/'), workspace?.on.orEmpty()).filter { it.isNotEmpty() }
    val model = modelWords(room.state)
    val book = host.conversations
    if (fleet != null) LaunchedEffect(book.able, host.connectionId) { if (book.able) book.freshen() }
    val talks = if (fleet == null) emptyList() else room.instead(session)
    var refusal by remember(room) { mutableStateOf<ResumeNote?>(null) }
    val page = fleet?.let { ListPage(it, beside = false, minutes(), remember { OpenRow() }, searching = false, at = { "" }, connect = {}) }
    Layout(listOf({ AgentTile(ChatStart.agent(host.facts[room.terminal], room.hello?.agent), 52.dp) }, {
        Column(Modifier.semantics(mergeDescendants = true) {}.testTag("chat-beginning"), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(room.agentName(), color = ink.text, style = Type.title, textAlign = TextAlign.Center)
            if (place.isNotEmpty()) NameText(visibleText(place.joinToString(" · ")), color = ink.muted, style = Type.row, align = TextAlign.Center)
            if (model.isNotEmpty()) Text(model, color = ink.muted, style = Type.row, textAlign = TextAlign.Center)
        }
    }, {
        if (fleet != null && talks.isNotEmpty()) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            SectionTitle(t(R.string.start_recent), Modifier.weight(1f), "chat-resume")
            Word(t(R.string.home_show_all), "chat-resume-all") { fleet.resume(host) }
        }
    }, {
        if (page != null) for (talk in talks) key(talk.agent, talk.id) { TalkLine(page, host, talk, project = null, instead = session) { refusal = it } }
    }), Modifier.fillMaxSize().padding(vertical = above)) { (tiles, words, heads, lines), constraints ->
        val own = Constraints(maxWidth = (constraints.maxWidth - SIDE.roundToPx() * 2).coerceAtLeast(0))
        val across = Constraints.fixedWidth(minOf(constraints.maxWidth, WIDE.roundToPx()))
        val tile = tiles.first().measure(own)
        val who = words.first().measure(own)
        val head = heads.firstOrNull()?.measure(across)
        val rows = lines.map { it.measure(across) }
        val high = constraints.maxHeight
        val under = 14.dp.roundToPx()
        /** Each under the one before, with so much room over it. */
        fun of(tiled: Boolean, count: Int): List<Pair<Placeable, Int>> = buildList {
            if (tiled) add(tile to 0)
            add(who to if (tiled) under else 0)
            if (head != null && count > 0) {
                add(head to (if (tiled) 22 else 18).dp.roundToPx())
                rows.take(count).forEach { add(it to 0) }
            }
        }
        fun List<Pair<Placeable, Int>>.fits() = sumOf { (part, over) -> part.height + over } <= high
        // Two of them at least, or none.
        val seen = of(tiled = true, rows.size).takeIf { it.fits() } ?: (rows.size downTo minOf(2, rows.size)).firstNotNullOfOrNull { count -> of(tiled = false, count).takeIf { count > 0 && it.fits() } }
            ?: of(tiled = true, 0).takeIf { it.fits() } ?: of(tiled = false, 0).takeIf { it.fits() }.orEmpty()
        layout(constraints.maxWidth, high) {
            var y = (high - seen.sumOf { (part, over) -> part.height + over }) / 2
            for ((part, over) in seen) {
                part.placeRelative((constraints.maxWidth - part.width) / 2, y + over)
                y += over + part.height
            }
        }
    }
    refusal?.let { NotResumed(it) { refusal = null } }
}
