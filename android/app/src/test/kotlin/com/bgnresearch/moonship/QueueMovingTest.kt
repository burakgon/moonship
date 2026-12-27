package com.bgnresearch.moonship

import com.bgnresearch.moonship.kit.Sight
import com.bgnresearch.moonship.kit.Span
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

/** The messages that wait in a chat, held and moved among each other: which of them it would be, and what the chat is told of that. */
class QueueMovingTest {
    /** Rows that stand for these messages: of which kind they are says nothing here. */
    private fun waits(vararg ids: String): List<WaitRow> = ids.map { WaitRow.Changing(it) }
    private fun List<WaitRow>.words() = joinToString(" ") { it.message ?: "-" }

    @Test fun oneStandsWhereItIsPut() {
        val queue = listOf("a", "b", "c", "d")
        val rows = listOf(WaitRow.Head(null, 4)) + waits("a", "b", "c") + WaitRow.Rest(1)
        assertEquals("- b a c -", rows.moved("a", "b", queue).words())
        assertEquals("- c a b -", rows.moved("c", null, queue).words())
        assertEquals("- a b c -", rows.moved("b", "a", queue).words())
        assertSame("one that waits no more moves nothing", rows, rows.moved("e", "a", queue))
        // What it was put after is said by now: so is all that was before that.
        assertEquals("- c b -", (listOf(WaitRow.Head(null, 3)) + waits("b", "c") + WaitRow.Rest(1)).moved("c", "a", queue - "a").words())
    }

    @Test fun theChatIsToldItsPlaceAmongTheOthers() {
        val queue = listOf("a", "b", "c", "d")
        assertEquals(1, queue.place("a", "b"))
        assertEquals(0, queue.place("c", null))
        assertEquals(3, queue.place("b", "d"))
        assertNull("it is there", queue.place("b", "a"))
        assertNull("it was said meanwhile", queue.place("e", "a"))
        assertEquals("the one before it was", 0, queue.place("c", "x"))
    }

    /** One that is being changed in the field left the queue, and goes back by its number: its line stays there. One that is changed where it waits is as the others. */
    @Test fun theLineOfOneThatIsBeingChangedStaysAtItsPlace() {
        val rows = waits("a", "x", "b", "c")
        assertEquals("c x a b", rows.moved("c", null, listOf("a", "b", "c")).words())
        assertEquals("b x c a", rows.moved("a", "c", listOf("a", "b", "c")).words())
        assertEquals("c a x b", rows.moved("c", null, listOf("a", "x", "b", "c")).words())
        assertEquals("a c x b", rows.moved("c", "a", listOf("a", "x", "b", "c")).words())
    }

    /** Three of them, 40, 60 and 50 high and 10 apart, as the iPhone's test has them: each makes way as the near edge of what is held goes past its middle. */
    @Test fun eachMakesWayAsItsMiddleIsPassed() {
        val tall = mapOf("a" to 40f, "b" to 60f, "c" to 50f)
        var order = listOf("a", "b", "c")
        fun hold(id: String, top: Float): String {
            var y = 0f
            val rows = order.map { one -> Span(y, y + tall.getValue(one)).also { y = it.foot + 10 } }
            val own = order.indexOf(id)
            val others = order.indices - own
            val passed = Sight(rows, Span(0f, 400f), tall.getValue(id)).passed(others.map { it..it }, own, top + tall.getValue(id) / 2)
            order = (order - id).toMutableList().apply { add(passed, id) }
            return order.joinToString("")
        }
        // The last begins at 120, and ends at 170.
        assertEquals("abc", hold("c", 80f))
        assertEquals("acb", hold("c", 79f))
        assertEquals("cab", hold("c", 19f))
        // Back over the same middles it goes back, a little later than it came: nothing trembles where a finger rests.
        assertEquals("cab", hold("c", 21f))
        assertEquals("acb", hold("c", 31f))
        assertEquals("acb", hold("c", 81f))
        assertEquals("abc", hold("c", 91f))
        assertEquals("abc", hold("a", 40f))
        assertEquals("bac", hold("a", 41f))
        assertEquals("bca", hold("a", 106f))
    }
}
