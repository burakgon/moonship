package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import com.bgnresearch.moonship.bridge.PlanStop

// A plan's stop in the phone's words (0.29, `plan_stop.rs`): the same fact said the same way wherever it shows, a row's line,
// the line over a chat's field and its short form. Never a failure's words.

/** The short words, where there is little room: a row's second line, and the chat's line in a narrow column. [time] says a
 * time in seconds since 1970 as the person reads it, by the clock [now] is told by. */
@Composable
internal fun planLine(stop: PlanStop, now: Long, time: (Long) -> String): String {
    val until = stop.until.takeIf { it > 0 }
    return when (stop.caseAt(now)) {
        PlanStop.Case.GoesOn -> until?.let { t(R.string.plan_goes_on, time(it)) } ?: t(R.string.plan_goes_on_reset)
        PlanStop.Case.UsedUp -> until?.let { t(R.string.plan_used_until, time(it)) } ?: t(R.string.plan_used)
        PlanStop.Case.Anew -> until?.let { t(R.string.plan_anew, time(it)) } ?: t(R.string.plan_anew_plain)
        PlanStop.Case.Passed -> t(R.string.plan_passed)
        PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation -> when {
            until == null -> t(R.string.plan_will_not_reset)
            until <= now -> t(R.string.plan_did_not, time(until))
            else -> t(R.string.plan_will_not, time(until))
        }
    }
}

/** The long words, over a chat's field: [name] is whose plan it is, a profile's or an agent's name, or none for "Its". */
@Composable
internal fun planLong(stop: PlanStop, now: Long, name: String?, time: (Long) -> String): String {
    val until = stop.until.takeIf { it > 0 }
    val used = if (name != null) t(R.string.going_used_named_alone, name) else t(R.string.going_used_alone)
    return when (val case = stop.caseAt(now)) {
        PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation -> {
            val then = when {
                until == null -> t(R.string.plan_will_not_reset)
                until <= now -> t(R.string.going_did_not_reset)
                else -> t(R.string.plan_will_not, time(until))
            }
            t(R.string.going_not_why, then, t(if (case == PlanStop.Case.WillNotTerminal) R.string.going_why_terminal else R.string.going_why_conversation))
        }
        PlanStop.Case.Passed -> if (name != null) t(R.string.going_passed_named, name) else t(R.string.going_passed)
        PlanStop.Case.GoesOn -> until?.let { t(R.string.going_goes_on, time(it)) } ?: used
        PlanStop.Case.Anew -> until?.let { if (name != null) t(R.string.going_anew_named, name, time(it)) else t(R.string.going_anew, time(it)) } ?: used
        PlanStop.Case.UsedUp -> until?.let { if (name != null) t(R.string.going_used_named, name, time(it)) else t(R.string.going_used, time(it)) } ?: used
    }
}

/** A row's line of a plan's stop told by this phone's clock, which says [millis]: "Goes on at 12:54", "Fri 09:24". */
@Composable
internal fun planWords(stop: PlanStop, millis: Long): String {
    val clock = planClock(millis / 1000)
    return planLine(stop, millis / 1000) { ResetWords.at(it, millis, clock.zone, clock.locale, clock.hours24, ending = false) }
}
