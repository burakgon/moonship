package com.bgnresearch.moonship

import androidx.annotation.StringRes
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

/** The files of a workspace that a chat's field offers after "@", the shortest way to one first. Each stands beside itself as every search of
 * the app compares names ([fileFold]), made once as the list comes and not at each letter. */
internal class NamedFiles private constructor(private val all: List<Named>) : AbstractList<String>() {
    private class Named(val path: String) {
        val folded = path.fileFold()
        /** Where the file's own name begins in that. */
        val name = folded.lastIndexOf('/') + 1
    }

    override val size get() = all.size
    override fun get(index: Int) = all[index].path

    /** The first of those that [word] may mean, however it is written: names that begin so, then names that hold it, then what lies in such
     * a folder. */
    fun mentioned(word: String, most: Int = FILES): List<String> {
        val typed = word.fileFold()
        val found = List(3) { ArrayList<String>() }
        for (one in all) {
            val place = when {
                // There may be a hundred thousand, at every letter: most hold it nowhere, and are looked through once.
                typed !in one.folded -> continue
                one.folded.startsWith(typed, one.name) -> 0
                one.folded.indexOf(typed, one.name) >= 0 -> 1
                else -> 2
            }
            if (found[place].size < most) found[place] += one.path
            if (found[0].size == most) break
        }
        return found.flatten().take(most)
    }

    companion object {
        /** Of two as near to what was typed the agent's own is first: those of the project's other repositories lie outside its folder. One that is there twice is one:
         * a list has no two rows of one name. */
        fun of(paths: List<String>) = NamedFiles(paths.distinct().sortedWith(compareBy({ it.startsWith("../") }, { it.length }, { it })).map(::Named))
    }
}

/** The field once [chosen] stands where [sought] was, and where the caret is then: after it and one space, in its own line. */
internal fun inPlace(text: String, sought: Sought, chosen: String): Pair<String, Int> {
    val rest = text.substring(sought.to)
    val before = text.substring(0, sought.from) + (if (sought.file) "@" else "") + chosen
    return before + (if (rest.startsWith(' ')) rest else " $rest") to before.length + 1
}

/** What is read the first time somebody asks for it, and kept then. A read that failed is no answer: the next time it is read again. What
 * changes meanwhile is read anew each time, and what is known stands there until then. */
@Stable
internal class ReadOnce<T : Any>(private val scope: CoroutineScope) {
    var value by mutableStateOf<T?>(null)
        private set
    var reads by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set
    /** Stands for what it is read of: another, once that was forgotten. */
    private var one = Any()

    /** [from] can say a part of it at once: that stands there where nothing else is known. */
    fun read(anew: Boolean = false, from: suspend (soon: (T) -> Unit) -> T) {
        if (value != null && !anew || reads) return
        reads = true
        failed = false
        val of = one
        scope.launch {
            try {
                val found = from { if (of === one && value == null) value = it }
                if (of === one) value = found
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (of === one) failed = true
            } finally {
                if (of === one) reads = false
            }
        }
    }

    /** What it was read of is no longer here: nothing of that is known any more, nor what is still being read of it. */
    fun forget() {
        one = Any()
        value = null
        reads = false
        failed = false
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
    // Also for one that was put there whole, "/" and what follows it: what goes on from here depends on whose it is.
    val command by remember(room) { derivedStateOf { field.text.firstOrNull { !it.isWhitespace() } == '/' } }
    // Another conversation goes on here with an agent and a folder of its own.
    val chat = room.hello?.chat
    LaunchedEffect(file, room.connected, chat) { if (file) room.readPaths(session) }
    LaunchedEffect(command, room.ready, chat) { if (command) room.readCommands() }
    if (here == null) return null
    if (file) {
        val rows = remember(room.paths, here.word) { room.paths?.mentioned(here.word).orEmpty().map { Suggestion(it, it.substringBeforeLast('/', "")) } }
        return Suggestions(here, rows, reads = room.readsPaths, failed = room.pathsFailed && room.paths == null)
    }
    val resources = LocalResources.current
    val rows = remember(room.commands, room.hello, room.state, here.word, resources) {
        Slash.offered(room.commands.orEmpty(), room.hello?.agent.orEmpty(), room.state, here.word) { resources.getString(it) }.take(COMMANDS)
            .map { (name, about, own) -> Suggestion(name, if (about == Slash.COMPUTER_ONLY) "" else about, own, about == Slash.COMPUTER_ONLY) }
    }
    return Suggestions(here, rows, reads = false, failed = false)
}

/** The commands or files that may be meant, in the plane over the field: the likeliest on top, some four and a half of them in sight, so that
 * one sees there are more. [reading] and [unread] stand there for files that are on their way, or did not come. */
@Composable
internal fun SuggestionList(all: Suggestions, modifier: Modifier = Modifier, @StringRes reading: Int = R.string.foot_reading_files,
    @StringRes unread: Int = R.string.foot_no_files, choose: (Suggestion) -> Unit) {
    val state = rememberLazyListState()
    LaunchedEffect(all.sought.word) { state.scrollToItem(0) }
    val row = maxOf(Measure.target, with(LocalDensity.current) { Type.row.lineHeight.toDp() } + 12.dp)
    LazyColumn(modifier.fillMaxWidth().atMost(SHARE).heightIn(max = row * ROWS).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised)
        .fades(16.dp, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).testTag("chat-suggestions"), state) {
        if (all.rows.isEmpty()) item {
            Row(Modifier.fillMaxWidth().heightIn(min = row).padding(horizontal = Measure.inset, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                if (all.reads) TurningRing(size = 18.dp.grown())
                Text(t(if (all.reads) reading else unread), color = ink.muted, style = Type.row)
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
