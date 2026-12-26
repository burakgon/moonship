package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SaidAnswer
import com.bgnresearch.moonship.bridge.SaidConversation
import com.bgnresearch.moonship.bridge.SaidMessage
import com.bgnresearch.moonship.bridge.SearchedAgents
import com.bgnresearch.moonship.bridge.unknownThere
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/** What was said in a computer's conversations, found by the words typed: the computer looks, a moment after typing rests, and on while it has more of them
 * to read. An answer to words no longer typed is never shown. */
@Stable
internal class SaidSearch(question: Question? = null) {
    /** What is looked for, and over which connection. */
    data class Question(val words: String, val connection: Long) {
        /** One letter is in nearly all of them. */
        val asks get() = words.codePointCount(0, words.length) > 1
    }

    /** Why a computer did not look. */
    sealed interface Refusal {
        /** Its Moonship cannot yet. */
        data object Older : Refusal
        data class Told(val why: ResumeNote) : Refusal
    }

    var question by mutableStateOf(question)
        private set
    var found by mutableStateOf<List<SaidConversation>>(emptyList())
        private set
    /** How many of its conversations it read, of how many. */
    var read by mutableIntStateOf(0)
        private set
    var of by mutableIntStateOf(0)
        private set
    var agents by mutableStateOf<SearchedAgents?>(null)
        private set
    var refusal by mutableStateOf<Refusal?>(null)
        private set
    var looking by mutableStateOf(question?.asks == true)
        private set
    /** It has been looking for long enough to say so. */
    var slow by mutableStateOf(false)
        private set

    /** How many it read of how many, where it ended before the last of them: not for having found as many as are shown. */
    val short: Pair<Int, Int>? get() = if (!looking && read < of && found.size < MOST) read to of else null

    /** Looks for what is typed, until it is cancelled: words typed anew, or the sheet put away. [ask] has the computer look from a place in its conversations
     * on. */
    suspend fun look(next: Question, rest: Long = REST, ask: suspend (words: String, from: Int) -> SaidAnswer) {
        // The sheet is in sight again, with what it found.
        if (next == question && !looking && refusal == null) return
        question = next
        found = emptyList()
        read = 0
        of = 0
        agents = null
        refusal = null
        slow = false
        looking = next.asks
        if (!looking) return
        coroutineScope {
            val patience = launch {
                delay(rest + PATIENCE)
                slow = true
            }
            try {
                delay(rest)
                var from = 0
                var stuck = 0
                do {
                    val answer = ask(next.words, from)
                    ensureActive()
                    stuck = if (answer.read > from) 0 else stuck + 1
                    take(answer)
                    from = answer.read
                } while (read < of && found.size < MOST && stuck < TRIES)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                ensureActive()
                refusal = if ((error as? LinkException)?.unknownThere == true) Refusal.Older else Refusal.Told(error.unread())
            } finally {
                patience.cancel()
            }
        }
        looking = false
    }

    /** What it tells of the words [typed]: where it looked for others, as while the computer cannot be asked for these, no more than that they are not looked for
     * yet. */
    fun about(typed: String): SaidSearch {
        val words = typed.trim()
        return if (words == question?.words) this else SaidSearch(Question(words, question?.connection ?: 0))
    }

    /** Further down its list: what came before stays, and one that moved down as another was used is not told twice. */
    private fun take(answer: SaidAnswer) {
        val had = found.mapTo(HashSet()) { it.conversation.agent to it.conversation.id }
        found = found + answer.found.filter { it.conversation.agent to it.conversation.id !in had }
        // What could not be read before was not searched.
        val before = agents?.whole?.takeIf { read > 0 }
        agents = answer.agents?.let { now -> if (before == null) now else now.copy(whole = now.whole.filter { it in before }) }
        read = answer.read
        of = answer.of
    }

    private companion object {
        /** How long typing rests before the computer is asked, and how long it may then look before that is shown, in ms. */
        const val REST = 300L
        const val PATIENCE = 500L
        /** The most conversations found that are shown: it is asked no further. */
        const val MOST = 200
        /** How often in a row it may answer that it read no further before it is asked no more: one that had to list them first has the list the next time. */
        const val TRIES = 2
    }
}

/** What is said of a search in the conversations of the computer called `on`, a sentence each. */
internal object SaidWords {
    /** Where nothing was found: whose conversations were searched, whose only as chats had there, and what was not. One that ended early ([short]) may not have
     * come to an agent's. */
    fun searched(agents: SearchedAgents?, short: Pair<Int, Int>?, on: String, say: Words): List<String> = buildList {
        addAll(ended(short, on, say))
        if (agents != null && short == null && agents.whole.isNotEmpty()) add(say(R.string.said_searched, arrayOf(agents.whole.joinToString(", "))))
        if (agents != null && agents.chats.isNotEmpty()) add(say(R.string.said_not_in_terminals, arrayOf(listed(agents.chats, say))))
        addAll(lacking(agents, on, say))
    }

    /** What it did not search: what it did not come to, and what for want of something there. */
    fun leftOut(agents: SearchedAgents?, short: Pair<Int, Int>?, on: String, say: Words) = ended(short, on, say) + lacking(agents, on, say)

    private fun ended(short: Pair<Int, Int>?, on: String, say: Words) =
        if (short == null) emptyList() else listOf(say(R.string.said_ended, arrayOf<Any>(short.first, short.second, on)))

    private fun lacking(agents: SearchedAgents?, on: String, say: Words) = agents?.needs?.map { say(R.string.said_needs, arrayOf(it.agent, it.program, on)) }
        ?: listOf(say(R.string.said_fewer, arrayOf(on)))

    /** "Codex, Pi and Cline". */
    private fun listed(names: List<String>, say: Words) =
        if (names.size == 1) names.first() else say(R.string.task_and, arrayOf(names.dropLast(1).joinToString(", "), names.last()))
}

/** The line as a row shows it: of a long way to the first of the words looked for only its end, so that they are in sight; and where the words are in that. */
internal fun SaidMessage.shown(before: Int = 24): SaidMessage {
    val first = spots.minOfOrNull { it.first } ?: return this
    if (line.codePointCount(0, first) <= before) return this
    var from = line.offsetByCodePoints(first, -before)
    // From a whole word on, where one begins there.
    line.indexOf(' ', from).let { if (it in 0 until first) from = it + 1 }
    return copy(line = "…" + line.substring(from), spots = spots.map { it.first - from + 1..it.last - from + 1 })
}

@Composable
private fun sayings(): Words {
    val resources = LocalResources.current
    return { id, values -> resources.getString(id, *values) }
}

@Composable
private fun SaidSearch.Refusal.words(on: String) = when (this) {
    SaidSearch.Refusal.Older -> t(R.string.said_older, on)
    is SaidSearch.Refusal.Told -> why.words()
}

/** Another Moonship on the computer would search more. */
private val SaidSearch.older get() = if (refusal != null) refusal == SaidSearch.Refusal.Older else question?.asks == true && agents?.needs == null

/** Under what was found: that the computer still looks, or that it did not look through all, and why. [update] leads to where its Moonship is brought up to date. */
@Composable
internal fun SaidFoot(said: SaidSearch, on: String, update: () -> Unit = {}) {
    val place = Modifier.fillMaxWidth().padding(horizontal = Measure.margin, vertical = 14.dp)
    if (said.looking) {
        if (said.slow) SaidProgress(said, place)
        return
    }
    val unread = said.refusal?.let { listOf(it.words(on)) } ?: if (said.question?.asks == true) SaidWords.leftOut(said.agents, said.short, on, sayings()) else emptyList()
    if (unread.isEmpty()) return
    Column(place) {
        Column(Modifier.semantics(mergeDescendants = true) {}.tagged("said-unread"), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            NameText(t(R.string.said_not_all), color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Medium))
            for (line in unread) NameText(line, color = ink.muted, style = Type.second)
        }
        if (said.older) WordButton(t(R.string.updates_way), UPDATE_TAG, press = update)
    }
}

/** The computer looks, and how far it is where it has told. */
@Composable
private fun SaidProgress(said: SaidSearch, modifier: Modifier = Modifier) =
    Row(modifier.semantics(mergeDescendants = true) {}.tagged("said-looking"), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TurningRing(size = 18.dp.grown(), tint = ink.muted)
        NameText(if (said.read > 0) t(R.string.said_read, said.read, said.of) else t(R.string.said_looking), color = ink.muted,
            style = Type.second.copy(fontFeatureSettings = "tnum"))
    }

/** In place of a list with no rows: nothing was found, and where that was looked for, or how far the computer came. */
@Composable
internal fun NothingSaid(said: SaidSearch, on: String, update: () -> Unit = {}) {
    if (said.looking) {
        if (said.slow) Box(Modifier.fillMaxSize(), Alignment.Center) { SaidProgress(said) }
        return
    }
    val lines = said.refusal?.let { listOf(it.words(on)) } ?: SaidWords.searched(said.agents, said.short, on, sayings())
    // What was not read may have it.
    PlaceState(PlaceState.Empty, on, tag = "said-nothing", failed = "",
        empty = PlaceWords(t(if (said.short == null) R.string.said_nothing else R.string.said_not_all), lines.firstOrNull(), if (said.older) t(R.string.updates_way) else null, G.Search,
            more = lines.drop(1), run = update))
}
