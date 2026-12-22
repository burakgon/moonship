package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.atMost
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** What is being looked for while one types: a command, by the [word] the field begins with, or a file of the workspace, by what follows an
 * "@". What is chosen takes the place of the words [from] … [to]. */
internal data class Sought(val file: Boolean, val from: Int, val to: Int, val word: String)

/** By the word the [caret] stands in. */
internal fun sought(text: String, caret: Int): Sought? {
    val first = text.indexOfFirst(Char::isWhitespace).let { if (it < 0) text.length else it }
    if (text.startsWith('/')) return Sought(false, 0, first, text.substring(0, first)).takeIf { caret in 1..first }
    val here = caret.coerceIn(0, text.length)
    val at = text.lastIndexOf('@', here - 1)
    if (at < 0 || at > 0 && !text[at - 1].isWhitespace()) return null
    val word = text.substring(at + 1, here)
    if (word.any(Char::isWhitespace)) return null
    return Sought(true, at, (here until text.length).firstOrNull { text[it].isWhitespace() } ?: text.length, word)
}

/** The files of [paths] that [word] may mean: by their name, those that begin so first, or by the way to them once a "/" is in it. */
internal fun mentioned(paths: List<String>, word: String, most: Int = FILES): List<String> {
    val whole = '/' in word
    fun name(path: String) = if (whole) path else path.substringAfterLast('/')
    if (word.isEmpty()) return paths.take(most)
    val begin = paths.asSequence().filter { name(it).startsWith(word, ignoreCase = true) }.take(most).toList()
    if (begin.size == most) return begin
    return begin + paths.asSequence().filter { name(it).let { name -> !name.startsWith(word, ignoreCase = true) && name.contains(word, ignoreCase = true) } }.take(most - begin.size)
}

/** The field once [chosen] stands where [sought] was, and where the caret is then: after it and one space, in its own line. */
internal fun inPlace(text: String, sought: Sought, chosen: String): Pair<String, Int> {
    val rest = text.substring(sought.to)
    val before = text.substring(0, sought.from) + (if (sought.file) "@" else "") + chosen
    return before + (if (rest.startsWith(' ')) rest else " $rest") to before.length + 1
}

/** What is read the first time somebody asks for it, and kept then. A read that failed is no answer: the next time it is read again. */
@Stable
internal class ReadOnce<T : Any>(private val scope: CoroutineScope) {
    var value by mutableStateOf<T?>(null)
        private set
    var reads by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set

    fun read(from: suspend () -> T) {
        if (value != null || reads) return
        reads = true
        failed = false
        scope.launch {
            try {
                value = from()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                failed = true
            } finally {
                reads = false
            }
        }
    }
}

/** One line of what is offered. [command] where it is one of Moonship's own; [elsewhere] where only the computer's window has it. */
internal class Suggestion(val value: String, val about: String, val command: Slash? = null, val elsewhere: Boolean = false)

/** What is offered for the word being typed. */
internal class Suggestions(val sought: Sought, val rows: List<Suggestion>, val reads: Boolean, val failed: Boolean) {
    /** There is something to show: with nothing found the plane is free for what else there is to say. */
    val shows get() = rows.isNotEmpty() || reads || failed
}

/** What the word at the caret may mean, read from the chat and the workspace as it is asked for; none where it asks for nothing. */
@Composable
internal fun suggestions(room: ChatRoom, session: Session): Suggestions? {
    val field = room.writing.field
    val sought by remember(room) { derivedStateOf { if (field.selection.collapsed) sought(field.text.toString(), field.selection.start) else null } }
    val here = sought
    val file = here?.file == true
    LaunchedEffect(file, room.connected) { if (file) room.readPaths(session) }
    LaunchedEffect(here != null && !file, room.ready) { if (here != null && !file) room.readCommands() }
    if (here == null) return null
    if (file) {
        val rows = remember(room.paths, here.word) { mentioned(room.paths.orEmpty(), here.word).map { Suggestion(it, it.substringBeforeLast('/', "")) } }
        return Suggestions(here, rows, reads = room.readsPaths, failed = room.pathsFailed)
    }
    val resources = LocalResources.current
    val rows = remember(room.commands, room.hello, room.state, here.word, resources) {
        Slash.offered(room.commands.orEmpty(), room.hello?.agent.orEmpty(), room.state, here.word) { resources.getString(it) }.take(COMMANDS)
            .map { (name, about, own) -> Suggestion(name, if (about == Slash.COMPUTER_ONLY) "" else about, own, about == Slash.COMPUTER_ONLY) }
    }
    return Suggestions(here, rows, reads = false, failed = false)
}

/** The commands or files that may be meant, in the plane over the field: the likeliest on top, some four and a half of them in sight, so that
 * one sees there are more. */
@Composable
internal fun SuggestionList(all: Suggestions, modifier: Modifier = Modifier, choose: (Suggestion) -> Unit) {
    val state = rememberLazyListState()
    LaunchedEffect(all.sought.word) { state.scrollToItem(0) }
    val row = maxOf(Measure.target, with(LocalDensity.current) { Type.row.lineHeight.toDp() } + 12.dp)
    LazyColumn(modifier.fillMaxWidth().atMost(SHARE).heightIn(max = row * ROWS).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised)
        .fades(16.dp, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).testTag("chat-suggestions"), state) {
        if (all.rows.isEmpty()) item {
            Row(Modifier.fillMaxWidth().heightIn(min = row).padding(horizontal = Measure.inset, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                if (all.reads) TurningRing(size = 18.dp.grown())
                Text(t(if (all.reads) R.string.foot_reading_files else R.string.foot_no_files), color = ink.muted, style = Type.row)
            }
        }
        items(all.rows, key = { it.value }) { one -> SuggestionRow(one, all.sought.file, row) { choose(one) } }
    }
}

@Composable
private fun SuggestionRow(one: Suggestion, file: Boolean, high: Dp, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = high).clickable(enabled = !one.elsewhere, role = Role.Button, onClick = choose)
        .testTag("suggest-${one.value}").padding(horizontal = Measure.inset, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (file) AtFirstLine(Type.row) { Glyph(G.FileText, tint = ink.muted, size = 18.dp.grown()) }
        // The name is whole wherever a line holds it; what it is about has the rest.
        Text(if (file) one.value.substringAfterLast('/') else one.value, color = if (one.elsewhere) ink.muted else ink.text,
            style = if (file) Type.row else Type.code, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        val about = when { one.elsewhere -> t(R.string.slash_on_computer); file -> one.about; else -> said(one.about) }
        if (about.isNotEmpty()) Text(about, Modifier.weight(1f), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

private const val SHARE = .4f
private const val ROWS = 4.5f
/** More of either is found sooner by another letter than by scrolling. */
private const val FILES = 40
private const val COMMANDS = 60
