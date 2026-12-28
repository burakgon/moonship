package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import org.json.JSONObject

/** What the agent did from a message on that was sent into its work, to the next one or to the end (0.51). */
internal data class Went(val ms: Long, val steps: Int, val failed: Int)

/** Before the id of such a message: whether what followed it stands open. */
internal fun wentKey(message: String) = "went-$message"

/** The turns of a conversation as its person sees them. Those the agent began by itself, because work that one above had left going came back, are one with that
 * turn, as their program tells (`joins`, 0.51): one line over all of them, which opens and folds them together. And under a message that was sent into the work what
 * followed it folds by itself (`parts`). Of [items] without those inside of a step. */
internal class Joined(items: List<ChatItem>) {
    private val first = HashMap<String, String>()
    private val groups = HashMap<String, ArrayList<ChatItem>>()
    /** The notes that say why one of them began, each with the turn it is about. */
    val whys = HashMap<String, String>()
    /** What followed each message sent into their work, by that message. */
    val went = HashMap<String, Went>()
    /** The words that stay in sight once they are folded, and the turns that tell so. */
    val keeps = HashSet<String>()
    private val tells = HashSet<String>()
    /** Those under which another conversation began. */
    private val left = HashSet<String>()

    init {
        val named = HashMap<String, String>()
        val why = ArrayList<String>()
        for (item in items) when {
            item.kind == "turn" -> {
                val joins = item.json.optString("joins").ifEmpty { null }
                val group = joins ?: item.id
                val leads = named.getOrPut(group) { item.id }
                named[item.id] = leads
                first[item.id] = leads
                groups.getOrPut(leads) { ArrayList() } += item
                if (joins != null) for (note in why) whys[note] = item.id
                why.clear()
                item.json.optJSONArray("keeps")?.let {
                    tells += item.id
                    keeps += it.strings()
                }
            }
            item.kind == "note" && item.turn == null && item.json.optString("of") == "why" -> why += item.id
            // What is above is not in the agent's mind any more: nothing it does from here on belongs to that.
            item.kind == "note" && item.json.optString("of") in setOf("new", "other") -> {
                left += named.values
                named.clear()
                why.clear()
            }
            item.kind == "user" && item.state != "waiting" -> why.clear()
        }
        for (turns in groups.values) {
            val parts = turns[0].json.optJSONObject("whole")?.optJSONArray("parts")?.objects() ?: turns.flatMap { it.json.optJSONArray("parts").objects() }
            for (part in parts) part.optString("from").ifEmpty { null }?.let { went[it] = Went(part.optLong("ms", -1), part.optInt("steps"), part.optInt("failed")) }
        }
    }

    private fun over(turn: ChatItem) = turn.json.has("end")
    /** The first of those that this one is one with; itself where it stands alone. */
    fun first(turn: String): String = first[turn] ?: turn
    /** Those that are over and one with this, the first of them; none where another of them leads. */
    fun all(turn: ChatItem): List<ChatItem> = if (first(turn.id) != turn.id) emptyList() else groups[turn.id].orEmpty().filter(::over).ifEmpty { listOf(turn) }
    /** Whether one that runs goes on with others above it. */
    fun goesOnWith(turn: ChatItem) = first(turn.id) != turn.id
    /** Whether they are not over for their person: another goes on with them now, or work they left going will have the agent go on. */
    fun goes(turn: ChatItem): Boolean = over(turn) && (turn.json.has("waits") && turn.id !in left || groups[turn.id].orEmpty().lastOrNull()?.let(::over) == false)
    fun tells(turn: String?) = turn in tells

    /** What the program sums them up to, unless one is over that this does not count yet. */
    fun whole(turn: ChatItem, over: Int): JSONObject? = turn.json.optJSONObject("whole")?.takeIf { it.optInt("turns") >= over && turn.id !in left }

    companion object {
        /** How long [turns] took: from where the first of them began to where the last ended. */
        fun took(turns: List<ChatItem>): Long {
            fun ms(turn: ChatItem) = turn.json.optLong("ms", -1)
            if (turns.size == 1) return ms(turns[0])
            val began = turns.first().json.optLong("began")
            val last = turns.last()
            val end = last.json.optLong("began") + ms(last)
            if (began > 0 && ms(last) >= 0 && end >= began) return end - began
            return turns.map(::ms).filter { it >= 0 }.let { if (it.isEmpty()) -1 else it.sum() }
        }

        /** The one of [turns] that tells what ran in all: the last that says how tests, a build or checks went, else the last that tells anything. */
        fun ran(turns: List<ChatItem>): ChatItem? {
            val told = turns.filter(ChatRan::told)
            return told.lastOrNull { it.json.optJSONObject("ran")?.optString("line") !in setOf("untested", "commands", "pictures", "answers") } ?: told.lastOrNull()
        }

        /** The edits of one file that have one row, by the last of them that is here (`again`, 0.51): those before it, each by its id with the one that stands for it. */
        fun edits(items: List<ChatItem>): Map<String, String> {
            val of = LinkedHashMap<String, ArrayList<String>>()
            for (item in items) item.json.optJSONObject("again")?.optString("of")?.ifEmpty { null }?.let { of.getOrPut(it) { ArrayList() } += item.id }
            if (of.isEmpty()) return emptyMap()
            return HashMap<String, String>().also { all ->
                for ((first, later) in of) {
                    val last = later.last()
                    all[first] = last
                    for (one in later) if (one != last) all[one] = last
                }
            }
        }
    }
}
