package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatItem

/** Where a conversation stands: at its newest words, which it follows, or where somebody reads further up. It is kept with the conversation, by what names a row,
 * for others come under it while nobody looks. Who comes back within [KEPT] is where they read; one that is opened, or come back to later, stands at its end. */
internal class ChatStand(private val now: () -> Long = android.os.SystemClock::elapsedRealtime) {
    /** What was said last, where that stands at the top while it is answered. */
    val top = ChatTop(now)
    private var followed by mutableStateOf(true)
    /** The end is followed until somebody goes up, and again once it is reached. */
    var follows: Boolean
        get() = followed
        set(value) {
            followed = value
            if (value) {
                known = newest
                unseen = false
            }
        }
    /** The list goes along with its end. While something stands at the top it does not: there is space for what comes. */
    val along get() = follows && top.row == null
    /** Counts how often somebody came to it who had not been here shortly before. */
    var visits by mutableIntStateOf(0)
        private set
    /** The one of these for which it is known where it opens. */
    var placed = 0
    /** What one said last is looked for in what is older than what came of the conversation: on which visit, until when, and how many pages of that were read. */
    private var sought = 0
    private var until = 0L
    private var read = 0
    /** That was by what this phone kept of the conversation, and not by what its program tells. */
    var byCopy = false
    /** The last words of the conversation, by their place and how long they are, and those there were as the end was left. */
    private var newest = 0.0 to 0
    private var known = newest
    /** Something was said since the end was left: a step alone is no words. */
    var unseen by mutableStateOf(false)
        private set
    /** How many pages of older items came by themselves since somebody moved the list ([PAGES]). */
    var pages = 0
    /** How often something in a row was pressed that opens or folds; [opens]: where the list stands then is not known yet. */
    var presses by mutableIntStateOf(0)
        private set
    var opens = false
        private set
    /** The lowest row in sight where somebody reads. */
    var row: String? = null
        private set
    /** How much of it lies under the list's lower edge, how high it was, and how wide the list. */
    var under = 0
        private set
    var high = 0
        private set
    var wide = 0
        private set
    private var seen = emptyList<Row>()
    /** The row under one, of those that are drawn. */
    var next: (String) -> String? = { null }
    /** What was pressed to open, and the row that was under it. */
    private var pressed: Pair<Row, String?>? = null
    private var up = 0
    private var left: Long? = null

    /** It may still open at what one said last: for as long as that is looked for, and nobody moved the list. */
    fun mayOpen(): Boolean {
        if (visits == placed) return false
        if (sought != visits || follows && now() <= until) return true
        opensHere()
        return false
    }

    /** Whether one more page of what is older is read for that: [SEEKS] at most, for [LOOKS]. After these it stays where it is. */
    fun seeks(): Boolean {
        if (sought != visits) {
            sought = visits
            until = now() + LOOKS
            read = 0
        }
        if (!mayOpen()) return false
        if (follows && read < SEEKS) return true
        opensHere()
        return false
    }

    /** A page was asked for to find it. */
    fun reads() { read++ }

    /** It stands where it is to: at what one said last, or where it is now, as a finger comes that would have it so. */
    fun opensHere() { placed = visits }

    /** The conversation has these [items]; [renewed]: another count of them began, as after its program was started anew. */
    fun heard(items: List<ChatItem>, renewed: Boolean = false) {
        val last = items.lastOrNull { it.says }
        newest = (last?.at ?: 0.0) to (last?.text?.length ?: 0)
        // What stood there may be no more.
        if (renewed && top.row?.let { row -> items.none { it.id == row.drop(1) } } == true) {
            top.clear()
            follows = true
        }
        // Taken back, what comes next is new again. Of the answer to what one said last one knows that it goes on.
        if (follows || top.open || renewed || newest.first < known.first) known = newest
        unseen = !follows && !top.open && !renewed && (unseen || compareValuesBy(newest, known, { it.first }, { it.second }) > 0)
    }

    /** Something in a [row] was pressed that opens or folds ([open]) under its line, which stays where it is, also at the end: that is left until all of it is laid out. */
    fun presses(row: String, open: Boolean) {
        pressed = seen.firstOrNull { open && it.key == row }?.let { it to next(row) }
        opens = true
        follows = false
        presses++
    }

    /** What was pressed is laid out, with these [rows] in a view so [high]: how far that goes on to the end. What was pressed stays under the finger; only what would open under the view, as at the
     * last line of a conversation, comes into sight, by half of it at most: where there were less of it than the [least]. */
    fun goesOn(rows: List<Row>, high: Int, least: Int): Int {
        val (was, under) = pressed ?: return 0
        pressed = null
        val now = rows.firstOrNull { it.key == was.key } ?: return 0
        // It opened in the row itself, or as rows of its own, down to the one that was there.
        val grew = now.high - was.high
        val begins = now.at + grew.coerceAtLeast(0)
        val opened = if (grew > 0) grew else if (next(was.key) == under) 0 else rows.firstOrNull { it.key == under }?.let { now.at - it.at - it.high } ?: high
        return if (opened > 0 && begins < minOf(opened, least)) minOf(opened, high / 2) - begins else 0
    }

    /** What was pressed is laid out, and the list stands so far from its end, where that is in sight: it is followed again where it is there still. */
    fun opened(end: Int?) {
        opens = false
        if (end != null && end <= 1 && !top.open) follows = true
    }

    /** A row in sight, and how far over the list's lower edge it begins. */
    data class Row(val key: String, val at: Int, val high: Int)

    /** What is in sight now, the lowest first, and [of] those what names rows; [end]: how far from its end the list stands, where that is in sight. Rows that
     * come move none of these: where they moved somebody moved them, with a finger, a wheel or what reads the screen out. More than [slack] of that, and the
     * end is left. */
    fun sees(rows: List<Row>, end: Int?, slack: Int, wide: Int, of: (String) -> Boolean) {
        val before = seen.associateBy { it.key }
        val same = rows.firstOrNull { it.key in before }
        val by = if (same != null) before.getValue(same.key).at - same.at else if (seen.isEmpty()) 0 else slack + 1
        seen = rows
        if (by > 0) pages = 0
        if (!opens && end != null && (end <= 1 || end <= slack && (follows || by < 0))) {
            up = end
            // Until it is answered, what one said stays at the top, also for who comes to the end.
            if (!top.open) follows = true
        } else {
            up = (up + by).coerceAtLeast(0)
            if (up > slack) follows = false
        }
        val lowest = rows.firstOrNull { of(it.key) } ?: return
        row = lowest.key
        under = (-lowest.at).coerceAtLeast(0)
        high = lowest.high
        this.wide = wide
    }

    /** The row to stand at for who comes to it now; none is its end. */
    val place: String? get() = row.takeIf { !along && left.let { it == null || now() - it < KEPT } }

    /** The row where somebody reads: nobody does further than in what stands at the top until they move the list. */
    val reads: String? get() = place.takeUnless { top.holds }

    fun leaves() { left = now() }

    fun comes() {
        if (left != null && place == null) arrives()
        left = null
        seen = emptyList()
    }

    /** Somebody comes to it who did not read further up: it stands at its end. Where they were not here shortly before either, it may open elsewhere. */
    fun arrives() {
        if (left.let { it == null || now() - it >= KEPT }) {
            visits++
            top.forgets()
        }
        left = null
        follows = true
        top.clear()
    }

    companion object {
        const val KEPT = 5 * 60_000L
        /** While the end is followed no more pages than this come one after the other: a turn folded to a line fills no screen, however many of its steps came. */
        const val PAGES = 4
        /** So many are read to find what one said last, where a conversation opens at that, and for so long: who waits longer has begun to read. */
        const val SEEKS = 16
        const val LOOKS = 3_000L
    }
}

/** Which of these rows shows what [key] named: itself, or the line that holds it by now with others; -1 where none does. */
internal fun List<ChatRow>.holding(key: String): Int {
    val own = indexOfFirst { it.key == key }
    return if (own >= 0) own else setOf(key.drop(1)).let { of -> indexOfFirst { it.folds(of) != null || it is ChatRow.Run && it.items.any { step -> step.id in of } } }
}
