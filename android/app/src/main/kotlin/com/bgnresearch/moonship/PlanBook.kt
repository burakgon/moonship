package com.bgnresearch.moonship

import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/** What a person wrote on lines of a plan that an agent asks to start on. It goes with the answer to that plan, a yes too. A plan does not change:
 * another is another text of the chat, and has no notes. */
internal data class PlanNote(
    val id: String,
    /** The plan's text, and the card that asks about it, by their ids there. */
    val plan: String,
    val ask: String,
    /** Its first line and its last, counted from 1 in that text, and what they say there. */
    val from: Int,
    val to: Int,
    val lines: List<String>,
    val text: String = "",
    val fate: Fate = Fate.Waits,
) {
    sealed interface Fate {
        data object Waits : Fate
        data class Sent(val at: Long) : Fate
        /** The agent asked about its plan no more: its words went into the chat's field. */
        data object Moved : Fate
    }

    val span get() = from..to
    val waits get() = fate == Fate.Waits
    val blank get() = text.isBlank()

    /** It is on other [lines] of its plan from now on; none where the text has no such lines, or a note takes not so many. */
    fun on(lines: IntRange, saying: String): PlanNote? {
        val all = ChatMarkdown.lines(saying)
        if (lines.isEmpty() || lines.first < 1 || lines.last > all.size || lines.last - lines.first >= LINES) return null
        return copy(from = lines.first, to = lines.last, lines = all.slice(lines.first - 1 until lines.last))
    }

    /** The same for the agent and for a field: its lines by their numbers, what they say, and the note. */
    val told: String get() =
        (listOf(if (from == to) "Line $from" else "Lines $from–$to") + lines.map { "> $it".trimEnd() } + text.trim()).joinToString("\n")

    /** Whether [words], those of an answer to a plan, have it among them: it went with that answer, whichever device gave it. */
    fun went(words: String): Boolean {
        val told = ". $told"
        var at = words.indexOf(told)
        while (at >= 0) {
            val after = at + told.length
            if (after == words.length || words.startsWith("\n\n", after)) return true
            at = words.indexOf(told, at + 1)
        }
        return false
    }

    fun json(): JSONObject = JSONObject().put("id", id).put("plan", plan).put("ask", ask).put("from", from).put("to", to).put("lines", JSONArray(lines)).put("text", text).apply {
        when (fate) {
            Fate.Waits -> Unit
            is Fate.Sent -> put("sent", fate.at)
            Fate.Moved -> put("moved", true)
        }
    }

    companion object {
        /** The lines one note is on, at most. */
        const val LINES = 400
        /** How long all that go with one answer are at most, in bytes: what else is said with it is not counted. */
        const val MOST = 15_872

        /** A new one on [lines] of [plan], which is [saying] them, while the card [ask] asks about it. */
        fun of(lines: IntRange, plan: String, saying: String, ask: String, text: String = ""): PlanNote? =
            PlanNote(UUID.randomUUID().toString(), plan, ask, 0, 0, emptyList(), text).on(lines, saying)

        fun of(json: JSONObject): PlanNote {
            val lines = json.getJSONArray("lines")
            return PlanNote(json.getString("id"), json.getString("plan"), json.getString("ask"), json.getInt("from"), json.getInt("to"), List(lines.length(), lines::getString),
                json.getString("text"), if (json.has("sent")) Fate.Sent(json.getLong("sent")) else if (json.has("moved")) Fate.Moved else Fate.Waits)
        }

        /** What an answer to a plan takes along: its [notes], in the order of its lines, and then [words], what else is said with it. None where the notes are too
         * much for one message; empty where there is nothing. */
        fun message(notes: List<PlanNote>, words: String = ""): String? {
            val told = ordered(notes).mapIndexed { at, note -> "${at + 1}. ${note.told}" }
            val parts = if (told.isEmpty()) told else listOf("My notes on your plan. The quoted lines are the plan's.") + told
            if (parts.joinToString("\n\n").toByteArray().size > MOST) return null
            return (parts + words.trim()).filter { it.isNotEmpty() }.joinToString("\n\n")
        }

        /** By their first line, their last, and which was written first. */
        fun ordered(notes: List<PlanNote>): List<PlanNote> = notes.sortedWith(compareBy(PlanNote::from, PlanNote::to))
    }
}

/** The notes on the plans of a conversation. They are kept with it on this phone, and not with a view: no word of one is lost, and none goes twice. Each
 * change of it is another book. */
internal data class PlanBook(
    /** Those that were kept, in the order they were written. */
    val notes: List<PlanNote> = emptyList(),
    /** What is being typed, and was not kept yet. */
    val typed: List<PlanNote> = emptyList(),
    /** What was typed for new lines and put away by the person: it is there again for the same ones, as long as their plan is asked about. */
    val left: List<PlanNote> = emptyList(),
) {
    fun on(plan: String): List<PlanNote> = notes.filter { it.plan == plan }
    fun waiting(plan: String): List<PlanNote> = notes.filter { it.plan == plan && it.waits }

    /** The cards that something here was written for and did not go with yet, each with its plan. */
    val asked: Map<String, String> get() = LinkedHashMap<String, String>().apply {
        for (note in notes) if (note.waits) putIfAbsent(note.ask, note.plan)
        for (note in typed + left) putIfAbsent(note.ask, note.plan)
    }

    /** Words that nobody has yet: those that wait and those being typed. What the person put away is none of them. */
    val holdsWords get() = typed.isNotEmpty() || notes.any { it.waits }

    // Writing one.

    /** The note that a press on [lines] of [plan] opens: the one that waits on just these, with what was typed in it and not kept; what was typed for them
     * before; or a new one. */
    fun note(lines: IntRange, plan: String, saying: String, ask: String): PlanNote? {
        fun there(note: PlanNote) = note.plan == plan && note.span == lines
        notes.lastOrNull { there(it) && it.waits }?.let { return editing(it.id) }
        return (typed.lastOrNull(::there) ?: left.lastOrNull(::there))?.copy(ask = ask) ?: PlanNote.of(lines, plan, saying, ask)
    }

    /** One that waits, to be changed. */
    fun editing(id: String): PlanNote? = notes.firstOrNull { it.id == id && it.waits }?.let { note -> typed.firstOrNull { it.id == id } ?: note }

    /** Whether it is one that was kept before. */
    fun keeps(id: String) = notes.any { it.id == id }

    /** What it says now, kept with every change. */
    fun type(note: PlanNote): PlanBook = without(note.id).let { if (note.blank || notes.firstOrNull { it.id == note.id } == note) it else it.copy(typed = it.typed + note) }

    /** It waits with the others from now on. None where they would be too much for one message with it. */
    fun keep(note: PlanNote): PlanBook? = take(note).takeIf { PlanNote.message(it.waiting(note.plan)) != null }

    private fun take(note: PlanNote): PlanBook {
        val rest = without(note.id)
        if (note.blank) return rest
        val was = notes.firstOrNull { it.id == note.id } ?: return rest.copy(notes = notes + note)
        if (was.waits) return rest.copy(notes = notes.map { if (it.id == note.id) note else it })
        // It went meanwhile as it was: what was made of it is another.
        return if (was.told == note.told) rest else rest.copy(notes = notes + note.copy(id = UUID.randomUUID().toString(), fate = PlanNote.Fate.Waits))
    }

    /** Nothing is typed for the note [id] any more. */
    private fun without(id: String) = copy(typed = typed.filter { it.id != id }, left = left.filter { it.id != id })

    /** The person puts it away: one that was kept stays as it was. */
    fun leave(note: PlanNote): PlanBook = type(note).let { now ->
        if (now.typed.none { it.id == note.id }) now else now.without(note.id).let { if (keeps(note.id)) it else it.copy(left = it.left + note) }
    }

    fun delete(id: String): PlanBook = without(id).copy(notes = notes.filterNot { it.id == id && it.waits })

    /** One that was deleted is there again. */
    fun restore(note: PlanNote): PlanBook = if (note.waits && !keeps(note.id)) copy(notes = notes + note) else this

    // What came of them.

    /** Its plan is asked about again, by another card. */
    fun follow(ask: String, anew: String): PlanBook {
        fun List<PlanNote>.moved() = map { if (it.ask == ask && it.waits) it.copy(ask = anew) else it }
        return PlanBook(notes.moved(), typed.moved(), left.moved())
    }

    /** The card [ask] asks no more: what is being typed for it waits with the others, however many they are, and what was put away goes. */
    fun end(ask: String): PlanBook = typed.filter { it.ask == ask }.fold(this, PlanBook::take).let { now -> now.copy(left = now.left.filter { it.ask != ask }) }

    /** Nobody types any more, as after the app was closed over a note: what stood in it waits with the others, in sight. */
    fun resume(): PlanBook = typed.fold(this, PlanBook::take)

    /** Said to the agent: those of [ask] that [words] have among them are sent, [at] this time. */
    fun went(words: String, ask: String, at: Long): PlanBook = notes.map { if (it.ask == ask && it.waits && it.went(words)) it.copy(fate = PlanNote.Fate.Sent(at)) else it }.done()

    /** Those that wait for one of the cards [asks] do so no longer: their words, for the chat's field, are the second. */
    fun giveUp(asks: Set<String>): Pair<PlanBook, String> {
        fun goes(note: PlanNote) = note.waits && note.ask in asks
        return notes.map { if (goes(it)) it.copy(fate = PlanNote.Fate.Moved) else it }.done() to PlanNote.ordered(notes.filter(::goes)).joinToString("\n\n") { it.told }
    }

    private fun List<PlanNote>.done(): PlanBook {
        var over = count { !it.waits } - DONE
        return this@PlanBook.copy(notes = filterNot { !it.waits && over-- > 0 })
    }

    fun json(): JSONObject = JSONObject().put("notes", JSONArray(notes.map { it.json() })).put("typed", JSONArray(typed.map { it.json() })).put("left", JSONArray(left.map { it.json() }))

    companion object {
        /** How many that are done with stay under their plans. */
        const val DONE = 200

        fun of(json: JSONObject): PlanBook {
            fun all(name: String) = json.optJSONArray(name).objects(Int.MAX_VALUE).map(PlanNote::of)
            return PlanBook(all("notes"), all("typed"), all("left"))
        }
    }
}
