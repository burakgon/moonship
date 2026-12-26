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
import com.bgnresearch.moonship.bridge.ChatItem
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

/** The files of a workspace that a field offers after "@", and the folders they are in, each by its path with a "/" at its end. Each stands beside itself as every
 * search of the app compares names ([fileFold]), made once as the list comes and not at each letter. */
internal class NamedFiles private constructor(private val all: List<Named>) : AbstractList<String>() {
    private class Named(val path: String) {
        val folded = path.fileFold()
        /** Where its own name begins in that. */
        val name = nameIn(folded)

        /** How near it is to what was [typed]; none where it is not meant. */
        fun rank(typed: String): Int? {
            if (typed.isEmpty()) return 1
            // There may be a hundred thousand, at every letter: most hold it nowhere.
            val at = folded.indexOf(typed, name)
            return when {
                folded == typed -> 0
                // What is typed may go without what ends a file's name.
                at == name -> folded.substring(at + typed.length).let { rest -> if (rest.isEmpty() || rest == "/" || rest.startsWith('.')) 0 else 1 }
                at > 0 -> 2
                typed in folded -> 3
                typed.length > 2 && inOrder(typed, if ('/' in typed) 0 else name) -> 4
                else -> null
            }
        }

        /** The letters of [typed] stand one after another [from] there on, whatever is between them: "wrtq" in "writing_queue". */
        private fun inOrder(typed: String, from: Int): Boolean {
            var at = from
            for (letter in typed) at = folded.indexOf(letter, at).also { if (it < 0) return false } + 1
            return true
        }
    }

    override val size get() = all.size
    override fun get(index: Int) = all[index].path

    /** The first of those that [word] may mean, however it is written: what is called so, then names that begin so, names that have it, what lies in such a folder,
     * and names that have its letters in their order. Among each those used [lately] are first, the newest before the others. */
    fun mentioned(word: String, lately: List<String> = emptyList(), most: Int = FILES): List<String> {
        val typed = word.fileFold()
        val places = lately.withIndex().reversed().associate { (at, path) -> path to at }
        val used = List(RANKS) { ArrayList<Pair<Int, String>>() }
        val found = List(RANKS) { ArrayList<String>() }
        for (one in all) {
            val rank = one.rank(typed) ?: continue
            val at = places[one.path]
            if (at != null) used[rank] += at to one.path else if (found[rank].size < most) found[rank] += one.path
        }
        return (0 until RANKS).flatMap { rank -> used[rank].sortedBy { it.first }.map { it.second } + found[rank] }.take(most)
    }

    companion object {
        private const val RANKS = 5

        /** Where the name begins in a [path], a folder's with the "/" at its end. */
        private fun nameIn(path: String) = path.lastIndexOf('/', path.length - 2) + 1

        /** What the [path] of a file or a folder is called there, and the folder that is in. */
        fun parts(path: String): Pair<String, String> = nameIn(path).let { path.substring(it) to path.substring(0, (it - 1).coerceAtLeast(0)) }

        /** Of two as near to what was typed the agent's own is first: those of the project's other repositories lie outside its folder. Then a file before a folder, and
         * the shortest way. One that is there twice is one: a list has no two rows of one name. */
        fun of(paths: List<String>): NamedFiles {
            val folders = HashSet<String>()
            for (path in paths) {
                var end = path.lastIndexOf('/')
                while (end > 0 && !path.startsWith("..", end - 2) && folders.add(path.substring(0, end + 1))) end = path.lastIndexOf('/', end - 1)
            }
            return NamedFiles((paths.toSet() + folders).sortedWith(compareBy({ it.startsWith("../") }, { it.endsWith('/') }, { it.length }, { it })).map(::Named))
        }
    }
}

/** The files opened on this phone by their whole paths, the last one first: who writes "@" is likely to mean one of them. */
internal class OpenedFiles {
    private val all = ArrayDeque<String>()

    fun opens(file: String) {
        all.remove(file)
        all.addFirst(file)
        if (all.size > 64) all.removeLast()
    }

    /** The last few by the way to each from [folder], also those of what lies beside it. */
    fun from(folder: String, most: Int = 4): List<String> {
        val own = folder.trimEnd('/') + "/"
        val beside = own.dropLast(1).substringBeforeLast('/') + "/"
        return all.asSequence().mapNotNull { if (it.startsWith(own)) it.removePrefix(own) else if (it.startsWith(beside)) "../" + it.removePrefix(beside) else null }
            .take(most).toList()
    }
}

/** The files a conversation is about, the newest first: what a message names with "@", and what the agent read or edited. */
internal fun usedIn(items: List<ChatItem>): List<String> {
    val used = ArrayList<String>()
    for (item in items.asReversed().take(LOOKED_THROUGH)) {
        if (item.kind == "user") used += item.text.split(SPACES).asReversed().filter { it.startsWith('@') }.map { it.drop(1).trimEnd(',', ';', ':', ')', '?', '!') }.filter(String::isNotEmpty)
        else if (item.kind == "step" && item.json.optString("verb") in READS) used += item.json.optString("what")
        if (used.size >= LATELY) break
    }
    return used
}

/** A sign whose list was closed: where it is, and the words as they stood then. Nothing is offered for it again until it is written anew. */
internal data class Shut(val at: Int, val words: String) {
    /** The same sign in the words as they stand [now]: what was written before it moves it. None once it is gone itself. */
    fun moved(now: String): Shut? {
        if (now == words) return this
        val head = words.commonPrefixWith(now).length
        val after = words.length - words.substring(head).commonSuffixWith(now.substring(head)).length
        val place = if (at < head) at else if (at >= after) at + now.length - words.length else return null
        return if (now.getOrNull(place) == words[at]) Shut(place, now) else null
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
internal class Suggestion(val value: String, val about: String, val command: Slash? = null, val elsewhere: Boolean = false, val name: String = value) {
    companion object {
        fun file(path: String) = NamedFiles.parts(path).let { (name, folder) -> Suggestion(path, folder, name = name) }
    }
}

/** What is offered for the word being typed. */
internal class Suggestions(val sought: Sought, val rows: List<Suggestion>, val reads: Boolean, val failed: Boolean) {
    /** There is something to show: with nothing found the plane is free for what else there is to say. */
    val shows get() = rows.isNotEmpty() || reads || failed
}

/** What the word at the caret may mean, read from the chat and the workspace as it is asked for; none where it asks for nothing. */
@Composable
internal fun suggestions(room: ChatRoom, session: Session): Suggestions? {
    val field = room.writing.field
    val sought by remember(room) {
        derivedStateOf { if (field.selection.collapsed) sought(field.text.toString(), field.selection.start)?.takeIf { room.writing.shut?.at != it.from } else null }
    }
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
        // The rows stay as they are while the same word stands there, whatever the agent opens meanwhile.
        val rows = remember(room.paths, here.word) { room.paths?.mentioned(here.word, room.lately(session)).orEmpty().map(Suggestion::file) }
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
 * one sees there are more; or that the files are on their way, or did not come. */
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
        if (file) AtFirstLine(Type.row) { Glyph(if (one.value.endsWith('/')) G.Folder else G.FileText, tint = ink.muted, size = 18.dp.grown()) }
        // The name is whole wherever a line holds it; what it is about has the rest.
        Text(one.name, color = if (one.elsewhere) ink.muted else ink.text,
            style = if (file) Type.row else Type.code, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        val about = when { one.elsewhere -> t(R.string.slash_on_computer); file -> one.about; else -> said(one.about) }
        if (about.isNotEmpty()) Text(about, Modifier.weight(1f), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

private const val SHARE = .4f
private const val ROWS = 4.5f
/** More of either is found sooner by another letter than by scrolling. */
private const val FILES = 12
private const val COMMANDS = 60
/** How far back a conversation is looked through for the files it is about, and how many of them are enough. */
private const val LOOKED_THROUGH = 400
private const val LATELY = 24
private val READS = setOf("read", "edit")
private val SPACES = Regex("\\s+")
