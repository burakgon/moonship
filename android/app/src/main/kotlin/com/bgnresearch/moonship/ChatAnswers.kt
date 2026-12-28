package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject

/** What a person chose and wrote for an agent's question (0.31, as the window's `talk/answers.rs` of 0.30.2): which of its questions is in
 * front, the choices of each, and one's own words and files for each. Those being written stand in the chat's field; here are the ones it was
 * answered with. */
internal data class QuestionDraft(
    val at: Int = 0,
    val chosen: Map<String, List<String>> = emptyMap(),
    /** Words that are the answer, or stand beside the choice that is, where the card takes both ([ChatAsk.Question.notes]). */
    val own: Map<String, String> = emptyMap(),
    val files: Map<String, List<ChatFile>> = emptyMap(),
    /** The questions the person passed over: they are not come back to by themselves. */
    val skipped: Set<String> = emptySet(),
) {
    /** One's own words, all of them, as they would go into the chat's field. */
    val words: String get() = own.keys.sorted().mapNotNull { own.getValue(it).trim().ifEmpty { null } }.joinToString("\n\n")
    /** All files, in the order of their questions. */
    val allFiles: List<ChatFile> get() = files.keys.sorted().flatMap { files.getValue(it) }

    /** Whether anything was given for [question]. */
    fun answers(question: String): Boolean = !chosen[question].isNullOrEmpty() || !own[question].isNullOrBlank() || !files[question].isNullOrEmpty()

    /** [words] and [added] given for [question] beside what it has. */
    fun with(question: String, words: String, added: List<ChatFile>) = copy(skipped = skipped - question,
        own = if (words.isEmpty()) own else own + (question to joined(own[question].orEmpty(), words)),
        files = if (added.isEmpty()) files else files + (question to files[question].orEmpty() + added))
    /** Neither words nor files for [question]. */
    fun without(question: String) = copy(own = own - question, files = files - question)

    fun json(): JSONObject = JSONObject().put("at", at)
        .put("chosen", JSONObject().apply { for ((question, choices) in chosen) put(question, JSONArray(choices)) })
        .put("own", JSONObject().apply { for ((question, words) in own) put(question, words) })
        .apply { if (files.isNotEmpty()) put("files", JSONObject().apply { for ((question, all) in files) put(question, JSONArray(all.map { it.json() })) }) }
        .apply { if (skipped.isNotEmpty()) put("skipped", JSONArray(skipped)) }

    companion object {
        fun of(json: JSONObject) = QuestionDraft(json.optInt("at"), json.optJSONObject("chosen").lists(),
            json.optJSONObject("own")?.let { own -> own.keys().asSequence().associateWith { own.optString(it) } }.orEmpty(),
            json.optJSONObject("files")?.let { files ->
                files.keys().asSequence().associateWith { question ->
                    files.optJSONArray(question)?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty().map(ChatFile::of).filter { it.file.isFile }
                }.filterValues { it.isNotEmpty() }
            }.orEmpty(), json.optJSONArray("skipped")?.let { all -> (0 until all.length()).map(all::optString) }.orEmpty().toSet())
    }
}

/** What a question was answered with, by each of its own: the choices and all words, and, where that was from this phone, the names of the files. */
internal class GivenAnswer(private val words: Map<String, List<String>>, private val files: Map<String, List<String>> = emptyMap()) {
    /** What of [draft] is no part of it. */
    fun rest(draft: QuestionDraft): QuestionDraft = draft.copy(own = draft.own.filter { (question, own) -> own.trim() !in words[question].orEmpty() },
        files = draft.files.mapValues { (question, all) ->
            val gone = files[question].orEmpty().toMutableList()
            all.filterNot { gone.remove(it.name) }
        }.filterValues { it.isNotEmpty() })
}

/** The lists of an object of lists, by name. */
internal fun JSONObject?.lists(): Map<String, List<String>> {
    val from = this ?: return emptyMap()
    return from.keys().asSequence().associateWith { name ->
        from.optJSONArray(name)?.let { all -> (0 until all.length()).map { all.optString(it) } }.orEmpty()
    }
}

/** The chat's field as the keeper of answers touches it: its words with the files beside them, and the line it says over them. */
internal interface AnswerField {
    var text: String
    var files: List<ChatFile>
    var note: FieldNote?
}

/** What makes a question card the same one: what it asks and offers, never its id; none for a card that is no question. */
internal fun questionPrint(ask: JSONObject): String? {
    if (ask.optString("of") != "choose") return null
    val questions = JSONArray()
    val all = ask.optJSONArray("questions") ?: JSONArray()
    for (i in 0 until minOf(all.length(), 64)) {
        val q = all.optJSONObject(i) ?: continue
        val choices = JSONArray()
        val list = q.optJSONArray("choices") ?: JSONArray()
        for (j in 0 until minOf(list.length(), 256)) list.optJSONObject(j)?.let { c ->
            choices.put(JSONObject().put("id", c.optString("id")).put("name", c.optString("name")))
        }
        questions.put(JSONObject().put("title", q.optString("title")).put("own", q.optBoolean("own")).put("many", q.optBoolean("many"))
            .put("choices", choices))
    }
    return JSONObject().put("title", ask.optString("title")).put("questions", questions).toString()
}

/** What a person chose and wrote for the questions of one chat, kept on this phone with the conversation, not with the card on screen:
 * it outlives the screen, a turn of the phone, a fold, a reconnect and the app itself.
 *
 * A question is known by its words and choices, not its id: shown again under a new id, or after a moment in which it was
 * not told, it keeps everything. One answered is never carried nor kept; where somebody else gave that answer, one's own words
 * that are no part of it go into the chat's field, after what stands there, which says so. One that really went (not told for
 * [LINGER] ms) leaves its words there too; asked again, they go back to it where the field was not written on since, else they
 * stay in the field alone. While a question stays in sight that the agent no longer asks, it takes no answer ([LINGERS]). [now]
 * is the clock in milliseconds. */
internal class QuestionKeeper(private val keep: ChatKeep, private val now: () -> Long) {
    /** [sent]: its answer is on its way, and what was written for it with that. This is not kept: one that was on its way as the app
     * ended may never have gone. */
    private data class Followed(val id: String, val print: String, val draft: QuestionDraft = QuestionDraft(), val sent: Boolean = false)
    /** One that went, with what the field's words were before it took those of it, and after. Its files went there, too. */
    private class Left(val print: String, val draft: QuestionDraft, val moved: Pair<String, String>?)

    private var followed by mutableStateOf<Followed?>(null)
    private val left = ArrayList<Left>()
    /** Goes up with each question that is asked, and not where one goes on under another id. */
    var turn = 0
        private set
    /** The question in sight a moment after the agent no longer told it, and until when. */
    private var lingering: Pair<String, Long>? = null

    init {
        val kept = keep.questions
        kept?.optJSONObject("asked")?.let { followed = Followed(it.optString("id"), it.optString("print"), QuestionDraft.of(it.optJSONObject("draft") ?: JSONObject())) }
        kept?.optJSONArray("left")?.let { all ->
            for (i in 0 until all.length()) all.optJSONObject(i)?.let { one ->
                val after = one.opt("after") as? String
                left += Left(one.optString("print"), QuestionDraft.of(one.optJSONObject("draft") ?: JSONObject()), after?.let { one.optString("before") to it })
            }
        }
    }

    private fun save() {
        // One nobody has touched yet is asked anew as it is told again.
        val asked = followed?.takeIf { it.draft != QuestionDraft() }
        keep.questions = if (asked == null && left.isEmpty()) null else JSONObject()
            .putOpt("asked", asked?.let { JSONObject().put("id", it.id).put("print", it.print).put("draft", it.draft.json()) })
            .put("left", JSONArray(left.map { one ->
                JSONObject().put("print", one.print).put("draft", one.draft.json()).putOpt("before", one.moved?.first).putOpt("after", one.moved?.second)
            }))
    }

    /** What was chosen and written for the question [id] on screen. */
    fun draft(id: String): QuestionDraft = followed?.takeIf { it.id == id }?.draft ?: QuestionDraft()

    fun update(id: String, draft: QuestionDraft) {
        followed = followed?.takeIf { it.id == id }?.copy(draft = draft) ?: return
        save()
    }

    /** The answer of [id] is on its way: one answered is never carried nor kept, whatever comes after. */
    fun sent(id: String) {
        followed = followed?.takeIf { it.id == id }?.copy(sent = true) ?: return
    }

    /** The chat took the answer of [id]. The next question mostly comes before it says so, and nothing of that one is undone. */
    fun accepted(id: String) {
        val over = followed?.takeIf { it.id == id } ?: return
        done(over)
        save()
    }

    /** The answer of [id] did not go: it is still open, with all that was chosen and written. Where it went meanwhile, answered by somebody
     * else or withdrawn, one's own words of what was [given] are in the field. */
    fun unsent(id: String, given: QuestionDraft, field: AnswerField) {
        val asked = followed?.takeIf { it.id == id }
        if (asked != null) followed = asked.copy(sent = false) else toField(given, field)
    }

    /** The conversation is over, or this phone leaves it, and what it asked with it: one's own words for that are in the field. */
    fun end(field: AnswerField) {
        followed?.let { toField(it.draft, field) }
        followed = null
        lingering = null
        save()
    }

    /** Whether the question [id] stays in sight only for a moment: it takes no answer. */
    fun lingers(id: String): Boolean = lingeringId() == id

    /** The id of the question in sight while the agent does not ask it, for the moment it lingers. */
    fun lingeringId(): String? = lingering?.takeIf { now() < it.second }?.first

    /** What the chat tells now: the question asked ([id] and its [print]), or none; [answered] says what an id was answered with, here or
     * elsewhere, and none where it was not. Returns when to ask again, in ms from now, while one lingers. */
    fun told(id: String?, print: String?, answered: (String) -> GivenAnswer?, field: AnswerField): Long? {
        val over = followed
        if (over != null && id == over.id) {
            lingering = null
            return null
        }
        val given = over?.let { answered(it.id) }
        val gone = over != null && (over.sent || given != null)
        if (id != null && print != null) {
            lingering = null
            if (over != null && !gone && over.print == print) followed = over.copy(id = id)
            else {
                if (over != null) if (gone) answered(over, given, field) else leave(over, field)
                followed = takenUp(id, print, field) ?: Followed(id, print)
                turn++
            }
            save()
            return null
        }
        if (over == null) return null
        if (gone) answered(over, given, field)
        else {
            // No longer told: it stays in sight a moment, as it was, then it really went.
            val until = lingering?.takeIf { it.first == over.id }?.second ?: (now() + LINGER).also { lingering = over.id to it }
            val wait = until - now()
            if (wait > 0) return wait
            leave(over, field)
        }
        followed = null
        lingering = null
        save()
        return null
    }

    /** [over] was answered with [given]. Sent from here, that is what was written for it, or this phone hears that it was not taken. */
    private fun answered(over: Followed, given: GivenAnswer?, field: AnswerField) {
        if (!over.sent) {
            val rest = given?.rest(over.draft) ?: over.draft
            toField(rest, field)
            for (file in over.draft.allFiles - rest.allFiles.toSet()) file.file.delete()
        }
        done(over)
    }

    private fun done(over: Followed) {
        left.removeAll { it.print == over.print }
        followed = null
        lingering = null
    }

    /** One that went: kept, with its own words in the field. */
    private fun leave(over: Followed, field: AnswerField) {
        val moved = toField(over.draft, field)
        left.removeAll { it.print == over.print }
        if (left.size >= LEFT_MOST) left.removeAt(0)
        left.add(Left(over.print, over.draft, moved))
    }

    private fun takenUp(id: String, print: String, field: AnswerField): Followed? {
        val at = left.indexOfFirst { it.print == print }
        if (at < 0) return null
        val was = left.removeAt(at)
        val moved = was.moved ?: return Followed(id, print, was.draft)
        val files = was.draft.allFiles.map { it.file.path }.toSet()
        // The field was written on since: what went there stays there alone, never in two places. So does all of what was sent with it.
        if (field.text != moved.second || !field.files.map { it.file.path }.containsAll(files)) return Followed(id, print, was.draft.copy(own = emptyMap(), files = emptyMap()))
        if (field.text != moved.first) field.text = moved.first
        if (files.isNotEmpty()) field.files = field.files.filter { it.file.path !in files }
        if (field.note == FieldNote.Question) field.note = null
        return Followed(id, print, was.draft)
    }

    /** One's own words and files for a question that went: in the field, after what stands there, and the field says so. */
    private fun toField(given: QuestionDraft, field: AnswerField): Pair<String, String>? {
        val words = given.words
        val files = given.allFiles
        if (words.isBlank() && files.isEmpty()) return null
        val before = field.text
        val after = joined(before, words)
        if (after != before) field.text = after
        if (files.isNotEmpty()) field.files = field.files + files
        field.note = FieldNote.Question
        return before to after
    }

    companion object {
        const val LINGER = 3_000L
        private const val LEFT_MOST = 8
        const val LINGERS = "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays."
    }
}
