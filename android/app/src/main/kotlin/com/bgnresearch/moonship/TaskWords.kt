package com.bgnresearch.moonship

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import com.bgnresearch.moonship.bridge.AgentProgram
import java.time.format.DateTimeFormatter
import org.json.JSONObject

/** Why a run ended as it did, in the phone's language. One its agent's plan stopped names the limit and the plan's line,
 * each said on its own: "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00." */
@Composable
internal fun runWhy(why: String): String {
    val plan = PLAN_REACHED.matchEntire(why) ?: return saidSentences(why)
    return t(R.string.task_plan_reached, said(plan.groupValues[1]), said(plan.groupValues[2]))
}

private val PLAN_REACHED = Regex("Its agent reached its (.+?), which is no failure: (.+)\\.")

/** What a conversation a task goes on in has now, as the window's page says it, and its colour. */
@Composable
internal fun nowLine(now: JSONObject?): Pair<String, Color> {
    val runs = t(R.string.task_runs_with)
    return when {
        now == null -> runs to ink.muted
        now.length() == 0 -> t(R.string.task_runs_with_unread, runs) to ink.muted
        now.opt("open") != true -> t(R.string.task_runs_with_closed, runs) to ink.muted
        now.optBoolean("follows") -> t(R.string.task_runs_with_follows, runs) to ink.warning
        now.text("access") == "full" -> t(R.string.task_runs_with_full, runs,
            now.text("mode", 100).takeIf { it.isNotEmpty() }?.let(::visibleText) ?: t(R.string.task_full_access)) to ink.warning
        else -> listOf(now.text("mode", 100), now.text("model", 100)).filter { it.isNotEmpty() }.map(::visibleText)
            .let { has -> if (has.isEmpty()) runs to ink.muted else t(R.string.task_runs_with_now, runs, has.joinToString(", ")) to ink.text }
    }
}

/** Where a task's runs work, in words. */
@Composable
internal fun placeWords(host: Computer, task: JSONObject, place: JSONObject): String {
    if (place.text("kind") == "conversation") {
        val title = place.text("title", 200).ifEmpty { t(R.string.task_a_conversation) }
        val agent = AgentProgram.entries.firstOrNull { it.chatName == place.text("agent") }?.label ?: t(R.string.task_its_agent)
        return t(R.string.task_place_conversation, visibleText(title), agent)
    }
    val folder = place.text("folder", 4096)
    val name = host.projects.listing.workspaces.firstOrNull { it.root == folder && it.folder == it.root }?.project?.takeIf { it.isNotEmpty() }
        ?: folder.trimEnd('/').substringAfterLast('/')
    val branch = place.text("branch", 300)
    return visibleText(when {
        task.optBoolean("notInGit") -> t(R.string.task_place_folder, name)
        branch.isNotEmpty() -> t(R.string.task_place_branch, name, branch)
        else -> t(R.string.task_place_new, name)
    })
}

/** The profile a task's workspace starts its agent with, and its model and effort. */
@Composable
internal fun profileWords(host: Computer, task: JSONObject): String {
    val id = task.text("profile", 256).ifEmpty { "claude" }
    val title = host.agentProfiles?.firstOrNull { it.id == id }?.title ?: AgentProgram.named(id.substringBefore('@'))?.label ?: id
    return visibleText(listOf(title, task.text("model", 100), task.text("effort", 40).takeIf { it.isNotEmpty() }?.let(::effortName).orEmpty())
        .filter { it.isNotEmpty() }.joinToString(" · "))
}

internal fun mayWords(may: String) = when (may) {
    "plan" -> R.string.task_may_plan to R.string.task_may_plan_about
    "edits" -> R.string.task_may_edits to R.string.task_may_edits_about
    "auto" -> R.string.task_may_auto to R.string.task_may_auto_about
    "full" -> R.string.task_may_full to R.string.task_may_full_about
    else -> R.string.task_may_ask to R.string.task_may_ask_about
}

/** What a profile with a home or a program of its own leaves to them, in the caution colour; none for one without. */
@Composable
internal fun ownSettings(home: String, program: String): String? = when {
    home.isNotBlank() && program.isNotBlank() -> t(R.string.task_own_both, visibleText(home), visibleText(program))
    home.isNotBlank() -> t(R.string.task_own_home, visibleText(home))
    program.isNotBlank() -> t(R.string.task_own_program, visibleText(program))
    else -> null
}

/** How often a task runs, in words, from the parts its computer tells (`shape`) on that computer's clock. */
@Composable
internal fun whenWords(task: JSONObject, clock: TaskClock): String {
    val shape = task.optJSONObject("shape") ?: return ""
    val at = shape.text("at", 5)
    return when (shape.text("kind")) {
        "once" -> task.whole("next").takeIf { it > 0 }?.let { t(R.string.task_when_once, moment(it, clock)) }
            ?: t(R.string.task_when_once, "${shape.text("date", 10)} $at")
        "every" -> when (val minutes = everyMinutes(shape.text("every", 8)) ?: 0) {
            0L -> ""
            1L -> t(R.string.task_every_minute)
            60L -> t(R.string.task_every_hour)
            else -> when {
                minutes % 1440 == 0L && minutes > 1440 -> (minutes / 1440).toInt().let { pluralStringResource(R.plurals.task_every_days, it, it) }
                minutes % 60 == 0L -> (minutes / 60).toInt().let { pluralStringResource(R.plurals.task_every_hours, it, it) }
                else -> minutes.toInt().let { pluralStringResource(R.plurals.task_every_minutes, it, it) }
            }
        }
        "daily" -> t(R.string.task_every_day_at, at)
        "weekdays" -> t(R.string.task_weekdays_at, at)
        "weekly" -> when (val mask = shape.whole("days").toInt() and 0x7f) {
            0x7f -> t(R.string.task_every_day_at, at)
            0x3e -> t(R.string.task_weekdays_at, at)
            0x41 -> t(R.string.task_weekends_at, at)
            else -> {
                val names = stringArrayResource(R.array.task_days)
                val chosen = weekDays(mask).map { names.getOrElse((it + 6) % 7) { "" } }
                val joined = if (chosen.size <= 1) chosen.joinToString("") else t(R.string.task_and, chosen.dropLast(1).joinToString(", "), chosen.last())
                t(R.string.task_days_at, joined, at)
            }
        }
        "monthly" -> {
            val day = shape.whole("day").toInt().coerceIn(1, 31)
            t(if (day >= 29) R.string.task_monthly_last else R.string.task_monthly, ordinal(day), at)
        }
        "cron" -> t(R.string.task_cron, visibleText(shape.text("cron", 200)))
        else -> visibleText(task.text("whenWords", 300))
    }
}

/** "1st", "2nd" in English; "1." in Turkish. */
@Composable
private fun ordinal(n: Int): String {
    if (LocalConfiguration.current.locales[0].language == "tr") return "$n."
    val suffix = when {
        n % 100 in 11..13 -> "th"
        n % 10 == 1 -> "st"
        n % 10 == 2 -> "nd"
        n % 10 == 3 -> "rd"
        else -> "th"
    }
    return "$n$suffix"
}

/** When a time is on its computer's clock, read from its now: "Today at 14:30", "Tomorrow at 09:00", "On Monday at 09:00",
 * "On Monday 3 January at 09:00", the year where it is another. */
@Composable
internal fun moment(at: Long, clock: TaskClock): String {
    val locale = LocalConfiguration.current.locales[0]
    val then = clock.wall(at)
    val time = "%02d:%02d".format(then.hour, then.minute)
    return when (val days = clock.days(at)) {
        0L -> t(R.string.task_today_at, time)
        1L -> t(R.string.task_tomorrow_at, time)
        -1L -> t(R.string.task_yesterday_at, time)
        else -> {
            val pattern = when {
                days in 2..6 -> t(R.string.task_pattern_day)
                then.year == clock.wall(clock.now).year -> t(R.string.task_pattern_date)
                else -> t(R.string.task_pattern_year)
            }
            val day = try { then.format(DateTimeFormatter.ofPattern(pattern, locale)) } catch (_: IllegalArgumentException) { then.toLocalDate().toString() }
            t(R.string.task_on_at, day, time)
        }
    }
}

/** A moment as a row's narrow line says it: "Today 09:00", "Mon 09:00", "3 Jan 09:00", "3 Jan 2027". */
@Composable
internal fun shortMoment(at: Long, clock: TaskClock): String {
    val locale = LocalConfiguration.current.locales[0]
    val then = clock.wall(at)
    val time = "%02d:%02d".format(then.hour, then.minute)
    fun format(pattern: String) = try { then.format(DateTimeFormatter.ofPattern(pattern, locale)) } catch (_: IllegalArgumentException) { then.toLocalDate().toString() }
    return when (val days = clock.days(at)) {
        0L -> t(R.string.task_short_today, time)
        1L -> t(R.string.task_short_tomorrow, time)
        else -> when {
            days in 2..6 -> format("EEE") + " " + time
            then.year == clock.wall(clock.now).year -> format(t(R.string.task_pattern_short)) + " " + time
            else -> format(t(R.string.task_pattern_short_year))
        }
    }
}

/** How long from now, or how long ago: "in 12 minutes", "3 hours ago". */
@Composable
internal fun fromNow(at: Long, now: Long): String {
    val span = kotlin.math.abs(at - now)
    val ahead = at >= now
    if (span < 60) return t(if (ahead) R.string.task_in_a_moment else R.string.task_just_now)
    val (plural, n) = when {
        span < 3600 -> (if (ahead) R.plurals.task_in_minutes else R.plurals.task_minutes_ago) to span / 60
        span < 86_400 -> (if (ahead) R.plurals.task_in_hours else R.plurals.task_hours_ago) to span / 3600
        else -> (if (ahead) R.plurals.task_in_days else R.plurals.task_days_ago) to span / 86_400
    }
    val count = n.coerceAtMost(99_999).toInt()
    return pluralStringResource(plural, count, count)
}

/** How long a run took or a limit lasts: "40 seconds", "3 minutes", "1 hour 5 minutes". */
@Composable
internal fun span(seconds: Long): String {
    val s = seconds.coerceIn(0, 99_999L * 3600).toInt()
    if (s < 60) return pluralStringResource(R.plurals.task_seconds, s, s)
    if (s < 3600) return pluralStringResource(R.plurals.task_minutes, s / 60, s / 60)
    val hours = pluralStringResource(R.plurals.task_hours, s / 3600, s / 3600)
    val minutes = s % 3600 / 60
    return if (minutes == 0) hours else hours + " " + pluralStringResource(R.plurals.task_minutes, minutes, minutes)
}
