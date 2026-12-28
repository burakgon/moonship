package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem

/** The rows of a conversation while it goes on: what [chatRows] makes of it, but with a line that comes only those from the turn on that it changes are laid out anew.
 * A row that says what it said before is the same one, and so is the whole list: then nothing of it is drawn again, however long the conversation is. */
internal class ChatRows {
    /** Where a turn begins, up to which [rows] many are laid out for good; [gap] as [RowMaker.gap] there. */
    private class Mark(val at: Int, val rows: Int, val gap: Boolean)

    /** What all of them were laid out by. */
    private var by: List<Any?> = emptyList()
    private var items = emptyList<ChatItem>()
    /** The place of each of them, and what they name that is not here. */
    private val places = HashMap<String, Int>()
    private val missing = HashSet<String>()
    private val marks = ArrayList<Mark>()
    private val laid = ArrayList<ChatRow>()
    private var now: String? = null
    private var told = emptyList<ChatRow>()

    fun of(all: List<ChatItem>, opened: Map<String, Boolean>, working: Boolean, shows: String = Shows.EVERYTHING, floor: Double? = null,
        left: Map<String, Int> = emptyMap(), rests: Map<String, ChatTurns.Rest> = emptyMap(), now: String? = null, asks: Boolean = false): List<ChatRow> {
        val by = listOf(opened, shows, floor, left, rests)
        var same = 0
        if (by == this.by) while (same < items.size && same < all.size && items[same] === all[same]) same++
        // A thought that goes on has a row or none by what its agent is at.
        if (now != this.now) items.subList(0, same).indexOfFirst { it.kind == "thought" && it.open }.let { if (it >= 0) same = it }
        // What lies in an earlier turn, or belongs to it, changes that one, too.
        var from = same
        for (at in same until all.size) {
            if (all[at].id in missing) from = 0
            names(all[at]) { id -> places[id]?.let { from = minOf(from, it) } }
        }
        while (marks.isNotEmpty() && marks.last().at > from) marks.removeAt(marks.lastIndex)
        val mark = marks.lastOrNull() ?: Mark(0, 0, floor != null)
        laid.subList(mark.rows, laid.size).clear()
        for (at in mark.at until items.size) places.remove(items[at].id)
        if (mark.at == 0) missing.clear()
        for (at in mark.at until all.size) places[all[at].id] = at
        this.by = by
        this.now = now
        items = all

        val maker = RowMaker(laid, mark.gap, opened, shows, floor, left, rests)
        val last = lay(maker, all, mark.at, now)
        val rows = ArrayList(laid)
        RowMaker(rows, maker.gap, opened, shows, floor, left, rests).lay(all.subList(last, all.size), working, now, asks)
        return kept(rows.withNewest())
    }

    /** Lays out for good all turns from [start] on but the last, which goes on; where that begins. */
    private fun lay(maker: RowMaker, all: List<ChatItem>, start: Int, now: String?): Int {
        // Up to where something before each place names something, and from where on something after it does.
        val count = all.size - start
        val far = IntArray(count + 1) { -1 }
        val near = IntArray(count + 1) { Int.MAX_VALUE }
        for (at in 0 until count) {
            far[at + 1] = far[at]
            names(all[start + at]) { id -> val place = places[id]; if (place == null) missing += id else far[at + 1] = maxOf(far[at + 1], place) }
        }
        for (at in count - 1 downTo 0) {
            near[at] = near[at + 1]
            names(all[start + at]) { id -> places[id]?.let { near[at] = minOf(near[at], it) } }
        }
        var from = start
        for (at in start + 1 until all.size) if (all[at].kind == "turn" && all[at].within == null && far[at - start] < at && near[at - start] >= at) {
            maker.lay(all.subList(from, at), working = false, now, asks = false, ends = false)
            marks += Mark(at, laid.size, maker.gap)
            from = at
        }
        return from
    }

    /** What [item] lies in, belongs to or asks about. */
    private inline fun names(item: ChatItem, each: (String) -> Unit) {
        if (item.kind != "user") item.turn?.let(each)
        item.within?.let(each)
        // Turns that are one, and edits that have one row, are laid out together.
        if (item.kind == "turn") {
            item.json.optString("joins").ifEmpty { null }?.let(each)
            // What stays of one in sight, and the messages that were sent into it.
            for (kept in item.json.optJSONArray("keeps").strings()) each(kept)
            for (part in (item.json.optJSONObject("whole") ?: item.json).optJSONArray("parts").objects()) part.optString("from").ifEmpty { null }?.let(each)
        }
        if (item.kind == "step") item.json.optJSONObject("again")?.optString("of")?.ifEmpty { null }?.let(each)
        if (item.kind == "ask" && item.state == "open") item.json.optString("step").ifEmpty { null }?.let(each)
    }

    /** These [rows], as many of them as say the same as before by the row that said it then. */
    private fun kept(rows: MutableList<ChatRow>): List<ChatRow> {
        var at = 0
        while (at < rows.size && at < told.size && rows[at] == told[at]) { rows[at] = told[at]; at++ }
        if (at == rows.size && at == told.size) return told
        if (at < told.size) {
            val before = told.subList(at, told.size).associateBy { it.key }
            for (next in at until rows.size) before[rows[next].key]?.let { if (it == rows[next]) rows[next] = it }
        }
        told = rows
        return rows
    }

    private var turned = emptyList<ChatRow>() to emptyList<ChatRow>()
    private var line: Int? = null

    /** These [rows] as the list has them, the newest first, with the line over what is [new] before that one of them. */
    fun shown(rows: List<ChatRow>, new: Int?): List<ChatRow> {
        if (rows !== turned.first || new != line) {
            line = new
            turned = rows to (if (new == null) rows else rows.subList(0, new) + ChatRow.New + rows.subList(new, rows.size)).asReversed()
        }
        return turned.second
    }
}
