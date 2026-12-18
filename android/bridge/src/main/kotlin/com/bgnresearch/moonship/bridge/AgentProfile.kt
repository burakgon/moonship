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
) {
    val program get() = AgentProgram.named(agent)!!
    /** What follows the `@` of its id: none for the agent as it is. */
    val slug get() = id.substringAfter('@', "")

    companion object {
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
            return AgentProfile(id, agent, title, text("name"), text("arguments"), text("model"), text("effort"))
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
) {
    enum class Problem { SignedOut, Other }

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
            val problem = json.opt("problem") as? String
            if (problem != null) return PlanReading(problem = if (problem == "signed out") Problem.SignedOut else Problem.Other)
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
            return PlanReading((json.opt("plan") as? String).orEmpty().take(128), windows, show)
        }
    }
}
