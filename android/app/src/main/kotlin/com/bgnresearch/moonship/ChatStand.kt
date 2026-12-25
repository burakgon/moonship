package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Where a conversation stands: at its newest words, which it follows, or where somebody reads further up. It is kept with the conversation, by what names a row,
 * for others come under it while nobody looks. Who comes back within [KEPT] is where they read; one that is opened, or come back to later, stands at its end. */
internal class ChatStand(private val now: () -> Long = android.os.SystemClock::elapsedRealtime) {
    /** The end is followed until somebody goes up, and again once it is reached. */
    var follows by mutableStateOf(true)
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
    private var up = 0
    private var left: Long? = null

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
        if (end != null && end <= slack) {
            up = end
            follows = true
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
    val place: String? get() = row.takeIf { !follows && left.let { it == null || now() - it < KEPT } }

    fun leaves() { left = now() }

    fun comes() {
        if (place == null) follows = true
        left = null
        seen = emptyList()
    }

    companion object { const val KEPT = 5 * 60_000L }
}

/** Which of these rows shows what [key] named: itself, or the line that holds it by now with others; -1 where none does. */
internal fun List<ChatRow>.holding(key: String): Int {
    val own = indexOfFirst { it.key == key }
    return if (own >= 0) own else indexOfFirst { row -> row is ChatRow.Run && row.items.any { it.id == key.drop(1) } }
}
