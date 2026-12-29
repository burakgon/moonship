package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** An agent as it is set up on a computer (0.25): `claude`, Claude Code as it is installed, or `claude@work`, with a home,
 * arguments, a model and an effort of its own. Where its program and home are is the computer's alone: not kept here. */
data class AgentProfile(
    val id: String,
    /** The agent's program as the app knows it: claude, codex, agy, pi, opencode. */
    val agent: String,
    /** What people read: "Claude Code", "Claude Code · Work". */
    val title: String = AgentProgram.named(agent)?.label ?: agent,
    val name: String = "",
    val arguments: String = "",
    val model: String = "",
    val effort: String = "",
    /** The profile whose sign-in folder this one uses (0.27): itself where the computer does not say. */
    val signIn: String = id,
    /** The first profile this one is one plan reading with (0.27): rings and meters of two profiles with one [usageOf] are
     * one reading. Itself where the computer does not say. */
    val usageOf: String = id,
    /** The profile that starts in its place while its plan is used up (0.29); none where it names none. */
    val fallback: String = "",
    /** Left out of the pickers (0.29); its Terminals and chats stay. */
    val hidden: Boolean = false,
    /** Its colour in the pickers and on its rows (0.29): blue, orange, purple, teal, red, green, pink or yellow; none. */
    val colour: String = "",
    /** The home and the program of its own, as written, where it has them: what they allow is theirs to decide (0.29). */
    val ownHome: String = "",
    val ownProgram: String = "",
    /** The names of the variables it starts its agent with, as the computer tells them; never their values. */
    val variables: List<String> = emptyList(),
) {
    val program get() = AgentProgram.named(agent)!!
    /** What follows the `@` of its id: none for the agent as it is. */
    val slug get() = id.substringAfter('@', "")

    companion object {
        val COLOURS = listOf("blue", "orange", "purple", "teal", "red", "green", "pink", "yellow")

        /** One profile as the computer writes it; none where it is not whole or of an agent this app does not know. Members
         * not known here are left unread. */
        fun of(item: Any?): AgentProfile? {
            val json = item as? JSONObject ?: return null
            fun text(key: String) = json.opt(key) as? String ?: ""
            val agent = text("agent")
            val id = text("id")
            val program = AgentProgram.named(agent) ?: return null
            val own = id == agent || id.startsWith("$agent@") && id.length > agent.length + 1
            if (!own || id.toByteArray().size > 256 || id.any { it.isWhitespace() || it.isISOControl() }) return null
            val title = text("title").takeIf { it.safeLabel(512) } ?: program.label
            // Another profile's id, of the same agent; anything else is read as the profile's own.
            fun named(key: String) = text(key).takeIf { (it == agent || it.startsWith("$agent@")) && it.safeLabel(256) &&
                it.none { c -> c.isWhitespace() } } ?: id
            // Any profile of the computer's, of another agent too; itself is none.
            val fallback = text("fallback").takeIf { it != id && it.safeLabel(256) && it.none { c -> c.isWhitespace() } }.orEmpty()
            return AgentProfile(id, agent, title, text("name"), text("arguments"), text("model"), text("effort"), named("signIn"), named("usageOf"),
                fallback, json.opt("hidden") == true, text("colour").takeIf { it in COLOURS }.orEmpty(),
                text("home").takeIf { it.safeLabel(4096) }.orEmpty(), text("program").takeIf { it.safeLabel(4096) }.orEmpty(),
                (json.opt("environment") as? JSONArray)?.let { names ->
                    (0 until minOf(names.length(), 64)).mapNotNull { (names.opt(it) as? String)?.takeIf { name -> name.safeLabel(256) } }
                }.orEmpty())
        }

        /** The profiles of a list, each read alone: one that cannot be read is left out, and so is a second of one id. */
        fun list(array: JSONArray?): List<AgentProfile> {
            if (array == null) return emptyList()
            val seen = HashSet<String>()
            return (0 until minOf(array.length(), 256)).mapNotNull { of(array.opt(it)) }.filter { seen.add(it.id) }
        }

        /** The profiles of an answer to `profiles` (tag 62); none where it has none. */
        fun answer(text: String): List<AgentProfile>? = try {
            (boundedJson(text.encodeToByteArray(), 4 * MIB) as? JSONObject)?.optJSONArray("profiles")?.let(::list)
        } catch (_: Exception) {
            null
        }
    }
}

/** One window of a plan: how much of it is used, in percent, and when it starts anew, by the computer's reading. */
data class PlanWindow(
    val kind: Kind,
    /** What it is for, where it is not the whole plan: "Fable". */
    val scope: String,
    val used: Double,
    /** When it starts anew, in seconds since 1970; none where not named. */
    val resets: Long?,
    /** It is the one that holds starts back now. */
    val binds: Boolean,
) {
    enum class Kind { FiveHours, Week, Month, Other }

    /** What is left, as the window's card rounds it: down. */
    val left get() = kotlin.math.floor(100 - used).toInt().coerceIn(0, 100)
    val usedUp get() = used >= 100
}

/** What the plan behind a profile has left, as its computer read it (`Request.usage`, tag 64). */
data class PlanReading(
    val plan: String = "",
    val windows: List<PlanWindow> = emptyList(),
    /** The window to show beside a start of the profile. */
    val show: Int? = null,
    val problem: Problem? = null,
    /** When the computer read it, by its own clock, in seconds since 1970; none where it does not say. */
    val read: Long? = null,
    /** Who is signed in there, by the address, where the agent's program told it. */
    val who: String = "",
) {
    /** Signed out; an agent that tells no limits (Pi and OpenCode run on a key of their own); or any other. */
    enum class Problem { SignedOut, Unsupported, Other }

    val shown get() = show?.let(windows::getOrNull)

    /** The windows as the options show them: the row's first. */
    val ordered get() = shown?.let { first -> listOf(first) + windows.filterIndexed { at, _ -> at != show } } ?: windows

    companion object {
        /** A reading, or none where the text is none: kinds and members not known here are read as well as they can be,
         * and never break it. */
        fun of(text: String): PlanReading? {
            val json = try {
                boundedJson(text.encodeToByteArray(), MIB) as? JSONObject
            } catch (_: Exception) {
                null
            } ?: return null
            val read = (json.opt("read") as? Number)?.takeIf { it is Int || it is Long }?.toLong()?.takeIf { it > 0 }
            val problem = json.opt("problem") as? String
            if (problem != null) return PlanReading(read = read, problem = when (problem) {
                "signed out" -> Problem.SignedOut
                "unsupported" -> Problem.Unsupported
                else -> Problem.Other
            })
            val rows = json.opt("windows") as? JSONArray ?: return null
            val windows = (0 until minOf(rows.length(), 32)).mapNotNull { at ->
                val window = rows.opt(at) as? JSONObject ?: return@mapNotNull null
                val used = (window.opt("used") as? Number)?.toDouble()?.takeIf { it.isFinite() } ?: return@mapNotNull null
                val kind = when (window.opt("kind")) {
                    "five_hours" -> PlanWindow.Kind.FiveHours
                    "week" -> PlanWindow.Kind.Week
                    "month" -> PlanWindow.Kind.Month
                    else -> PlanWindow.Kind.Other
                }
                val resets = (window.opt("resets") as? Number)?.toLong()?.takeIf { it > 0 }
                PlanWindow(kind, (window.opt("scope") as? String).orEmpty().take(128), used, resets, window.opt("binds") == true)
            }
            // `show` counts the windows as the computer wrote them: one left out here moves it.
            val show = (json.opt("show") as? Number)?.takeIf { it is Int || it is Long }?.toInt()?.takeIf { it in windows.indices && windows.size == rows.length() }
            return PlanReading((json.opt("plan") as? String).orEmpty().take(128), windows, show, read = read, who = (json.opt("account") as? String).orEmpty().take(128))
        }

        /** What stands after a new reading: one that failed leaves the last one with windows standing; signing out is news. */
        fun kept(last: PlanReading?, new: PlanReading): PlanReading =
            if (new.problem == Problem.Other && last != null && last.problem == null && last.windows.isNotEmpty()) last else new
    }
}
