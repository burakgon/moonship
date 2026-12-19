package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** That a conversation waits for its agent's plan (0.29, `plan_stop.rs`): its plan stopped the turn, which is no failure.
 * The Sidebar answer tells it of a Terminal whose Status is `error` ([ListMarks.plans]), and a chat's state of its chat
 * ([ChatState.planStop]). [until] is when its plan starts anew, or of one that goes on by itself when it goes on, in
 * seconds since 1970: by this phone's clock once [Sidebar.byClock] told it, by its computer's in a chat; 0 for none. */
data class PlanStop(val case: Case, val until: Long, val limit: String) {
    enum class Case(val word: String) {
        /** It goes on by itself at the reset, unless somebody writes first. */
        GoesOn("goes-on"),
        /** Its plan is used up until the reset, and nothing is set to go on then. */
        UsedUp("used-up"),
        /** One used up whose reset passed with nothing gone on: a message goes on. */
        Anew("anew"),
        /** The reset its agent named had passed already when the turn stopped. */
        Passed("passed"),
        /** It will not go on: Moonship could not read what was said in its Terminal. */
        WillNotTerminal("will-not-terminal"),
        /** It will not go on: Moonship could not tell which conversation the chat holds. */
        WillNotConversation("will-not-conversation");

        val willNot get() = this == WillNotTerminal || this == WillNotConversation

        companion object {
            /** None for a word of a later version: such a stop is passed by, and the failure shows as before. */
            fun named(word: String) = entries.firstOrNull { it.word == word }
        }
    }

    /** Its way at [now]: one used up started anew once its reset passed. */
    fun caseAt(now: Long) = if (case == Case.UsedUp && until in 1..now) Case.Anew else case

    /** Whether nothing goes on without the person at [now]: one that goes on by itself, or whose plan is used up until a
     * time told, waits for its plan alone. */
    fun needsYou(now: Long) = when (caseAt(now)) {
        Case.GoesOn -> false
        Case.UsedUp -> until <= 0
        Case.Anew, Case.Passed, Case.WillNotTerminal, Case.WillNotConversation -> true
    }

    /** Its time by this phone's clock, which says [now] where its computer's said [clock]. */
    internal fun byClock(clock: Long, now: Long) = if (until <= 0) this else copy(until = (until + now - clock).coerceAtLeast(1))

    companion object {
        /** The longest name of a limit kept, in bytes. */
        private const val NAME = 48

        /** What a limit is called: as its computer named it ("5-hour limit", "weekly Opus limit"), 48 bytes at most; "usage
         * limit" where it named none. */
        fun called(name: String?): String {
            val told = name?.trim().orEmpty()
            if (told.isEmpty() || told.any { it.isISOControl() }) return "usage limit"
            var end = 0
            var bytes = 0
            while (end < told.length) {
                val point = told.codePointAt(end)
                val size = when {
                    point < 0x80 -> 1
                    point < 0x800 -> 2
                    point < 0x10000 -> 3
                    else -> 4
                }
                if (bytes + size > NAME) break
                bytes += size
                end += Character.charCount(point)
            }
            return told.substring(0, end)
        }

        /** As a chat's state holds it: its own field `planStop`, `{"case":"goes-on","until":1797003600000,"limit":"5-hour
         * limit"}` with the time in ms; of a chat's program before it, made of what that told (`usedUp`, `goOn`), as the
         * window makes it. None where the chat does not wait for its plan, or tells a way of a later version. */
        fun ofState(state: JSONObject): PlanStop? {
            val told = state.opt("planStop")
            if (told is JSONObject) {
                val case = Case.named(told.opt("case") as? String ?: return null) ?: return null
                return PlanStop(case, seconds(told.opt("until")), called(told.opt("limit") as? String))
            }
            val used = when (val it = state.opt("usedUp")) {
                is JSONObject -> it
                true -> JSONObject()
                else -> null
            }
            val goingAt = seconds(state.optJSONObject("goOn")?.opt("at"))
            if (used == null && goingAt == 0L) return null
            val missed = used?.opt("missed") as? String
            val case = when {
                missed == "terminal" -> Case.WillNotTerminal
                missed != null -> Case.WillNotConversation
                used?.opt("passed") == true -> Case.Passed
                goingAt > 0 -> Case.GoesOn
                else -> Case.UsedUp
            }
            val until = seconds(used?.opt("until"))
            return PlanStop(case, if (case == Case.GoesOn) goingAt else until.takeIf { it > 0 } ?: goingAt, called(null))
        }

        /** Seconds since 1970 of a time a chat tells in ms: 0 where it is no time. */
        private fun seconds(ms: Any?): Long {
            val value = (ms as? Number)?.toDouble() ?: return 0
            return if (value.isFinite() && value > 0 && value < 9.0e15) (value / 1000).toLong() else 0
        }
    }
}
