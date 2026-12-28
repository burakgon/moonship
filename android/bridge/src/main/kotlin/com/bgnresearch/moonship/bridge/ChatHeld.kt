package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** What a line holds of its conversation ([ChatLine.held]), for a device to keep and to go on with after it was started anew ([ChatLine.goOn]): what was said, done and asked in it up to [n] of
 * its [epoch], and how it stood then. */
class ChatHeld internal constructor(
    val hello: JSONObject,
    val epoch: String,
    val n: Long,
    /** What the program said of the chat as a whole last; none where it never did. */
    val state: JSONObject?,
    /** Where the part held without a gap begins, whether something lies before it, and which of its turns were told folded ([ChatLine.floor], [ChatLine.more], [ChatLine.left]). */
    val floor: Double?,
    val more: Boolean,
    val folds: Boolean,
    val left: Map<String, Int>,
    val items: List<ChatItem>,
) {
    /** It as lines of JSON, what it is first and then an item a line in their order: the last of them alone, no more than [most] and [bytes] many letters of all. What the last ones lie in, what
     * waits for somebody and what goes on is among them however old it is, for the program tells it no more to who comes back with this. None where not even the last has room. */
    fun lines(most: Int, bytes: Int): List<String>? {
        val told = arrayOfNulls<String>(items.size)
        var from = items.size
        var room = bytes
        while (from > 0 && items.size - from < most) {
            val one = items[from - 1].told()
            if (one.length > room) break
            room -= one.length
            told[--from] = one
        }
        if (from == items.size && items.isNotEmpty()) return null
        if (from > 0) from = begins(from)
        val stays = if (from == 0) emptyList() else before(from).also { for (at in it) told[at] = items[at].told() }
        val shown = stays + (from until items.size)
        val ids = shown.mapTo(HashSet()) { items[it].id }
        val head = JSONObject().put("hello", hello).put("epoch", epoch).put("n", n).putOpt("state", state)
            .putOpt("floor", if (from == 0) floor else items[from].at).put("more", more || from > 0).put("folds", folds).put("left", JSONObject(left.filterKeys(ids::contains)))
        return listOf(head.toString()) + shown.map { told[it]!! }
    }

    /** Where to begin rather than at [from], so that the first turn there is whole: with the message that opened it. There itself where that would leave out more than half. */
    private fun begins(from: Int): Int {
        val turn = (from until items.size).firstOrNull { items[it].kind == "turn" && items[it].within == null } ?: return from
        val first = if (turn > from && items[turn - 1].let { it.kind == "user" && it.turn == null }) turn - 1 else turn
        return if (first - from <= (items.size - from) / 2) first else from
    }

    /** Those before [from] that stay: the turns and the sub-agents' steps that later ones lie in, what is unsettled, and the list over the field. */
    private fun before(from: Int): List<Int> {
        val list = state?.optJSONObject("todos")?.optString("item")
        val holds = HashSet<String>()
        fun lies(item: ChatItem) { item.turn?.let(holds::add); item.within?.let(holds::add) }
        for (at in from until items.size) lies(items[at])
        return (from - 1 downTo 0).filter { at -> items[at].let { (it.id in holds || it.unsettled || it.id == list).also { stays -> if (stays) lies(it) } } }.asReversed()
    }

    companion object {
        /** What [lines] made; it throws where that is none of it. */
        fun of(lines: List<String>): ChatHeld {
            val head = JSONObject(lines.first())
            val left = head.getJSONObject("left")
            return ChatHeld(head.getJSONObject("hello"), head.getString("epoch"), head.getLong("n"), head.optJSONObject("state"), head.optDouble("floor").takeUnless(Double::isNaN), head.getBoolean("more"),
                head.getBoolean("folds"), left.keys().asSequence().associateWith(left::getInt), lines.subList(1, lines.size).map { ChatItem.of(JSONObject(it)) })
        }
    }
}

/** An item as it was told, with all that came of it since. */
private fun ChatItem.told(): String {
    if (json.optString("text") == text && json.optString("out") == out) return json.toString()
    val all = JSONObject()
    for (name in json.keys()) all.put(name, json.get(name))
    if (text.isNotEmpty()) all.put("text", text)
    if (out.isNotEmpty()) all.put("out", out)
    return all.toString()
}
