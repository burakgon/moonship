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
import com.bgnresearch.moonship.kit.Brand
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

/** What is being looked for while one types: a command, by the [word] the field begins with or by one [within] the words, or by what follows an "@" a file of the workspace and what else goes by a
 * name. After a ":" it is a [skill], whose words go into the message. What is chosen takes the place of the words [from] … [to]. */
internal data class Sought(val file: Boolean, val from: Int, val to: Int, val word: String, val within: Boolean = false, val skill: Boolean = false)

/** By the word the [caret] stands in. A name after an "@" goes on past its blanks as long as anything is called so, which [goesOn] tells of the words of it that are finished. */
internal fun sought(text: String, caret: Int, goesOn: (String) -> Boolean = { false }): Sought? {
    val first = text.indexOfFirst(Char::isWhitespace).let { if (it < 0) text.length else it }
    if (text.startsWith('/') && caret in 1..first) return Sought(false, 0, first, text.substring(0, first))
    val here = caret.coerceIn(0, text.length)
    val end = (here until text.length).firstOrNull { text[it].isWhitespace() } ?: text.length
    val start = text.substring(0, here).indexOfLast(Char::isWhitespace) + 1
    if (start in 1 until here && text[start] == '/') return Sought(false, start, end, text.substring(start, here), within = true).takeIf { end == here && it.word.drop(1).all { letter -> letter.isLetterOrDigit() || letter in "-_:." } }
    val at = text.lastIndexOf('@', here - 1)
    val word = if (at < 0 || at > 0 && !text[at - 1].let { it.isWhitespace() || it in PieceNames.OPENS }) null else nameWritten(text, at, here)?.removePrefix("\"")
    if (word == null || word.any(Char::isWhitespace) && !goesOn(finished(word))) return soughtSkill(text, start, here, end)
    return Sought(true, at, end, word)
}

/** The word at the caret where a ":" begins it and a letter of a name follows: a face, a time and what goes on behind the caret are none. */
private fun soughtSkill(text: String, start: Int, here: Int, end: Int): Sought? {
    if (end != here || here - start < 2 || text[start] != ':' || !text[start + 1].isLetterOrDigit()) return null
    val word = text.substring(start, here)
    return Sought(false, start, end, word, skill = true).takeIf { word.drop(1).all { it.isLetterOrDigit() || it in "-_:." } }
}

/** The files of a workspace that a field offers after "@", and the folders they are in, each by its path with a "/" at its end. Each stands beside itself as every
 * search of the app compares names ([fileFold]), made once as the list comes and not at each letter. */
internal class NamedFiles private constructor(private val all: List<Named>, private val there: Set<String>) : AbstractList<String>() {
    private class Named(val path: String) {
        val folded = path.fileFold()
        /** Where its own name begins in that. */
        val name = nameIn(folded)

        /** Whether it has these letters somewhere. */
        fun has(typed: String) = typed in folded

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
                typed.length > 2 && inOrder(typed, if ('/' in typed) 0 else name) -> LETTERS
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
    override fun contains(element: String) = element in there

    /** Whether what [path] names is a folder; null where nothing is called so. A folder is meant with its "/" and without. */
    fun holds(path: String): Boolean? = if (path.isEmpty()) null else if (path in there) path.endsWith('/') else if ("$path/" in there) true else null

    fun mentioned(word: String, lately: List<String> = emptyList(), most: Int = MOST): List<String> = ranked(word, lately, most).map { it.second }

    /** Whether a name goes on from the words that are [finished] of it. */
    fun goOn(finished: String): Boolean = finished.fileFold().let { words -> all.any { it.has(words) } }

    /** The first of those that [word] may mean, however it is written: what is called so, then names that begin so, names that have it, what lies in such a folder,
     * and names that have its [LETTERS] in their order. Among each those used [lately] are first, the newest before the others. */
    fun ranked(word: String, lately: List<String> = emptyList(), most: Int = MOST): List<Pair<Int, String>> {
        val typed = word.fileFold()
        val places = lately.withIndex().reversed().associate { (at, path) -> path to at }
        val used = List(RANKS) { ArrayList<Pair<Int, String>>() }
        val found = List(RANKS) { ArrayList<String>() }
        for (one in all) {
            val rank = one.rank(typed) ?: continue
            val at = places[one.path]
            if (at != null) used[rank] += at to one.path else if (found[rank].size < most) found[rank] += one.path
        }
        return (0 until RANKS).flatMap { rank -> (used[rank].sortedBy { it.first }.map { it.second } + found[rank]).map { rank to it } }.take(most)
    }

    companion object {
        /** The last rank: such a name only has the letters in their order. */
        const val LETTERS = 4
        private const val RANKS = 5
        /** More of them is found sooner by another letter than by scrolling. */
        const val MOST = 12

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
            val all = paths.toSet() + folders
            return NamedFiles(all.sortedWith(compareBy({ it.startsWith("../") }, { it.endsWith('/') }, { it.length }, { it })).map(::Named), all)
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
        if (item.kind == "user") used += namesIn(item.text).asReversed()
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
    val before = text.substring(0, sought.from) + chosen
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
internal class Suggestion(val value: String, val about: String, val command: Slash? = null, val elsewhere: Boolean = false, val name: String = value,
    /** What stands in the words for it. */
    val puts: String = value,
    val kind: Kind = Kind.Command,
    /** The conversation it is, with when that was used last. */
    val talk: OtherTalk? = null,
    /** Where a skill lies whose words go into the message. */
    val path: String? = null) {
    enum class Kind { Command, File, Folder, Talk, Project, Agent }

    companion object {
        fun file(path: String) = NamedFiles.parts(path).let { (name, folder) -> Suggestion(path, folder, name = name, puts = namedAt(path), kind = if (path.endsWith('/')) Kind.Folder else Kind.File) }
        fun talk(one: OtherTalk) = one.reached.let { Suggestion("talk/${it.agent}/${it.session}", visibleText(one.project), name = it.name, puts = it.words, kind = Kind.Talk, talk = one) }
        fun project(name: String, folder: String) = Suggestion("project/$folder", folder, name = visibleText(name), puts = namedAt(folder), kind = Kind.Project)
        fun agent(one: Reached) = Suggestion("agent/${one.agent}", "", name = one.name, puts = one.words, kind = Kind.Agent)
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
    val others by remember(room, session) { derivedStateOf { room.host.otherNames(session.id, room.host.projects.listing.workspace(session.id)?.root) } }
    val sought by remember(room) {
        derivedStateOf {
            val (text, chosen) = field.text.toString() to field.selection
            // What stands there as one thing already is looked for no more.
            if (!chosen.collapsed) null else sought(text, chosen.start) { words -> others.goOn(words) || room.paths?.goOn(words) ?: room.readsPaths }
                ?.takeIf { room.writing.shut?.at != it.from && !room.writing.pieces.stands(text, chosen.start, it.from) }
        }
    }
    val here = sought
    val file = here?.file == true
    // Another conversation goes on here with an agent and a folder of its own.
    val chat = room.hello?.chat
    LaunchedEffect(file, room.connected, chat) { if (file) room.readPaths(session) }
    LaunchedEffect(file, room.host.connectionId) { if (file) room.host.conversations.freshen() }
    if (here == null) return null
    if (file) {
        // The rows stay as they are while the same word stands there, whatever the agent opens meanwhile.
        val rows = remember(room.paths, here.word, others) { named(room.paths, here.word, room.lately(session), others) }
        // The files stand first: the others come under them.
        val reads = room.readsPaths && room.paths == null
        return Suggestions(here, if (reads) emptyList() else rows, reads, failed = room.pathsFailed && room.paths == null && rows.isEmpty())
    }
    val resources = LocalResources.current
    val rows = remember(room.commands, room.hello, room.state, here, resources) {
        val agent = room.hello?.agent.orEmpty()
        val commands = room.commands.orEmpty()
        if (here.skill) return@remember Slash.skills(commands, here.word).map { (name, about, path) -> Suggestion(name, about, path = path) }
        val all = if (here.within) Slash.within(commands, agent, room.state, here.word) { resources.getString(it) } else Slash.offered(commands, agent, room.state, here.word) { resources.getString(it) }
        all.take(COMMANDS).map { (name, about, own) -> Suggestion(name, if (about == Slash.COMPUTER_ONLY) "" else about, own, about == Slash.COMPUTER_ONLY) }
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
        items(all.rows, key = { it.value }) { one -> SuggestionRow(one, row) { choose(one) } }
    }
}

@Composable
private fun SuggestionRow(one: Suggestion, high: Dp, choose: () -> Unit) {
    val command = one.kind == Suggestion.Kind.Command
    val size = 18.dp.grown()
    Row(Modifier.fillMaxWidth().heightIn(min = high).clickable(enabled = !one.elsewhere, role = Role.Button, onClick = choose)
        .testTag("suggest-${one.value}").padding(horizontal = Measure.inset, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        when (one.kind) {
            Suggestion.Kind.Command -> Unit
            Suggestion.Kind.File -> AtFirstLine(Type.row) { Glyph(G.FileText, tint = ink.muted, size = size) }
            Suggestion.Kind.Folder, Suggestion.Kind.Project -> AtFirstLine(Type.row) { Glyph(G.Folder, tint = ink.muted, size = size) }
            Suggestion.Kind.Talk -> AtFirstLine(Type.row) { AgentMark(one.talk?.reached?.agent.orEmpty(), size, ink.muted) }
            Suggestion.Kind.Agent -> AtFirstLine(Type.row) { AgentMark(one.value.substringAfter('/').substringBefore('@'), size, ink.muted) }
        }
        // What is no file says at its end what it is, and a conversation when it was used last: that is never cut, and the name has what it is about give way first.
        val end = when (one.kind) {
            Suggestion.Kind.Talk -> one.talk?.let { if (it.open) t(R.string.resume_open) else agoShort(it.used / 1000, minutes()) }
            Suggestion.Kind.Project -> t(R.string.start_folder_project)
            Suggestion.Kind.Agent -> t(R.string.about_agent)
            else -> null
        }
        val about = when { one.elsewhere -> t(R.string.slash_on_computer); command -> said(one.about); else -> one.about }
        if (end == null) {
            // The name is whole wherever a line holds it; what it is about has the rest.
            Text(one.name, color = if (one.elsewhere) ink.muted else ink.text,
                style = if (command) Type.code else Type.row, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            if (about.isNotEmpty()) Text(about, Modifier.weight(1f), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
        } else {
            NameAndAbout(one.name, about, Modifier.weight(1f))
            Text(end, color = if (one.talk?.open == true) Brand.word else ink.quiet, style = Type.second, maxLines = 1, softWrap = false)
        }
    }
}

/** A name, and [about] behind it in the room that leaves. */
@Composable
private fun NameAndAbout(name: String, about: String, modifier: Modifier) = Row(modifier, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    Text(name, color = ink.text, style = Type.row, maxLines = 1, overflow = TextOverflow.Ellipsis)
    if (about.isNotEmpty()) Text(about, Modifier.weight(1f), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
}

private const val SHARE = .4f
private const val ROWS = 4.5f
/** More of them is found sooner by another letter than by scrolling. */
private const val COMMANDS = 60
/** How far back a conversation is looked through for the files it is about, and how many of them are enough. */
private const val LOOKED_THROUGH = 400
private const val LATELY = 24
private val READS = setOf("read", "edit")

