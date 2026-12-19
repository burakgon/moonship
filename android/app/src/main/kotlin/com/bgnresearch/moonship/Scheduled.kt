package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import java.time.LocalDateTime
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** One computer's scheduled tasks as its Core keeps and runs them (part `tasks`, 0.29), read with `tasks list` and each
 * task's `tasks history ID`. Run Now, Stop Run, the switch, Duplicate and Delete are a person's to ask: a phone is one. A
 * computer before 0.29 knows no such words. */
internal class TaskBook(private val host: Computer) {
    var tasks by mutableStateOf<List<JSONObject>?>(null)
        private set
    /** Its computer's clock as its answer told it. */
    var clock by mutableStateOf(TaskClock(System.currentTimeMillis() / 1000, 0))
        private set
    /** Why its Core runs no task, or why the tasks file cannot be read: said first, in the colour of what waits. */
    var warning by mutableStateOf<String?>(null)
        private set
    /** The list could not be read: why. */
    var refused by mutableStateOf<String?>(null)
        private set
    /** Its Moonship is of before 0.29. */
    var older by mutableStateOf(false)
        private set
    var asking by mutableStateOf(false)
        private set
    /** Each task's runs, newest first, by its id. */
    val histories = mutableStateMapOf<String, List<JSONObject>>()
    /** What each conversation a task goes on in has now, by "AGENT ID"; an empty object where it could not be read. */
    val conversations = mutableStateMapOf<String, JSONObject>()
    private val api = ProjectDirectory(host::request)

    val able get() = host.board.able
    fun task(id: String) = tasks?.firstOrNull { it.text("id") == id }

    fun read() {
        if (!able || asking) return
        asking = true
        host.scope.launch {
            try {
                take(api.answer("tasks", "list"))
                refused = null
                older = false
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val words = host.wordsOf(error)
                older = words == UNKNOWN || words == OLDER
                refused = if (older) null else words
            } finally {
                asking = false
            }
        }
    }

    @androidx.annotation.VisibleForTesting
    internal fun take(answer: JSONObject) {
        tasks = (answer.opt("tasks") as? JSONArray).objects(MOST).filter { it.text("id").isNotEmpty() }
        clock = TaskClock(answer.whole("now").takeIf { it > 0 } ?: (System.currentTimeMillis() / 1000),
            (answer.opt("zone") as? Number)?.toInt()?.coerceIn(-18 * 3600, 18 * 3600) ?: 0)
        warning = answer.text("unreadable", 600).ifEmpty { if (answer.opt("clock") == false) answer.text("clockWhy", 600) else "" }.ifEmpty { null }
    }

    fun history(id: String) {
        host.scope.launch {
            try {
                histories[id] = (api.answer("tasks", "history", id).opt("runs") as? JSONArray).objects(RUNS)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            }
        }
    }

    /** What the conversation of a task has now, as a run there would meet it. */
    fun conversation(agent: String, id: String) {
        host.scope.launch {
            conversations["$agent $id"] = try {
                api.answer("tasks", "conversation", agent, id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                JSONObject()
            }
        }
    }

    /** What the computer reads of a schedule (`tasks when LINE`, 0.30): its words, the line and the next three runs, in its
     * clock's words; the computer's own words where it is wrong. */
    suspend fun preview(line: String): JSONObject = api.answer("tasks", "when", *line.split(' ').toTypedArray())

    /** One task as it is now (`tasks show`), as a form takes it anew. */
    suspend fun show(id: String): JSONObject? = api.answer("tasks", "show", id).optJSONObject("task")?.takeIf { it.text("id") == id }

    /** `tasks add` or `tasks edit` as a form made them (0.30): the task as it is after, or the computer's words where it
     * refused. */
    suspend fun save(args: List<String>): JSONObject? {
        val answer = api.answer(*args.toTypedArray())
        val task = answer.optJSONObject("task")?.takeIf { it.text("id").isNotEmpty() }
        // In the list at once, as it is now; the list is read anew behind it.
        if (task != null) {
            val id = task.text("id")
            val all = tasks.orEmpty()
            tasks = if (all.any { it.text("id") == id }) all.map { if (it.text("id") == id) task else it } else all + task
        }
        read()
        return task
    }

    /** `run`, `stop`, `pause`, `resume`, `duplicate` or `remove` of task [id]: the task as it is after, or the computer's
     * words where it refused. */
    suspend fun act(verb: String, id: String): JSONObject? {
        val answer = api.answer("tasks", verb, id)
        read()
        history(id)
        return answer.optJSONObject("task")
    }

    companion object {
        const val UNKNOWN = "Unknown Projects command."
        const val OLDER = "Update Moonship on that computer to use Scheduled Tasks there."
        const val MOST = 200
        const val RUNS = 200
    }
}

/** A computer's clock as its answer told it: its time now and its distance from UTC, both in seconds. */
internal class TaskClock(val now: Long, val zone: Int) {
    private val offset = ZoneOffset.ofTotalSeconds(zone)
    fun wall(at: Long): LocalDateTime = LocalDateTime.ofEpochSecond(at.coerceIn(-1L shl 40, 1L shl 40), 0, offset)
    /** How many of its days [at] is after today on its clock: 0 today, 1 tomorrow, -1 yesterday. */
    fun days(at: Long): Long = ChronoUnit.DAYS.between(wall(now).toLocalDate(), wall(at).toLocalDate())
}

/** A run's how, as its history says it after its end. */
internal fun runHow(how: String) = when (how) {
    "now" -> R.string.task_how_now
    "late" -> R.string.task_how_late
    "queued" -> R.string.task_how_queued
    else -> 0
}

/** How a run ended, in a person's words. */
internal fun runEnd(end: String) = when (end) {
    "running" -> R.string.task_end_running
    "asking" -> R.string.task_end_asking
    "done" -> R.string.task_end_done
    "quiet" -> R.string.task_end_quiet
    "failed" -> R.string.task_end_failed
    "stopped" -> R.string.task_end_stopped
    "skipped" -> R.string.task_end_skipped
    "missed" -> R.string.task_end_missed
    "paused" -> R.string.task_end_paused
    else -> 0
}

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

/** Who made a task or drafted an issue, as a sentence says it inside: "a program in Terminal 3". */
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

internal fun JSONObject.text(key: String, most: Int = 4096) = (opt(key) as? String)?.take(most).orEmpty()
internal fun JSONObject.whole(key: String) = (opt(key) as? Number)?.toLong()?.takeIf { it in 0..9_000_000_000_000_000L } ?: 0L
internal fun JSONArray?.objects(most: Int = 500): List<JSONObject> =
    if (this == null) emptyList() else (0 until minOf(length(), most)).mapNotNull { optJSONObject(it) }

/** Why a request failed, as its computer said it where it did. */
internal fun Exception.remoteWords(): String? = (this as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
