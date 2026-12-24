package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** How an agent stands with sleep, in the order of the numbers its computer tells it by. A sleeper has no program: its tab, its last
 * screen and its conversation are kept. */
enum class Sleep {
    /** Nothing is told of it: a shell, a chat, a Helper, an agent that opens no conversation again, a computer that puts none to sleep. */
    None,
    /** Quiet: it can be put to sleep. */
    Can,
    /** Asleep, with what it said last. */
    Asleep,
    Waking,
    /** It did not wake, with why, and sleeps on. */
    NotWoken,
    /** Awake, and not to be put to sleep as it is, with why. */
    NotNow;

    /** Its program does not run: what is typed goes nowhere until it is awake. */
    val off get() = this == Asleep || this == Waking || this == NotWoken

    companion object {
        /** A state that only a later computer has is none this phone could say. */
        internal fun of(told: Int) = entries.getOrElse(told) { None }
        /** What is said with an agent that waits for the person, whose question needs the place of those words. */
        internal const val ASKS = "Asks You"
    }
}

/** What would be lost if an agent were put to sleep: named to the person before. */
data class Lost(val kind: Kind, val names: List<String> = emptyList(), val count: Int = 0) {
    enum class Kind(internal val word: String) {
        /** Words at its prompt, not sent. */
        Typed("typed"),
        /** Programs it started that still run: their names, or how many. */
        Runs("runs"),
        /** A loop that sets its own pace. */
        Loop("loop"),
        /** Tasks for set times: those it sleeps through do not come. */
        Later("later"),
        /** Words it was started with that it cannot be given again. */
        Words("words"),
        /** Nobody can tell whether words stand at its prompt. */
        Unseen("unseen"),
        /** Nobody can tell its model, its effort or its mode, which it forgets. */
        Mode("mode"),
    }

    companion object {
        /** A kind only a later computer knows cannot be named here either. */
        internal fun read(told: JSONObject): Lost? {
            val kind = Kind.entries.firstOrNull { it.word == told.opt("kind") } ?: return null
            val names = told.optJSONArray("names") ?: JSONArray()
            return Lost(kind, List(names.length()) { names.opt(it) as? String ?: "" }.filter(String::isNotEmpty), told.optInt("count", 0).coerceAtLeast(0))
        }
    }
}

/** What came of putting agents to sleep, each by its Terminal: which sleep now, with how many bytes their programs held; which would lose
 * something the person was not told of, and so stay awake; and which stay awake whatever is said, with why. */
class SleepTold(val slept: Map<Int, Long>, val asks: Map<Int, List<Lost>>, val stays: Map<Int, String>)

/** Puts agents to sleep that are quiet and would lose nothing but the kinds of [knowing], which the person was told of. */
suspend fun ProjectDirectory.sleep(ids: List<Int>, knowing: Set<Lost.Kind> = emptySet()): SleepTold {
    val told = if (knowing.isEmpty()) emptyArray() else arrayOf("knowing", knowing.sorted().joinToString(",") { it.word })
    return read("sleep", ids.words(), *told) {
        SleepTold(
            each("slept") { optLong("freed", 0).coerceAtLeast(0) },
            each("asks") { getJSONArray("lost").let { lost -> List(lost.length()) { Lost.read(lost.getJSONObject(it)) }.filterNotNull() } },
            each("stays") { getString("why") })
    }
}

/** Wakes agents, each in its own conversation. How each comes back is told with it. */
suspend fun ProjectDirectory.wake(ids: List<Int>) = read("wake", ids.words()) {}

private fun List<Int>.words(): String {
    verify(isNotEmpty() && all { it > 0 })
    return joinToString(",")
}

private fun <T> JSONObject.each(name: String, read: JSONObject.() -> T): Map<Int, T> {
    val rows = getJSONArray(name)
    return List(rows.length()) { rows.getJSONObject(it) }.associate { it.getInt("id") to it.read() }
}
