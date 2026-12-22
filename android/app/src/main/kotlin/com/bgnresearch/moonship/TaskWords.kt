package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.AgentProgram
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.abs
import org.json.JSONObject

/** What a task and its runs say in one language. Every time is of their computer and said as its clock shows it, whatever this phone's shows. */
internal class TaskTold(
    private val words: Words,
    /** So many of something, by its plural. */
    private val count: (Int, Int) -> String,
    /** The days of a week as a schedule has them, Monday first. */
    private val week: List<String>,
    private val locale: Locale,
    /** The computer's own words in this language, and its notes, sentence by sentence. */
    private val say: (String) -> String,
    private val sentences: (String) -> String,
) {
    private val turkish = locale.language == "tr"
    private fun words(id: Int, vararg values: Any) = words.invoke(id, values)

    /** How often it runs. In English that is its computer's own sentence, in another language it is made of the parts that one tells. What runs once is made of them in both:
     * how near its day is changes with every day. */
    fun often(task: JSONObject, clock: TaskClock): String {
        val told = visibleText(task.text("whenWords", 300))
        val shape = task.optJSONObject("shape") ?: return say(told)
        val made = when {
            shape.text("kind") == "once" -> once(task, shape, clock)
            turkish || told.isEmpty() -> regular(shape)
            else -> ""
        }
        return made.ifEmpty { say(told) }
    }

    private fun once(task: JSONObject, shape: JSONObject, clock: TaskClock): String {
        val then = try {
            LocalDate.parse(shape.text("date", 10)).atTime(LocalTime.parse(shape.text("at", 5)))
        } catch (_: DateTimeParseException) {
            clock.wall(task.whole("next").takeIf { it > 0 } ?: return "")
        }
        val day = moment(then, clock)
        // "Once, tomorrow at 09:00", and "Once, on Monday at 09:00".
        if (turkish || abs(daysTo(then, clock)) > 1) return words(R.string.task_once_on, day)
        return words(R.string.task_once, day.replaceFirstChar { it.lowercase() })
    }

    private fun regular(shape: JSONObject): String {
        val at = shape.text("at", 5)
        return when (shape.text("kind")) {
            "every" -> when (val minutes = everyMinutes(shape.text("every", 8)) ?: 0L) {
                0L -> ""
                1L -> words(R.string.task_every_minute)
                60L -> words(R.string.task_every_hour)
                else -> when {
                    minutes % 1440 == 0L && minutes > 1440 -> count(R.plurals.task_every_days, (minutes / 1440).toInt())
                    minutes % 60 == 0L -> count(R.plurals.task_every_hours, (minutes / 60).toInt())
                    else -> count(R.plurals.task_every_minutes, minutes.toInt())
                }
            }
            "daily" -> words(R.string.task_every_day_at, at)
            "weekdays" -> words(R.string.task_weekdays_at, at)
            "weekly" -> when (val mask = shape.whole("days").toInt() and 0x7f) {
                0 -> ""
                0x7f -> words(R.string.task_every_day_at, at)
                0x3e -> words(R.string.task_weekdays_at, at)
                0x41 -> words(R.string.task_weekends_at, at)
                else -> {
                    val days = weekDays(mask).map { week.getOrElse((it + 6) % 7) { "" } }
                    if (days.size == 1) words(R.string.task_days_at, days.single(), at)
                    else words(R.string.task_day_at, words(R.string.task_and, days.dropLast(1).joinToString(", "), days.last()), at)
                }
            }
            "monthly" -> {
                val day = shape.whole("day").toInt().coerceIn(1, 31)
                words(if (day >= 29) R.string.task_monthly_last else R.string.task_monthly, ordinal(day), at)
            }
            "cron" -> words(R.string.task_cron, visibleText(shape.text("cron", 200)))
            else -> ""
        }
    }

    /** "1st", "2nd" in English; "1." in Turkish. */
    private fun ordinal(n: Int): String = "$n" + when {
        turkish -> "."
        n % 100 in 11..13 -> "th"
        n % 10 == 1 -> "st"
        n % 10 == 2 -> "nd"
        n % 10 == 3 -> "rd"
        else -> "th"
    }

    /** How a task stands: what it does now, else when it runs. [on]: as its switch stands. */
    fun stands(task: JSONObject, on: Boolean, clock: TaskClock): String = when {
        task.asksPerson -> words(R.string.kit_waiting)
        task.optBoolean("running") -> words(R.string.tasks_running)
        // Switched on a moment ago, its computer has not said yet when it runs.
        on && task.optBoolean("on") && task.whole("next") <= 0 -> words(R.string.task_no_more)
        else -> often(task, clock)
    }

    /** When a task runs next. */
    fun next(task: JSONObject, clock: TaskClock): String =
        task.whole("next").takeIf { it > 0 }?.let { moment(it, clock, task.text("nextWords", 200)) } ?: words(R.string.task_no_more)

    /** When a run began, or was to. */
    fun began(run: JSONObject, clock: TaskClock): String {
        val told = run.text("when", 200)
        val at = run.whole("began").takeIf { it > 0 } ?: run.whole("slot")
        return if (at > 0) moment(at, clock, told) else visibleText(told)
    }

    /** When [at] is: "Today at 14:30", "Monday at 09:00" within a week from now or back, "Monday 4 January at 09:00", the year where it is another. [told] is what the
     * computer says of it. Its clock can be changed until then, and how it stands now is all that is known here: the hour is the one it says itself. */
    fun moment(at: Long, clock: TaskClock, told: String = ""): String {
        val read = clock.wall(at)
        val hour = HOUR.find(told)?.value?.let { try { LocalTime.parse(it) } catch (_: DateTimeParseException) { null } } ?: return moment(read, clock)
        fun away(day: LocalDateTime) = abs(ChronoUnit.SECONDS.between(read, day))
        val near = (-1L..1L).map { read.toLocalDate().plusDays(it).atTime(hour) }.minBy(::away)
        // An hour or two are a change of the clock. More is something else that was said.
        return moment(if (away(near) <= 7_200) near else read, clock)
    }

    private fun daysTo(then: LocalDateTime, clock: TaskClock) = ChronoUnit.DAYS.between(clock.wall(clock.now).toLocalDate(), then.toLocalDate())

    private fun moment(then: LocalDateTime, clock: TaskClock): String {
        val time = "%02d:%02d".format(Locale.ROOT, then.hour, then.minute)
        return when (val days = daysTo(then, clock)) {
            0L -> words(R.string.task_today_at, time)
            1L -> words(R.string.task_tomorrow_at, time)
            -1L -> words(R.string.task_yesterday_at, time)
            else -> {
                val pattern = when {
                    abs(days) <= 6 -> R.string.task_pattern_day
                    then.year == clock.wall(clock.now).year -> R.string.task_pattern_date
                    else -> R.string.task_pattern_year
                }
                words(R.string.task_day_at, then.format(DateTimeFormatter.ofPattern(words(pattern), locale)), time)
            }
        }
    }

    /** Whose clock the times are of, where it shows another hour than this phone's: "On Studio's clock, 4 hours ahead of this phone's." */
    fun apart(clock: TaskClock, computer: String, phone: TaskClock = TaskClock.phone()): String? {
        val ahead = clock.ahead(phone)
        if (abs(ahead) < 60) return null
        return words(if (ahead > 0) R.string.task_clock_ahead else R.string.task_clock_behind, computer, span(abs(ahead)))
    }

    /** "3 hours", "1 hour 30 minutes". */
    private fun span(seconds: Int): String =
        listOf(R.plurals.task_hours to seconds / 3600, R.plurals.task_minutes to seconds % 3600 / 60).filter { it.second > 0 }.joinToString(" ") { (what, n) -> count(what, n) }

    /** How a run ended, or that it goes. */
    fun end(run: JSONObject): String = when (run.text("end")) {
        "running" -> words(R.string.task_end_running)
        "asking" -> words(R.string.kit_waiting)
        "done" -> words(R.string.task_end_done)
        "quiet" -> words(R.string.task_quiet)
        "failed" -> words(R.string.task_end_failed)
        "stopped" -> words(R.string.task_end_stopped)
        "skipped" -> words(R.string.task_end_skipped)
        "missed" -> words(R.string.task_end_missed)
        "paused" -> words(R.string.task_paused)
        else -> ""
    }

    /** How long a run took, "4 m 12 s"; what became of one that did not run its time, "Skipped ×3". */
    fun took(run: JSONObject): String {
        val began = run.whole("began")
        val seconds = run.whole("ended") - began
        if (began > 0 && seconds > 0 && run.text("end") in RAN) return lasted(seconds.coerceAtMost(359_999_999))
        val times = run.whole("count")
        return if (times > 1) "${end(run)} ×$times" else end(run)
    }

    private fun lasted(seconds: Long): String {
        val (minutes, rest) = (seconds / 60).toInt() to (seconds % 60).toInt()
        return when {
            minutes == 0 -> words(R.string.chat_seconds, rest)
            minutes >= 60 -> words(R.string.chat_hours, minutes / 60, minutes % 60)
            rest == 0 -> words(R.string.task_took_minutes, minutes)
            else -> words(R.string.chat_minutes, minutes, rest)
        }
    }

    /** What its agent said last in a run, in one line. */
    fun answer(run: JSONObject): String = visibleText(run.text("answer").summaryLine())

    /** What else there is to say of a run: how it came to run where the clock did not start it, why it ended as it did, what it changed, and what its conversation had. */
    fun about(run: JSONObject): String {
        val files = run.whole("files").coerceAtMost(1_000_000).toInt()
        val met = run.text("met", 200)
        return listOf(
            when (run.text("how")) {
                "now" -> words(R.string.task_how_now)
                "late" -> words(R.string.task_how_late)
                "queued" -> words(R.string.task_how_queued)
                else -> ""
            },
            // A check can have said more than a line.
            why(visibleText(run.text("why", 1000).lines().joinToString(" ") { it.trim() }.trim())),
            if (files > 0) count(R.plurals.task_files_changed, files) else "",
            if (run.text("end") == "running" && run.optBoolean("waits")) words(R.string.task_words_wait) else "",
            if (met.isEmpty()) "" else words(R.string.task_met, visibleText(met).split(", ").joinToString(", ", transform = ::mode)),
        ).filter { it.isNotEmpty() }.joinToString(" · ")
    }

    /** A mode of a conversation, by the name a task has for it. */
    private fun mode(name: String) = if (name == "Ask Before Edits") words(R.string.task_may_ask) else say(name)

    /** Why a run ended as it did. One its agent's plan stopped names the limit and the plan's line, each said on its own: "Its agent reached its 5-hour limit, which is no
     * failure: Goes on at 14:00." */
    private fun why(told: String): String {
        val plan = PLAN_REACHED.matchEntire(told) ?: return sentences(told)
        return words(R.string.task_plan_reached, say(plan.groupValues[1]), say(plan.groupValues[2]))
    }

    /** How long a run may work. */
    fun limit(minutes: Long): String = when {
        minutes <= 0 -> words(R.string.task_no_limit)
        minutes == 60L -> words(R.string.task_limit_hour)
        minutes % 60 == 0L -> words(R.string.task_limit_hours, minutes / 60)
        else -> words(R.string.task_limit_minutes, minutes)
    }

    /** What becomes of a run whose time comes while the last one still goes. */
    fun overlap(way: String): String = words(when (way) {
        "queue" -> R.string.task_if_after
        "stop" -> R.string.task_overlap_stop_title
        else -> R.string.task_if_skip
    })

    private companion object {
        val HOUR = Regex("\\b\\d\\d:\\d\\d\\b")
        /** The ends of a run that worked for a time. */
        val RAN = setOf("done", "quiet", "failed", "stopped")
    }
}

/** Tasks in this phone's language. */
@Composable
internal fun taskTold(): TaskTold {
    val resources = LocalResources.current
    val locale = LocalConfiguration.current.locales[0]
    val say = engineSays()
    val inSentences = inThisLanguage { sentences(it) }
    return remember(resources, locale, say, inSentences) {
        TaskTold({ id, values -> resources.getString(id, *values) }, { id, n -> resources.getQuantityString(id, n, n) }, resources.getStringArray(R.array.task_days).toList(),
            locale, say, inSentences)
    }
}

/** How often a task runs, in words, from the parts its computer tells (`shape`) on that computer's clock. */
@Composable
internal fun whenWords(task: JSONObject, clock: TaskClock): String = taskTold().often(task, clock)

/** When a time is on its computer's clock, read from its now. */
@Composable
internal fun moment(at: Long, clock: TaskClock): String = taskTold().moment(at, clock)

/** What a task's runs work in, by name: its project, or its conversation, [untitled] where that has none. */
internal fun taskPlace(host: Computer, task: JSONObject, untitled: String): String {
    val place = task.optJSONObject("place") ?: return ""
    if (place.text("kind") == "conversation") return visibleText(place.text("title", 200)).ifEmpty { untitled }
    val folder = place.text("folder")
    return visibleText(host.projects.listing.workspaces.firstOrNull { it.root == folder && it.folder == it.root }?.project?.takeIf { it.isNotEmpty() }
        ?: folder.trimEnd('/').substringAfterLast('/'))
}

/** The profile a task's workspace starts its agent with, and its model and effort. */
internal fun profileWords(host: Computer, task: JSONObject): String = profileWords(host, task.text("profile", 256), task.text("model", 100), task.text("effort", 40))

internal fun profileWords(host: Computer, id: String, model: String, effort: String): String {
    val profile = host.agentProfiles?.firstOrNull { it.id == id.ifEmpty { "claude" } }
    val agent = profile?.agent ?: id.ifEmpty { "claude" }.substringBefore('@')
    return visibleText(listOf(profile?.title ?: AgentProgram.told(agent, "")?.label ?: id, host.modelLists[agent]?.firstOrNull { it.id == model }?.title ?: model,
        if (effort.isEmpty()) "" else effortName(effort)).filter { it.isNotEmpty() }.joinToString(" · "))
}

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
