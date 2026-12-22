package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.Conversation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Why a form did not go. */
internal sealed interface TaskWhy {
    data class Lacks(val what: TaskLack) : TaskWhy
    /** Its computer did not take it, in the words of that one. */
    data class Said(val words: String) : TaskWhy
    /** No answer came. It may have been taken all the same, and is looked for before it goes once more. */
    data object Silent : TaskWhy
    /** Its schedule has no run ahead: the person is asked whether that is meant so. */
    data object Never : TaskWhy
}

/** What a new task was sent as, and the tasks its computer had before. By these it is found there where the answer was lost. */
internal data class SentTask(val name: String, val words: String, val known: Set<String>) {
    /** The task it became, where the computer made it. */
    fun made(tasks: List<JSONObject>): JSONObject? =
        tasks.firstOrNull { it.text("id") !in known && it.text("name", 200) == name && it.text("words", 20_000) == words }
}

/** A task's form as it is being filled in, and what it was begun from. It is not the page's that shows it: that can be left at any time, also while the form is on its
 * way, and what was written stays here until its computer has it or the person lets it go. */
@Stable
internal class TaskDraft(
    computer: String,
    /** The task it changes; null for a new one. */
    val editing: String? = null,
    stamp: String = "",
    files: Int = 0,
    start: TaskFields,
    now: TaskFields = start,
    sent: SentTask? = null,
) {
    /** The computer it is for, by its id. */
    var computer by mutableStateOf(computer)
        private set
    /** What the computer said of the task as the form was begun on it. Sent along with a change it tells whether there was another one since. */
    var stamp = stamp
        private set
    /** How many files the task has. They go with its words as they are. */
    var files by mutableIntStateOf(files)
        private set
    /** The form as it was begun. */
    var start by mutableStateOf(start)
        private set
    /** What was chosen in it. What is typed stands in its fields. */
    var chosen by mutableStateOf(now)
        private set

    val name = TextFieldState(now.name)
    val words = TextFieldState(now.words)
    val branch = TextFieldState(now.branch)
    val cron = TextFieldState(now.cron)
    val check = TextFieldState(now.check)
    val every = TextFieldState(digits(now.every))

    /** The new task as it was sent, until its computer has answered. */
    var sent = sent
        private set
    /** It is on its way. */
    var going by mutableStateOf(false)
        private set
    var why by mutableStateOf<TaskWhy?>(null)
    /** The page that shows it now. */
    var page: Panel? = null
    /** The chat a repeated message was said in, by its agent and Terminal, until the computer tells which conversation that is. */
    var held: Pair<String, Int>? = null

    /** The form as it stands. */
    fun form(): TaskFields = chosen.copy(name = name.said, words = words.said, branch = branch.said, cron = cron.said, check = check.said,
        every = every.said.toIntOrNull() ?: 0)

    /** Its schedule, as the computer reads one. */
    val line by derivedStateOf { form().line() }
    /** Something was written or chosen since it was begun. */
    val changed get() = form().changedSince(start)

    fun choose(next: TaskFields.() -> TaskFields) {
        chosen = chosen.next()
    }

    /** Shows [next], what is typed too. */
    private fun put(next: TaskFields) {
        chosen = next
        for ((field, text) in listOf(name to next.name, words to next.words, branch to next.branch, cron to next.cron, check to next.check, every to digits(next.every)))
            if (field.said != text) field.setTextAndPlaceCursorAtEnd(text)
    }

    /** The project a new one begins with, where its computer told of those only after it was begun; and the [profile], given where the one it began with is not there. */
    fun begin(project: String, profile: String?) {
        if (editing != null) return
        if (start.project.isEmpty() && chosen.project.isEmpty()) {
            start = start.copy(project = project)
            choose { copy(project = project) }
        }
        if (profile != null && chosen.profile == start.profile) {
            start = start.copy(profile = profile)
            choose { copy(profile = profile) }
        }
    }

    /** The conversation of a repeated message's chat, once the computer has listed it, where a task can add messages to it. */
    fun listed(rows: List<Conversation>) {
        val (agent, terminal) = held ?: return
        val row = rows.firstOrNull { it.terminal == terminal && it.agent == agent } ?: return
        held = null
        if (!row.chat) return
        start = start.copy(agent = row.agent, conversation = row.id, title = row.title)
        if (chosen.conversation.isEmpty()) choose { copy(agent = row.agent, conversation = row.id, title = row.title) }
    }

    /** A new one goes on, on another computer. Projects, conversations and models are that one's own; [profile] is given where the one that was chosen is not there. */
    fun move(to: String, project: String, profile: String?) {
        computer = to
        start = start.copy(project = project, profile = profile ?: start.profile)
        choose { copy(project = project, profile = profile ?: this.profile, agent = "", conversation = "", title = "", model = "", effort = "") }
        branch.setTextAndPlaceCursorAtEnd("")
        held = null
        sent = null
        why = null
    }

    /** The task was changed elsewhere: the form shows it as it is now, with what was written and chosen here over it. */
    private fun retake(task: JSONObject, now: TaskFields) {
        put(form().over(start, now))
        start = now
        stamp = task.text("edited", 64)
        files = filesOf(task)
    }

    /** Sends it to the computer of [book]: the id of the task that was made or changed, null where it did not go, and [why] then. [sure]: that its schedule has no run
     * ahead was asked about already. [seen] is what the computer said of the schedule, where that is known. [keep] comes back once it is written down as it is. */
    suspend fun send(book: TaskBook, sure: Boolean, seen: TaskPreview?, keep: suspend () -> Unit): String? {
        if (going) return null
        why = form().lack?.let { TaskWhy.Lacks(it) }
        if (why != null) return null
        going = true
        try {
            if (!sure && ends(book, seen)) {
                why = TaskWhy.Never
                return null
            }
            return if (editing == null) add(book, keep) else change(book, editing)
        } finally {
            going = false
        }
    }

    /** Whether its schedule has no run ahead. One that a change leaves as it is, is not asked about. */
    private suspend fun ends(book: TaskBook, seen: TaskPreview?): Boolean {
        if (editing != null && line == start.line()) return false
        val told = seen?.takeIf { it.line == line } ?: book.foresee(line) ?: return false
        return told.wrong == null && told.next.isEmpty()
    }

    private suspend fun add(book: TaskBook, keep: suspend () -> Unit): String? {
        val form = form()
        // What is there now has to be known, for the one that is made to be told apart from it.
        if ((sent != null || book.tasks == null) && !book.fetch()) {
            why = TaskWhy.Silent
            return null
        }
        val before = sent
        before?.made(book.tasks.orEmpty())?.let { return goOn(book, it, form) }
        val now = SentTask(form.kept, form.words, before?.known ?: book.tasks.orEmpty().map { it.text("id") }.toSet())
        sent = now
        keep()
        val refused = attempt { return book.save(form.add())?.text("id").orEmpty() }
        if (refused == null) {
            // No answer is no refusal: it can have been made.
            if (book.fetch()) now.made(book.tasks.orEmpty())?.let { return it.text("id") }
        } else sent = null
        why = refused ?: TaskWhy.Silent
        return null
    }

    /** It was made though no answer came. What was changed in the form since goes to it as a change. */
    private suspend fun goOn(book: TaskBook, task: JSONObject, form: TaskFields): String? {
        val id = task.text("id")
        val there = TaskFields.of(task, form.date)
        if (!form.changedSince(there)) return id
        why = attempt {
            book.save(form.edit(id, task.text("edited", 64), there))
            return id
        } ?: TaskWhy.Silent
        return null
    }

    private suspend fun change(book: TaskBook, id: String): String? {
        val form = form()
        val refused = attempt {
            book.save(form.edit(id, stamp, start))
            return id
        }
        val task = if (book.fetch()) book.task(id) else null
        if (task != null) {
            val now = TaskFields.of(task, start.date)
            // It says so already: this change arrived without its answer, or the same one was made there.
            if (!form.changedSince(now)) return id
            if (refused?.words == CHANGED_ELSEWHERE) retake(task, now)
        }
        why = refused ?: TaskWhy.Silent
        return null
    }

    /** What the computer said where it refused to do [what]; null where no answer came. */
    private inline fun attempt(what: () -> Unit): TaskWhy.Said? {
        try {
            what()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            return error.remoteWords()?.let { TaskWhy.Said(it) }
        }
        return null
    }

    /** Its computer has it as it is written here: it was left on its way, and no answer came. */
    fun arrived(tasks: List<JSONObject>): Boolean {
        val task = if (editing == null) sent?.made(tasks) else tasks.firstOrNull { it.text("id") == editing }
        return task != null && !form().changedSince(TaskFields.of(task, start.date))
    }

    fun json(): JSONObject = JSONObject().put("computer", computer).put("editing", editing).put("stamp", stamp).put("files", files).put("start", start.json())
        .put("form", form().json()).put("sent", sent?.let { JSONObject().put("name", it.name).put("words", it.words).put("known", JSONArray(it.known)) })

    companion object {
        /** What the computer says where the task was changed since the form was begun on it. */
        const val CHANGED_ELSEWHERE = "Changed elsewhere: the form shows the task as it is now."

        /** The form that changes [task]. */
        fun of(computer: String, task: JSONObject, today: String) =
            TaskDraft(computer, task.text("id", 64), task.text("edited", 64), filesOf(task), TaskFields.of(task, today))

        fun of(kept: JSONObject): TaskDraft? {
            val start = kept.optJSONObject("start")?.let { TaskFields.restored(it) } ?: return null
            val form = kept.optJSONObject("form")?.let { TaskFields.restored(it) } ?: return null
            val sent = kept.optJSONObject("sent")?.let { was ->
                val known = was.optJSONArray("known") ?: JSONArray()
                SentTask(was.optString("name"), was.optString("words"), (0 until known.length()).map { known.optString(it) }.toSet())
            }
            return TaskDraft(kept.optString("computer"), kept.optString("editing").ifEmpty { null }, kept.optString("stamp"), kept.optInt("files"), start, form, sent)
        }

        private fun filesOf(task: JSONObject) = task.optJSONArray("filePaths")?.length() ?: 0
        private fun digits(count: Int) = if (count > 0) count.toString() else ""
        private val TextFieldState.said get() = text.toString()
    }
}

/** Where the forms that have not gone lie on this phone. */
internal interface TaskShelf {
    var rows: String?
    /** Comes back once what was put here is on the disk. */
    suspend fun settle()
}

internal class TaskPreferences(context: Context) : TaskShelf {
    private val file = context.getSharedPreferences("tasks", Context.MODE_PRIVATE)
    override var rows: String?
        get() = file.getString(FORMS, null)
        set(value) = file.edit { if (value == null) remove(FORMS) else putString(FORMS, value) }

    // A change that is waited for comes after all those that are not yet on the disk, also where nothing is in it.
    override suspend fun settle() = withContext(Dispatchers.IO) { file.edit(commit = true) {} }

    private companion object {
        const val FORMS = "forms"
    }
}

/** The forms of tasks that were begun and have not gone, the last one left first. All windows of the app have the same, and they are on the phone too, for when the
 * system ends the app. Nothing here lets go of what was written: that is the computer's to take, or the person's to discard. */
internal class TaskDrafts(private val shelf: TaskShelf) {
    private var written = shelf.rows
    private val all = ArrayList<TaskDraft>()

    init {
        val rows = try { written?.let { JSONArray(it) } } catch (_: JSONException) { null }
        rows.objects(MOST).mapNotNullTo(all) { TaskDraft.of(it) }
    }

    /** Writes down what is in them by now. */
    fun keep() {
        val rows = all.filter { it.changed || it.sent != null }.map { it.json() }
        val now = if (rows.isEmpty()) null else JSONArray(rows).toString()
        if (now == written) return
        written = now
        shelf.rows = now
    }

    fun begin(draft: TaskDraft): TaskDraft {
        all.add(0, draft)
        // Those that were left longest ago make room.
        while (all.size > MOST) all.removeAt(all.indexOfLast { it.page == null && !it.going }.takeIf { it > 0 } ?: break)
        return draft
    }

    /** The last one left that is [wanted], of those that no page shows. One that its computer has after all is none of them: [tasks] tells what that has. */
    fun find(tasks: (String) -> List<JSONObject>?, wanted: (TaskDraft) -> Boolean): TaskDraft? {
        for (draft in all.filter { it.page == null && wanted(it) }) {
            if (draft.going || !draft.arrived(tasks(draft.computer).orEmpty())) return draft
            end(draft)
        }
        return null
    }

    /** It is neither sent nor let go. */
    fun holds(draft: TaskDraft) = draft in all

    /** Its page was left. It waits for the next time where something was written in it. */
    fun left(draft: TaskDraft) {
        draft.page = null
        // What was only asked of the one who wrote it is asked again as it is to go.
        if (draft.why is TaskWhy.Lacks || draft.why == TaskWhy.Never) draft.why = null
        if (!all.remove(draft)) return
        if (draft.changed || draft.going) all.add(0, draft)
        keep()
    }

    /** Its computer has it, or the person let it go. */
    fun end(draft: TaskDraft) {
        all.remove(draft)
        keep()
    }

    /** What was written to change a task that is no more. */
    fun forget(computer: String, task: String) {
        all.removeAll { it.computer == computer && it.editing == task }
        keep()
    }

    /** Sends [draft], and lets go of it once its computer has it. */
    suspend fun send(draft: TaskDraft, book: TaskBook, sure: Boolean = false, seen: TaskPreview? = null): String? {
        val id = draft.send(book, sure, seen) {
            keep()
            shelf.settle()
        }
        if (id != null) end(draft) else keep()
        return id
    }

    companion object {
        /** As many wait at a time. */
        const val MOST = 20

        private var ours: TaskDrafts? = null
        fun of(context: Context): TaskDrafts = ours ?: TaskDrafts(TaskPreferences(context.applicationContext)).also { ours = it }
    }
}
