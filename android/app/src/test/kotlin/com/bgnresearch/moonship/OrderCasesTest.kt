package com.bgnresearch.moonship

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The list stands, and its drawers are open, as `docs/cases/order.txt` says, the same table the window and the iPhone read. */
class OrderCasesTest {
    private val start = 1_000_000_000L

    @Test fun theListStandsAsTheCasesSay() {
        val (cases, lists) = run(File("../../docs/cases/order.txt").readLines())
        assertTrue("$cases cases, $lists lists", cases >= 25 && lists >= 35)
    }

    /** Whoever pins a row sees it go to the top of its project at once, also from under the line of the older ones, and back to its time as they unpin it. The
     * window's test has the same case. */
    @Test fun aRowThatIsPinnedOrUnpinnedMovesAtOnce() {
        val case = """
            case|a pin moves a row at once
            project|a|10m|-
            row|a|a1|10m|-
            row|a|a2|20m|-
            row|a|a3|2d|-
            row|a|a4|3d|-
            touch
            list|a=a1,a2,+2
            is|a|a4|pin
            list|a=a4,a1,a2,a3
            is|a|a2|pin
            list|a=a2,a4,a1,a3
            is|a|a4|-
            list|a=a2,a1,a3,a4
        """.trimIndent().replace('|', '\t')
        assertEquals(1 to 4, run(case.lines()))
    }

    /** What they saw of the list before may stand somewhere else once its drawers were looked at anew: whoever comes back to it sees it from its top, once. */
    @Test fun whoComesBackAfterAWhileSeesTheListFromItsTop() {
        val order = Order()
        fun take(at: Long) = order.take(at, listOf(Order.Told("a", wrote = start), Order.Told("b", wrote = start - 60))).let { order.renewals }
        assertEquals("nobody used it yet", listOf(0, 0), listOf(take(start), take(start + 2 * Order.PAUSE)))
        order.touch(start + 2 * Order.PAUSE)
        assertEquals("they use it", 0, take(start + 3 * Order.PAUSE - 1))
        assertEquals(listOf(1, 1), listOf(take(start + 3 * Order.PAUSE), take(start + 9 * Order.PAUSE)))
    }

    /** Goes through cases in the words of `docs/cases/order.txt`: how many there were, and how many lists they looked at. */
    private fun run(file: List<String>): Pair<Int, Int> {
        var order = Order()
        var now = start
        var case = ""
        var cases = 0
        var lists = 0
        val told = mutableListOf<Order.Told>()
        fun ago(word: String) = if (word == "-") 0 else now - span(word)
        for ((at, text) in file.withIndex()) {
            if (text.isEmpty() || text.startsWith('#')) continue
            val words = text.split('\t')
            val line = "line ${at + 1} of $case"
            fun find(key: String) = told.indexOfFirst { it.key == key }.also { assertTrue("$line: $key", it >= 0) }
            fun row(project: String, key: String, change: (Order.Line) -> Order.Line) = find(project).let { one ->
                assertTrue("$line: $key", told[one].rows.any { it.key == key })
                told[one] = told[one].copy(rows = told[one].rows.map { if (it.key == key) change(it) else it })
            }
            // What stands before the first thing that happens is one telling.
            if (words[0] !in setOf("case", "project", "row", "shell", "new")) order.take(now, told.toList())
            when (words[0]) {
                "case" -> {
                    order = Order()
                    told.clear()
                    now = start
                    case = words[1]
                    cases++
                }
                "project" -> told += Order.Told(words[1], ago(words[2]), pinned = words[3] == "pin")
                "row" -> find(words[1]).let { one ->
                    val row = so(Order.Line(words[2], ago(words[3])), words[4])
                    // Of what a program began its project does not have the time: nobody wrote there.
                    val wrote = if ("begun" in words[4].split(',')) 0 else row.wrote
                    told[one] = told[one].copy(wrote = maxOf(told[one].wrote, wrote), rows = told[one].rows + row)
                }
                "shell" -> find(words[1]).let { one ->
                    val shells = ago(words[2])
                    told[one] = told[one].copy(shells = shells, wrote = maxOf(told[one].wrote, shells))
                }
                "tells" -> {
                    val at = ago(words[3])
                    row(words[1], words[2]) { it.copy(wrote = at) }
                    find(words[1]).let { told[it] = told[it].copy(wrote = maxOf(told[it].wrote, at)) }
                }
                "new" -> {}
                "wait" -> now += span(words[1])
                "touch" -> order.touch(now)
                "write" -> {
                    // Two of one second are one after the other.
                    now++
                    row(words[1], words[2]) { it.copy(wrote = now) }
                    find(words[1]).let { told[it] = told[it].copy(wrote = now) }
                }
                "is" -> row(words[1], words[2]) { so(it, words[3]) }
                "gone" -> if (words.size == 2) told.removeAt(find(words[1])) else find(words[1]).let { one ->
                    told[one] = told[one].copy(rows = told[one].rows.filter { it.key != words[2] })
                }
                "open" -> order.open(words[1], now)
                "shut" -> order.shut(words[1])
                "more" -> order.more(words[1])
                "go" -> {
                    for ((n, one) in told.withIndex()) told[n] = one.copy(rows = one.rows.map { it.copy(front = one.key == words[1] && it.key == words[2]) })
                    order.open(words[1], now)
                }
                "pin", "unpin" -> find(words[1]).let { told[it] = told[it].copy(pinned = words[0] == "pin") }
                "list" -> {
                    assertEquals(line, words.drop(1), order.take(now, told.toList()).map(::written))
                    lists++
                }
                else -> throw AssertionError("$line: $text")
            }
        }
        return cases to lists
    }

    /** What a hand did to a drawer is there again with the app, and goes once they write there. */
    @Test fun whatAHandDidIsThereAgain() {
        fun told(wrote: Long) = listOf(Order.Told("a", wrote, rows = listOf(Order.Line("a1", wrote))))
        val order = Order()
        order.take(start, told(start - 60))
        order.touch(start)
        order.shut("a")
        val again = Order(order.hands.toMap())
        assertFalse(again.take(start + 9, told(start - 60)).single().open)
        assertTrue("they wrote there", again.take(start + 9, told(start + 8)).single().open)
        assertTrue(again.hands.isEmpty())
    }

    private fun span(word: String) = word.dropLast(1).toLong() * when (word.last()) {
        'm' -> 60
        'h' -> 3_600
        'd' -> 86_400
        else -> throw AssertionError(word)
    }

    private fun so(row: Order.Line, what: String): Order.Line {
        val words = what.split(',').filter { it != "-" }
        assertTrue(what, words.all { it in LIVES || it in setOf("front", "pin", "begun") })
        return row.copy(alive = words.any(LIVES::contains), front = "front" in words, pinned = "pin" in words)
    }

    private fun written(shown: Order.Shown): String {
        if (!shown.open) return "${shown.key}=-"
        val rows = shown.rows.dropLast(shown.older) + if (shown.older > 0) listOf("+${shown.older}") else emptyList()
        return "${shown.key}=${rows.joinToString(",")}"
    }

    private companion object {
        /** By which of them a row is alive. */
        val LIVES = setOf("works", "asks", "failed", "unread")
    }
}
