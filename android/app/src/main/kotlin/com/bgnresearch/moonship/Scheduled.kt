package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.Status
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** Why a computer did not do what was asked of a task: its own [words], or none where no answer came. */
internal class TaskRefusal(val words: String?)

/** What a computer reads of a schedule's [line]: the next runs as it words them, or why it cannot be read. */
internal class TaskPreview(val line: String, val next: List<String> = emptyList(), val wrong: String? = null)

/** One computer's scheduled tasks as its Core keeps and runs them, read with `tasks list` and each task's `tasks history ID`, and what was asked of them since.
 * Run Now, Stop Run, the switch, Duplicate and Delete are a person's to ask: a phone is one.
 *
 * Every question has a number, and an answer that comes after the one to a later question is old news. What was read once stays, through a question that gets no
 * answer and while the computer is away. [here] is whether that is there, and [link] which connection to it this is: that one broke says nothing of the next. */
internal class TaskBook(
    private val scope: CoroutineScope,
    private val here: () -> Boolean,
    private val link: () -> Long,
    private val ask: suspend (Array<out String>) -> JSONObject,
) {
    /** One that is reached over SSH alone keeps no tasks. */
    constructor(host: Computer) : this(host.scope, { host.profile.isBridge && host.interactive }, { host.connectionId }, asks(host))

    /** Null until the computer has told them. */
    var tasks by mutableStateOf<List<JSONObject>?>(null)
        private set
    /** Its computer's clock as its last answer told it. */
    var clock by mutableStateOf(TaskClock.phone())
        private set
    /** Why its Core runs no task, or why the tasks file cannot be read, in its words. */
    var warning by mutableStateOf<String?>(null)
        private set
    /** The tasks file there could not be read: that there are no tasks is not known then. */
    var unreadable by mutableStateOf(false)
        private set
    /** Its Moonship is of before scheduled tasks. It said so itself: a computer that has not answered is never taken for one. */
    var older by mutableStateOf(false)
        private set

    /** What came instead of the list over one [link]: what the computer said, or how often in a row no answer. */
    private class Trouble(val link: Long, val misses: Int, val words: String?)
    private var trouble by mutableStateOf<Trouble?>(null)
    private val held get() = trouble?.takeIf { it.link == link() }
    /** The person asked for the list once more, and it has not come yet. */
    private var trying by mutableStateOf(false)
    /** What the computer said instead of its tasks. */
    val refused get() = held?.words
    /** The list was asked for and did not come. Where there is one to see, a single answer that is lost is asked for again unsaid. */
    val failed get() = !trying && held?.let { it.words == null && (it.misses > 1 || tasks == null) } == true

    private var asked = 0
    private var landed = 0
    private var underWay by mutableIntStateOf(0)
    val asking get() = underWay > 0
    /** When the last answer came, by this phone's clock in ms. */
    private var readAt = 0L

    private val told = mutableStateMapOf<String, List<JSONObject>>()
    private val toldAt = HashMap<String, Int>()
    /** The tasks whose runs were asked for last and did not come, by the connection. */
    private val untold = mutableStateMapOf<String, Long>()
    /** Each task's runs, newest first, by its id. */
    val histories: Map<String, List<JSONObject>> get() = told

    /** What each conversation a task goes on in has now, by "AGENT ID"; an empty object where it could not be read. */
    val conversations = mutableStateMapOf<String, JSONObject>()

    /** The switches as the person set them last, until the computer has it. */
    private val wishes = mutableStateMapOf<String, Boolean>()
    private val switching = HashSet<String>()
    /** The order each task is on. */
    private val orders = mutableStateMapOf<String, String>()

    /** The computer is there and takes tasks. */
    val able get() = here() && !older

    /** What there is to see of its tasks. [here] and [dialing] are how the computer stands for the person, for whom a short break of the link is none. */
    fun place(here: Boolean, dialing: Boolean): PlaceState =
        PlaceState.of(here, dialing, able = !older, read = tasks != null, failed = failed || refused != null, empty = tasks.isNullOrEmpty() && !unreadable)

    fun task(id: String) = tasks?.firstOrNull { it.text("id") == id }

    /** How a task's switch stands: as it was pressed last, before the computer has said so too. */
    fun on(task: JSONObject) = wishes[task.text("id")] ?: task.optBoolean("on")

    /** The order task [id] is on, "run" or "stop" for example. */
    fun order(id: String): String? = orders[id]

    /** The computer's clock as it goes on, by this phone's in ms. */
    fun clockAt(phone: Long) = TaskClock(if (readAt == 0L) phone / 1000 else clock.now + ((phone - readAt) / 1000).coerceAtLeast(0), clock.zone)

    fun read() { scope.launch { fetch() } }

    /** Once more, as the person asked. */
    fun tryAgain() {
        trying = true
        scope.launch {
            try {
                fetch()
            } finally {
                trying = false
            }
        }
    }

    /** For a page that asks again and again while it is seen: not while an answer is on its way, nor right after one. Two of them side by side ask once. */
    suspend fun refresh() {
        if (!asking && System.currentTimeMillis() - readAt !in 0..FRESH) fetch()
    }

    /** How long such a page waits before it asks again, in ms: a moment where an answer is missing or a run goes, until just after the time of the task that is
     * next, and no more than a minute. */
    fun pause(phone: Long = System.currentTimeMillis()): Long {
        val all = tasks.orEmpty()
        // Another page's answer is on its way, or that page was left before it came.
        if (asking || tasks == null && held == null && !older) return FRESH
        if (held != null && refused == null) return MISSED
        if (all.any { it.optBoolean("running") }) return BUSY
        val time = clockAt(phone).now
        val next = all.filter(::on).map { it.whole("next") }.filter { it > time }.minOrNull() ?: return IDLE
        return ((next - time) * 1000 + FRESH).coerceIn(FRESH, IDLE)
    }

    /** Asks for the list. Whether the one that is here now is at least as new as the question. */
    suspend fun fetch(): Boolean {
        if (!here()) return false
        val at = ++asked
        val over = link()
        underWay++
        try {
            val answer = ask(arrayOf("tasks", "list"))
            val list = answer.opt("tasks") as? JSONArray ?: throw LinkException(Failure.Invalid)
            if (at > landed) {
                landed = at
                take(answer, list)
            }
            return true
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            // That the computer went away meanwhile is not an answer it did not give.
            if (at > landed && here() && link() == over) miss(error, over)
            return false
        } finally {
            underWay--
        }
    }

    private fun take(answer: JSONObject, list: JSONArray) {
        tasks = list.objects(MOST).filter { it.text("id").isNotEmpty() }.distinctBy { it.text("id") }
        val phone = TaskClock.phone()
        clock = TaskClock(answer.whole("now").takeIf { it > 0 } ?: phone.now, (answer.opt("zone") as? Number)?.toInt()?.coerceIn(-18 * 3600, 18 * 3600) ?: phone.zone)
        readAt = System.currentTimeMillis()
        val unread = answer.text("unreadable", 600)
        unreadable = unread.isNotEmpty()
        warning = unread.ifEmpty { if (answer.opt("clock") == false) answer.text("clockWhy", 600) else "" }.ifEmpty { null }
        older = false
        trouble = null
    }

    private fun miss(error: Exception, over: Long) {
        val words = error.remoteWords()
        val failure = (error as? LinkException)?.failure
        // One of long ago ends the stream of what it does not know. Of one that has told its tasks before, that is an answer that was lost.
        val old = words == UNKNOWN || words == OLDER || failure == Failure.Unsupported || failure == Failure.Ended && tasks == null
        if (old || words != null) older = old
        if (old) tasks = null
        trouble = if (old) null else Trouble(over, (held?.misses ?: 0) + 1, words)
    }

    /** Asks for the runs of task [id]. */
    suspend fun fetchRuns(id: String) {
        if (!here()) return
        val at = ++asked
        val over = link()
        try {
            val runs = ask(arrayOf("tasks", "history", id)).opt("runs") as? JSONArray ?: throw LinkException(Failure.Invalid)
            if (at <= (toldAt[id] ?: 0)) return
            toldAt[id] = at
            told[id] = runs.objects(RUNS).filter { it.text("run").isNotEmpty() }.distinctBy { it.text("run") }
            untold -= id
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            if (here() && link() == over) untold[id] = over
        }
    }

    /** The runs of task [id] were asked for and did not come. */
    fun runsFailed(id: String) = untold[id] == link()

    /** Asks for them once more, as the person asked. */
    fun tryRuns(id: String) {
        untold -= id
        scope.launch { fetchRuns(id) }
    }

    /** The runs of a task as far as they are known, newest first: its history, and the newest as whichever answer told it last. One that only the list tells of began since. */
    fun runs(task: JSONObject): List<JSONObject> {
        val id = task.text("id")
        val last = task.optJSONObject("last")?.takeIf { it.text("run").isNotEmpty() }
        val all = told[id] ?: return listOfNotNull(last)
        if (last == null) return all
        val (same, others) = all.partition { it.text("run") == last.text("run") }
        return if (same.isNotEmpty() && landed < (toldAt[id] ?: 0)) all else listOf(last) + others
    }

    /** What the conversation of a task has now, as a run there would meet it. */
    fun conversation(agent: String, id: String) {
        scope.launch {
            conversations["$agent $id"] = try {
                ask(arrayOf("tasks", "conversation", agent, id))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                JSONObject()
            }
        }
    }

    /** Today by the computer's clock. */
    fun today(): String = clock.wall(System.currentTimeMillis() / 1000).toLocalDate().toString()

    /** What the computer reads of a schedule (`tasks when LINE`); null where no answer came. */
    suspend fun foresee(line: String): TaskPreview? {
        val next = try {
            ask(arrayOf("tasks", "when", *line.split(' ').toTypedArray())).optJSONArray("next") ?: return null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            return error.remoteWords()?.let { TaskPreview(line, wrong = it) }
        }
        return TaskPreview(line, (0 until minOf(next.length(), 3)).mapNotNull { (next.opt(it) as? String)?.take(200) })
    }

    /** `tasks add` or `tasks edit` as a form made them: the task as it is after, or the computer's words where it refused. */
    suspend fun save(args: List<String>): JSONObject? {
        val task = ask(args.toTypedArray()).optJSONObject("task")?.takeIf { it.text("id").isNotEmpty() }
        task?.let(::put)
        read()
        return task
    }

    /** A task as the computer has it after what was asked of it: in the list at once, for its page may open with it. What was asked before is old news from then on. */
    private fun put(task: JSONObject) {
        val all = tasks ?: return
        val id = task.text("id")
        landed = asked
        tasks = if (all.any { it.text("id") == id }) all.map { if (it.text("id") == id) task else it } else all + task
    }

    /** Switches a task on or off. The switch stands as it was pressed last, however fast: a press while the computer is told of the one before goes after it, and those
     * between are not sent. Why it did not change where that was refused; the switch is as before then. */
    suspend fun turn(id: String, on: Boolean): TaskRefusal? {
        wishes[id] = on
        if (!switching.add(id)) return null
        try {
            while (true) {
                val wish = wishes[id] ?: return null
                val why = attempt(if (wish) "resume" else "pause", id) { it?.let(::put) }
                if (why != null || task(id)?.optBoolean("on") != wish) fetch()
                // Pressed again meanwhile: that is what is wanted now.
                if (wishes[id] != wish) continue
                wishes -= id
                // Its answer can be lost and not the press.
                return why.takeIf { task(id)?.optBoolean("on") != wish }
            }
        } finally {
            switching -= id
        }
    }

    /** `run`, `stop`, `duplicate` or `remove` of task [id]. [taken] is called as soon as the computer has it, with the task as it is then: the new one for a copy, none
     * for one that is gone. Why it was not done, where it was not. While a task is on an order another press for it counts for nothing.
     *
     * A run that was begun, or told to stop, shows a moment after: the order stands until it does. */
    suspend fun order(verb: String, id: String, pauses: List<Long> = FOLLOW, taken: (JSONObject?) -> Unit = {}): TaskRefusal? {
        if (id in orders) return null
        orders[id] = verb
        try {
            val before = tasks.orEmpty().map { it.text("id") }.toSet() + id
            val last = lastRun(task(id))
            fun shows(task: JSONObject) = if (verb == "run") task.optBoolean("running") || lastRun(task) != last else !task.optBoolean("running")
            var after: JSONObject? = null
            val why = attempt(verb, id) { after = it }
            // Its answer can be lost and not the order: how things stand there now tells.
            if (why != null) {
                if (!fetch() || why.words != null) return why
                after = if (verb == "duplicate") tasks.orEmpty().singleOrNull { it.text("id") !in before } else task(id)
                val done = when (verb) {
                    "remove" -> after == null
                    "duplicate" -> after != null
                    else -> after?.let(::shows) == true
                }
                if (!done) return why
            }
            if (verb == "remove") {
                landed = asked
                tasks = tasks?.filterNot { it.text("id") == id }
                told -= id
                taken(null)
                return null
            }
            after?.let(::put)
            taken(after)
            if (verb == "duplicate") return null
            for (pause in listOf(0L) + pauses) {
                delay(pause)
                fetch()
                fetchRuns(id)
                if (task(id)?.let(::shows) != false) break
            }
            return null
        } finally {
            orders -= id
        }
    }

    private fun lastRun(task: JSONObject?) = task?.optJSONObject("last")?.text("run")

    /** One thing asked of task [id], [done] with the task as it is after. Why it was not done, where no answer or a refusal came. */
    private suspend fun attempt(verb: String, id: String, done: (JSONObject?) -> Unit): TaskRefusal? {
        val answer = try {
            ask(arrayOf("tasks", verb, id))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            return TaskRefusal(error.remoteWords())
        }
        done(answer.optJSONObject("task")?.takeIf { it.text("id").isNotEmpty() })
        return null
    }

    companion object {
        const val UNKNOWN = "Unknown Projects command."
        const val OLDER = "Update Moonship on that computer to use Scheduled Tasks there."
        const val MOST = 200
        const val RUNS = 200
        /** An answer is news for so long, in ms. */
        private const val FRESH = 2_000L
        private const val MISSED = 5_000L
        private const val BUSY = 10_000L
        private const val IDLE = 60_000L
        /** When it is asked whether an order shows, in ms after each time before. */
        private val FOLLOW = listOf(500L, 1_000L, 2_000L, 4_000L)
    }
}

private fun asks(host: Computer): suspend (Array<out String>) -> JSONObject {
    val api = ProjectDirectory(host::request)
    return { args -> api.answer(*args) }
}

/** A computer's clock as its answer told it: its time now and its distance from UTC, both in seconds. */
internal class TaskClock(val now: Long, val zone: Int) {
    private val offset = ZoneOffset.ofTotalSeconds(zone)
    fun wall(at: Long): LocalDateTime = LocalDateTime.ofEpochSecond(at.coerceIn(-1L shl 40, 1L shl 40), 0, offset)
    /** How many of its days [at] is after today on its clock: 0 today, 1 tomorrow, -1 yesterday. */
    fun days(at: Long): Long = ChronoUnit.DAYS.between(wall(now).toLocalDate(), wall(at).toLocalDate())

    /** How far it is ahead of [phone]'s clock, in seconds: 0 where both show the same time. */
    fun ahead(phone: TaskClock): Int = zone - phone.zone

    companion object {
        /** This phone's own. */
        fun phone(): TaskClock {
            val now = Instant.now()
            return TaskClock(now.epochSecond, ZoneId.systemDefault().rules.getOffset(now).totalSeconds)
        }
    }
}

/** Its run waits for the person's answer. */
internal val JSONObject.asksPerson get() = optJSONObject("last")?.text("end") == "asking"

/** The one sign of a task: its run where one goes or waits, else how its last one ended. */
internal fun taskSign(task: JSONObject): Status = when {
    task.asksPerson -> Status.Question
    task.optBoolean("running") -> Status.Working
    else -> endSign(task.optJSONObject("last")?.text("end").orEmpty())
}

/** How a run ended, as a sign. One that was stopped or missed did not fail, one that switched its task off did, and one that was left out has none. */
internal fun endSign(end: String): Status = when (end) {
    "running" -> Status.Working
    "asking" -> Status.Question
    "done", "quiet" -> Status.Done
    "failed", "paused" -> Status.Failed
    "stopped", "missed" -> Status.Limit
    else -> Status.Idle
}

/** Its agent's plan stopped it, which is no failure. */
internal fun planStopped(run: JSONObject): Boolean {
    val why = run.text("why", 1000)
    return run.text("end") == "stopped" && (why == "Its agent's plan stopped it, which is no failure." || PLAN_REACHED.matches(why))
}

/** "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00." */
internal val PLAN_REACHED = Regex("Its agent reached its (.+?), which is no failure: (.+)\\.")

/** Every five minutes or more often, in minutes, as the form writes it: "30m", "2h"; none where it is no such words. */
internal fun everyMinutes(words: String): Long? {
    val n = words.dropLast(1).toLongOrNull()?.takeIf { it in 1..40_320 } ?: return null
    return when (words.lastOrNull()) {
        'm' -> n
        'h' -> n * 60
        else -> null
    }
}

/** The days of a week a task runs on, Monday first, from its computer's mask (bit 0 Sunday … bit 6 Saturday). */
internal fun weekDays(mask: Int): List<Int> = listOf(1, 2, 3, 4, 5, 6, 0).filter { mask and (1 shl it) != 0 }

/** Who made a task or drafted an issue, in the phone's language: in Turkish by the table's maker rows, else as [madeBy];
 * "a program" where the computer names no one. */
@androidx.compose.runtime.Composable
internal fun maker(by: String): String {
    if (by.isBlank()) return t(R.string.task_maker_none)
    val language = androidx.compose.ui.platform.LocalConfiguration.current.locales[0].language
    if (language != "tr") return madeBy(by)
    return EngineWords.of(androidx.compose.ui.platform.LocalContext.current, language)?.maker(by, older = true) ?: madeBy(by)
}

internal fun madeBy(by: String): String = when {
    by.startsWith("Terminal ") -> "a program in $by"
    by.startsWith("A program") -> "a" + by.removePrefix("A")
    else -> by
}
