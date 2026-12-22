package com.bgnresearch.moonship

import org.json.JSONArray
import org.json.JSONObject

/** What a person chose and wrote for an agent's question (0.31, as the window's `talk/answers.rs` of 0.30.2): where they are in
 * it, the choices of each of its questions, their own words, and whether they were writing them. */
internal data class QuestionDraft(
    val at: Int = 0,
    val chosen: Map<String, List<String>> = emptyMap(),
    val own: Map<String, String> = emptyMap(),
    val writing: Boolean = false,
) {
    /** One's own words, all of them, as they would go into the chat's field. */
    val words: String get() = own.values.map { it.trim() }.filter { it.isNotEmpty() }.joinToString("\n\n")
}

/** The chat's field as the keeper of answers touches it: its words, and the line it says over them. */
internal interface AnswerField {
    var text: String
    var note: String?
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

/** What a person chose and wrote for the questions of one chat, kept with the chat (its [ChatRoom], which outlives the
 * screen, a turn of the phone, a fold, the app in the background and a reconnect), not with the card on screen.
 *
 * A question is known by its words and choices, not its id: shown again under a new id, or after a moment in which it was
 * not told, it keeps everything. One answered is never carried nor kept. One that really went (not told for [LINGER] ms)
 * leaves its own words in the chat's field, after what stands there, with [MOVED]; asked again, the words go back into its
 * row where the field was not written on since, else they stay in the field alone. While a question stays in sight that the
 * agent no longer asks, it takes no answer ([LINGERS]). [now] is the clock in milliseconds. */
internal class QuestionKeeper(private val now: () -> Long) {
    private class Followed(var id: String, val print: String, var draft: QuestionDraft, var sent: Boolean = false)
    private class Left(val print: String, val draft: QuestionDraft, val moved: Pair<String, String>?)

    private var followed: Followed? = null
    private val left = ArrayList<Left>()
    /** The question in sight a moment after the agent no longer told it, and until when. */
    var lingering: Pair<String, Long>? = null
        private set
    /** Something changed that the screen shows. */
    var revision = 0
        private set

    /** What was chosen and written for the question [id] on screen. */
    fun draft(id: String): QuestionDraft = followed?.takeIf { it.id == id }?.draft ?: QuestionDraft()

    fun update(id: String, draft: QuestionDraft) {
        val f = followed?.takeIf { it.id == id } ?: return
        f.draft = draft
        revision++
    }

    /** The answer of [id] was sent: one answered is never carried nor kept, whatever comes after. */
    fun sent(id: String) {
        followed?.takeIf { it.id == id }?.sent = true
    }

    /** The answer of [id] did not go: it is still open, with all that was chosen and written. Where it went meanwhile, answered by somebody
     * else or withdrawn, one's own words of what was [given] are in the field. */
    fun unsent(id: String, given: QuestionDraft, field: AnswerField) {
        val asked = followed?.takeIf { it.id == id }
        if (asked != null) asked.sent = false
        else {
            wordsToField(given.words, field)
            revision++
        }
    }

    /** The chat is gone, and with it what it asked: one's own words for that are in the field. */
    fun end(field: AnswerField) {
        followed?.let { wordsToField(it.draft.words, field) }
        followed = null
    }

    /** Whether the question [id] stays in sight only for a moment: it takes no answer. */
    fun lingers(id: String): Boolean = lingering?.let { (shown, until) -> shown == id && now() < until } == true

    /** The id of the question in sight while the agent does not ask it, for the moment it lingers. */
    fun lingeringId(): String? = lingering?.takeIf { now() < it.second }?.first

    /** What the chat tells now: the question asked ([id] and its [print]), or none; [answered] says whether an id was answered,
     * here or elsewhere. Returns when to ask again, in ms from now, while one lingers. */
    fun told(id: String?, print: String?, answered: (String) -> Boolean, field: AnswerField): Long? {
        val over = followed
        if (over != null && id == over.id) {
            if (lingering != null) { lingering = null; revision++ }
            return null
        }
        val gone = over != null && (over.sent || answered(over.id))
        if (id != null && print != null) {
            if (over != null && !gone && over.print == print) {
                // Asked on under another id, or again after a moment: as it was.
                over.id = id
                lingering = null
                revision++
                return null
            }
            if (over != null) leave(over, gone, field)
            followed = takenUp(id, print, field) ?: Followed(id, print, QuestionDraft())
            lingering = null
            revision++
            return null
        }
        if (over == null) return null
        if (gone) {
            followed = null
            lingering = null
            revision++
            return null
        }
        // No longer told: it stays in sight a moment, as it was, then it really went.
        val until = lingering?.takeIf { it.first == over.id }?.second ?: (now() + LINGER).also { lingering = over.id to it; revision++ }
        val wait = until - now()
        if (wait > 0) return wait
        leave(over, false, field)
        followed = null
        lingering = null
        revision++
        return null
    }

    /** One that went: kept with its own words in the field, unless it was answered. */
    private fun leave(over: Followed, answered: Boolean, field: AnswerField) {
        if (answered) return
        val moved = wordsToField(over.draft.words, field)
        left.removeAll { it.print == over.print }
        if (left.size >= LEFT_MOST) left.removeAt(0)
        left.add(Left(over.print, over.draft, moved))
    }

    private fun takenUp(id: String, print: String, field: AnswerField): Followed? {
        val at = left.indexOfFirst { it.print == print }
        if (at < 0) return null
        val was = left.removeAt(at)
        var draft = was.draft
        val moved = was.moved
        if (moved != null) {
            if (field.text == moved.second) {
                field.text = moved.first
                if (field.note == MOVED) field.note = null
            } else {
                // The field was written on since: the words stay there alone, never in two places.
                draft = draft.copy(own = emptyMap(), writing = false)
            }
        }
        return Followed(id, print, draft)
    }

    /** One's own words for a question that went: in the field, after what stands there, and the field says so. */
    private fun wordsToField(words: String, field: AnswerField): Pair<String, String>? {
        if (words.isBlank()) return null
        val before = field.text
        val after = if (before.isBlank()) words else before.trimEnd() + "\n\n" + words
        field.text = after
        field.note = MOVED
        return before to after
    }

    /** All of it, for the chat of the same Terminal made next. */
    fun takeFrom(other: QuestionKeeper) {
        followed = other.followed
        left.clear()
        left.addAll(other.left)
        lingering = other.lingering
        revision++
    }

    companion object {
        const val LINGER = 3_000L
        private const val LEFT_MOST = 8
        const val MOVED = "The question went before it was answered: what you wrote for it is in the field."
        const val LINGERS = "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays."
    }
}
