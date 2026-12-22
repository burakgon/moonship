package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import com.bgnresearch.moonship.bridge.PlanStop

// A plan's stop in the phone's words (0.29, `plan_stop.rs`): the same fact said the same way wherever it shows, a row's line,
// and the card over a chat's field. Never a failure's words.

/** The short words: a row's second line, and the card over a chat's field where that is one line. [time] says a time in seconds since 1970
 * as the person reads it, by the clock [now] is told by. */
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

/** The words over a chat's field: what holds, and where it does not go on by itself, why. [name] is whose plan it is, a profile's or an
 * agent's name, or none for "Its". */
@Composable
internal fun planTitle(stop: PlanStop, now: Long, name: String?, time: (Long) -> String): String = when (val case = stop.caseAt(now)) {
    // When it renews stands beside it.
    PlanStop.Case.UsedUp -> t(R.string.plan_used)
    PlanStop.Case.GoesOn, PlanStop.Case.Anew -> planLine(stop, now, time)
    PlanStop.Case.Passed -> if (name != null) t(R.string.going_passed_named, name) else t(R.string.going_passed)
    PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation -> {
        val then = when {
            stop.until <= 0 -> t(R.string.plan_will_not_reset)
            stop.until <= now -> t(R.string.going_did_not_reset)
            else -> t(R.string.plan_will_not, time(stop.until))
        }
        t(R.string.going_not_why, then, t(if (case == PlanStop.Case.WillNotTerminal) R.string.going_why_terminal else R.string.going_why_conversation))
    }
}

/** A row's line of a plan's stop told by this phone's clock, which says [millis]: "Goes on at 12:54", "Fri 09:24". */
@Composable
internal fun planWords(stop: PlanStop, millis: Long): String {
    val clock = planClock(millis / 1000)
    return planLine(stop, millis / 1000) { ResetWords.at(it, millis, clock.zone, clock.locale, ending = false) }
}
