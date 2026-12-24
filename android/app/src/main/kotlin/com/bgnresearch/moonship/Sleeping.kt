package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Lost
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.SleepTold
import com.bgnresearch.moonship.bridge.sleep
import com.bgnresearch.moonship.bridge.wake
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Notices
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/* Agents asleep. Their computer puts them to sleep and wakes them, and tells with each agent how it stands ([Sleep]). Here is what this phone offers for them,
 * what it asks where one would lose something by it, and what it says came of it. */

/** What can be done now with some agents. */
internal sealed interface SleepOffer {
    /** These can be put to sleep. One [alone] is asked about where it would lose something; of several such a one stays awake. */
    data class Put(val ids: List<Int>, val alone: Boolean) : SleepOffer
    data class Wake(val ids: List<Int>) : SleepOffer
    /** None of them can now: why the first cannot, in its computer's words. */
    data class Not(val why: String) : SleepOffer
    /** They are on their way back already. */
    data object Wakes : SleepOffer

    companion object {
        /** Of the agents of [all]; none where none of them can ever be put to sleep. */
        fun of(all: List<Facts>): SleepOffer? {
            val known = all.filter { it.sleep != Sleep.None }
            val can = known.filter { it.sleep == Sleep.Can }.map { it.id }
            val asleep = known.filter { it.sleep == Sleep.Asleep || it.sleep == Sleep.NotWoken }.map { it.id }
            return when {
                known.isEmpty() -> null
                can.isNotEmpty() -> Put(can, alone = known.size == 1)
                asleep.isNotEmpty() -> Wake(asleep)
                else -> known.firstOrNull { it.sleep == Sleep.NotNow }?.let { Not(it.sleepSays) } ?: Wakes
            }
        }
    }
}

/** "Put to Sleep", or "Wake" where they sleep, last in the [group] over what closes or takes away. What cannot be done now is off, with why under it; where
 * it never can there is no row. */
internal fun MenuRows.sleepRow(group: MenuGroup, offer: SleepOffer?, say: (String) -> String, act: (SleepOffer) -> Unit) {
    val off = when (offer) {
        is SleepOffer.Not -> say(offer.why)
        SleepOffer.Wakes -> t(R.string.sleep_waking)
        else -> null
    }
    when (offer) {
        null -> {}
        is SleepOffer.Put, is SleepOffer.Not -> group.item(t(R.string.sleep_put), G.Moon, "agent-sleep", off, enabled = off == null) { act(offer) }
        is SleepOffer.Wake, SleepOffer.Wakes -> group.item(t(R.string.sleep_wake), G.Sun, "agent-wake", off, enabled = off == null) { act(offer) }
    }
}

/** What came of it, as the person is told: [undo] are the ones that sleep now, which a press wakes again. */
internal class SleepNews(val said: List<Say>, val undo: List<Int> = emptyList(), val failed: Boolean = false) {
    companion object {
        /** The computer's reasons that are told of several too, for somebody has to do something about it. */
        private val TOLD = listOf("There is no room to keep its screen. It stays awake.", "There was no time left for it. It stays awake.")

        /** What is said after the rest, of several. */
        fun after(told: SleepTold, alone: Boolean) = if (alone) null else TOLD.firstOrNull { it in told.stays.values }?.let(Say::theirs)

        /** Of one [alone] it is said why it stays awake; of several only how many do, as they would lose something: the list shows who began to work.
         * [name] is the one that sleeps, where that is one. */
        fun of(told: SleepTold, alone: Boolean, name: String, locale: Locale): SleepNews {
            val stay = told.asks.size.takeIf { it > 0 }?.let { Say.some(R.plurals.sleep_stay, it) }
            val slept = told.slept.keys.toList()
            if (slept.isEmpty()) return told.stays.values.firstOrNull()?.takeIf { alone }?.let { SleepNews(listOf(why(it)), failed = true) }
                ?: SleepNews(listOf(stay ?: Say.of(R.string.sleep_nobody)))
            val who = if (slept.size == 1) Say.of(R.string.sleep_slept, name) else Say.some(R.plurals.sleep_slept_agents, slept.size)
            return SleepNews(listOfNotNull(who, memory(told.slept.values.sum(), locale)?.let { Say.of(R.string.sleep_freed, it) }, stay), slept)
        }

        /** Why one stays awake, as a sentence: a menu's row has two words for it. */
        private fun why(words: String) = when (words) {
            "Working" -> Say.of(R.string.sleep_stays_working)
            "Asks You" -> Say.of(R.string.sleep_stays_asks)
            "Stopped" -> Say.of(R.string.sleep_stays_stopped)
            "Goes On Later" -> Say.of(R.string.sleep_stays_later)
            "Has a Helper" -> Say.of(R.string.sleep_stays_helper)
            "Waking…" -> Say.of(R.string.sleep_stays_waking)
            else -> Say.theirs(words)
        }

        /** So much memory as a person reads it, by 1024 as the systems count it: 640 MB, 1.8 GB. None of so little that it is not worth a word. */
        fun memory(bytes: Long, locale: Locale): String? {
            val mb = bytes / (1024.0 * 1024)
            val tens = (mb / 10).roundToInt() * 10
            return when {
                mb < 50 -> null
                tens < 1000 -> "$tens MB"
                else -> (mb / 1024 * 10).roundToInt().let { if (it % 10 == 0) "${it / 10} GB" else String.format(locale, "%.1f GB", it / 10.0) }
            }
        }
    }
}

/** What the question says is lost, of the agent called [name]. */
internal fun Lost.line(name: String): Say = when (kind) {
    Lost.Kind.Typed -> Say.of(R.string.sleep_typed, name)
    Lost.Kind.Runs -> if (names.isEmpty()) Say.some(R.plurals.sleep_commands, count.coerceAtLeast(1)) else {
        val all = names.map(::visibleText)
        val said: Any = when (all.size) {
            1 -> all[0]
            2, 3 -> Say.of(R.string.sleep_two, all.dropLast(1).joinToString(", "), all.last())
            else -> Say.of(R.string.sleep_many, all.take(2).joinToString(", "), all.size - 2)
        }
        Say.some(R.plurals.sleep_runs, all.size, said)
    }
    Lost.Kind.Loop -> Say.of(R.string.sleep_loop)
    Lost.Kind.Later -> Say.of(R.string.sleep_later)
    Lost.Kind.Words -> Say.of(R.string.sleep_words, visibleText(names.joinToString(" ")))
    Lost.Kind.Unseen -> Say.of(R.string.sleep_unseen)
    Lost.Kind.Mode -> Say.of(R.string.sleep_mode)
}

/** An agent would lose [lost] if it were put to sleep: all that was found until now, each of which the person is told once. */
internal class Losing(spot: Fleet.Spot, host: Computer, val id: Int, val name: String, val lost: List<Lost>, val ofList: Boolean) : RowQuestion(spot, host)

/** Puts agents of one computer to sleep and wakes them. */
internal class SleepBook(private val host: Computer) {
    class Putting(val words: Say)

    /** What has been on its way to sleep for longer than a moment. */
    val putting = mutableStateListOf<Putting>()
    // An answer counts too where the app is out of sight by then.
    private val directory = ProjectDirectory(host::answerTo)

    /** None while the computer is away. */
    fun offer(terminals: List<Int>) =
        if (host.interactive) SleepOffer.of(terminals.mapNotNull { host.sessions[it] }.filterNot { it.closing }.map { it.facts }) else null

    /** Its agents that can be put to sleep, but the one in front: somebody is about to say something to it. None where its Moonship knows no sleep, or
     * is away. */
    fun quiet(fleet: Fleet): List<Int>? {
        val known = host.sessions.values.filter { host.interactive && !it.closing && it.facts.sleep != Sleep.None }.ifEmpty { return null }
        val front = host.selected.takeIf { fleet.selected === host }
        return known.filter { it.facts.sleep == Sleep.Can && it.id != front }.map { it.id }
    }

    /** [ofList]: it was asked in the list, and is told there. */
    fun act(fleet: Fleet, offer: SleepOffer, ofList: Boolean) = when (offer) {
        is SleepOffer.Put -> put(fleet, offer.ids, offer.alone, ofList)
        is SleepOffer.Wake -> wake(offer.ids, ofList)
        else -> {}
    }

    /** Puts agents to sleep. Of one [alone] that would lose something the person is asked first; [lost] is what they were told of. */
    fun put(fleet: Fleet, ids: List<Int>, alone: Boolean, ofList: Boolean, lost: List<Lost> = emptyList()) {
        val spot = fleet.spot
        fun name(id: Int) = host.sessions[id]?.let { visibleText(it.tabTitle) }.orEmpty()
        val names = ids.associateWith(::name)
        val going = Putting(if (ids.size == 1) Say.of(R.string.sleep_putting, names.values.first()) else Say.of(R.string.sleep_putting_agents, ids.size))
        host.scope.launch {
            val slow = launch {
                delay(SAY_AFTER)
                putting += going
                try { awaitCancellation() } finally { putting -= going }
            }
            val told = try {
                directory.sleep(ids, lost.map { it.kind }.toSet())
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                return@launch refused(error, ofList)
            } finally {
                slow.cancel()
            }
            val more = told.asks[ids.first()]
            // Who went on to something else meanwhile is told that it stays awake, and not asked there.
            if (alone && told.slept.isEmpty() && more != null && fleet.spot == spot && ListFoot.free) {
                ListFoot.losing = Losing(spot, host, ids.first(), names.getValue(ids.first()), lost + more, ofList)
                return@launch
            }
            val news = SleepNews.of(told, alone, names[told.slept.keys.firstOrNull()].orEmpty(), host.app.resources.configuration.locales[0])
            if (news.undo.isEmpty()) tell(news.said, news.failed, ofList) else tell(news.said, news.failed, ofList, rests(news.undo)) { wake(news.undo, ofList) }
            SleepNews.after(told, alone)?.let { why ->
                snapshotFlow { ListFoot.note }.first { it == null }
                tell(listOf(why), failed = true, ofList)
            }
        }
    }

    /** Wakes agents. That they wake shows at once, before their computer says so. */
    fun wake(ids: List<Int>, ofList: Boolean) {
        val called = ids.filter { host.facts[it]?.sleep != Sleep.Waking }
        if (called.isEmpty()) return
        // One that woke meanwhile stays as it is.
        val slept = called.mapNotNull(host.facts::get).filter { it.sleep == Sleep.Asleep || it.sleep == Sleep.NotWoken }
        for (facts in slept) host.facts[facts.id] = facts.copy(sleep = Sleep.Waking, sleepSays = "")
        host.scope.launch {
            try {
                directory.wake(called)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // They sleep as they did, unless their computer told something else meanwhile.
                for (facts in slept) if (host.facts[facts.id]?.sleep == Sleep.Waking) host.facts[facts.id] = facts
                refused(error, ofList)
            }
        }
    }

    /** What the computer says of an agent, in this phone's language where the app knows it. */
    fun say(words: String): String = EngineWords.of(host.app, host.app.resources.configuration.locales[0].language)?.sentences(words) ?: words

    private fun refused(error: Exception, ofList: Boolean) =
        tell(listOf(error.remoteWords()?.let(Say::theirs) ?: Say.of(error.failure().message())), failed = true, ofList)

    private fun tell(said: List<Say>, failed: Boolean, ofList: Boolean, still: () -> Boolean = { true }, undo: (() -> Unit)? = null) =
        ListFoot.say(said.joinToString(" ") { it.theirs?.let(::say) ?: it.words(host.app.resources) }, undo, failed, ofList, still)

    /** Whether one of [ids] still sleeps. That they do is told by itself, a moment before or after the answer. */
    private fun rests(ids: List<Int>): () -> Boolean {
        var began = false
        return {
            val sleeps = ids.any { host.facts[it]?.sleep == Sleep.Asleep }
            began = began || sleeps
            sleeps || !began
        }
    }

    private companion object {
        /** After how long without an answer it is said what goes on. */
        const val SAY_AFTER = 500L
    }
}

/** A key pressed in the Terminal of an agent that sleeps. */
internal enum class SleepersKey {
    /** Alone and not held down since before: it wakes the agent. */
    Return,
    Other,
    /** A key that goes up again, or goes on being held, is told of by some programs' wish. */
    LetGo;

    companion object {
        /** By what the screen makes of the key: a program can have had its keys told by their numbers, with what was held beside them and
         * whether they went down. */
        fun of(bytes: ByteArray): SleepersKey {
            val text = bytes.decodeToString()
            if (text == "\r" || text == "\n") return Return
            val keys = KEY.findAll(text).toList()
            if (keys.isEmpty() || keys.sumOf { it.value.length } != text.length) return Other
            val (code, held, event, end) = keys.firstOrNull { it.groupValues[3] !in setOf("2", "3") }?.destructured ?: return LetGo
            // What is locked, as Caps Lock is, is not held.
            val alone = ((held.toIntOrNull() ?: 1) - 1) and 0x3f == 0
            return if (end == "u" && code in RETURNS && alone && event != "2") Return else Other
        }

        private val KEY = Regex("\u001b\\[(\\d*)[\\d:]*(?:;(\\d*)(?::(\\d+))?)?[\\d:;]*([A-Za-z~])")
        /** Its own, and the one of the numbers' block. */
        private val RETURNS = setOf("13", "57414")
    }
}

/** How much is still seen of the last screen of an agent that sleeps. */
internal const val SLEEPS = .45f

/** Asks before an agent loses something by its sleep: what that is, and nothing else. */
@Composable
internal fun LosingQuestion(fleet: Fleet, ask: Losing, over: () -> Unit) = AskBeside(t(R.string.sleep_ask, ask.name), listOf(Answer(t(R.string.sleep_put), "sleep-put") {
    ask.host.sleeping.put(fleet, listOf(ask.id), alone = true, ask.ofList, ask.lost)
}), over, "sleep-ask", ask.lost.map { said(it.line(ask.name)) })

/** Says in the app's one line what is on its way to sleep, until it is there. */
@Composable
internal fun FallingAsleep(host: Computer, notices: Notices) {
    for (one in host.sleeping.putting) key(one) {
        val words = said(one.words)
        DisposableEffect(one, notices) {
            val notice = Notice(words, tag = "sleep-putting")
            notices.say(notice)
            onDispose { notices.drop(notice) }
        }
    }
}
