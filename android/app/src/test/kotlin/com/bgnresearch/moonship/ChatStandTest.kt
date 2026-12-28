package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Where a conversation stands in sight, from what a list of rows of forty pixels says of itself. */
class ChatStandTest {
    private var time = 0L
    private val stand = ChatStand { time }

    /** The rows there are, the newest first, and the list as it stands: its lowest row and how much of that lies under its edge. */
    private var rows = (20 downTo 1).map { "s$it" }
    private var lowest = 0
    private var under = 0

    private fun sees(wide: Int = 400) {
        val sight = rows.drop(lowest).take(5).mapIndexed { n, key -> ChatStand.Row(key, n * HIGH - under, HIGH) }
        stand.sees(sight, under.takeIf { lowest == 0 }, SLACK, wide) { it in rows }
    }

    /** Somebody moves it by so many pixels, up to older ones. */
    private fun moves(by: Int) {
        val to = (lowest * HIGH + under + by).coerceAtLeast(0)
        lowest = to / HIGH
        under = to % HIGH
        sees()
    }

    /** Rows come under what is in sight, which stays as it is. */
    private fun come(count: Int) {
        repeat(count) { rows = listOf("s${rows.size + 1}") + rows; lowest++ }
        sees()
    }

    @Test fun aFingerThatRestsAtTheEndOrGoesALittleAndComesBackEndsNothingWhileRowsCome() {
        sees()
        come(3)
        assertTrue("rows that come end nothing", stand.follows)
        // It rests, and trembles.
        repeat(20) { moves(if (it % 2 == 0) 3 else -3); come(1) }
        assertTrue(stand.follows)
        moves(30); come(2); moves(-30); come(2); moves(30); come(1)
        assertTrue("thirty pixels are not on the way up", stand.follows)
        assertNull("it stands at its end", stand.place)
    }

    /** The program was started anew, and counts its items anew: what stood at the top is there still, or it is not. */
    @Test fun aMessageAtTheTopStaysThereWhileTheConversationHasIt() {
        fun items(vararg ids: String): List<ChatItem> {
            lateinit var says: (ByteArray) -> Unit
            val line = ChatLine(1, "test", "Ada")
            line.connect { _, got, _ -> object : ChatPipe { override fun write(bytes: ByteArray) = true; override fun close() = Unit }.also { says = got } }
            says(("""{"hello":1,"chat":"9f","epoch":"k"}""" + "\n" + """{"n":1,"set":[${ids.withIndex().joinToString(",") { (n, id) -> """{"id":"$id","kind":"user","at":$n,"text":"$id"}""" }}]}""" + "\n").toByteArray())
            return line.items.toList()
        }
        stand.follows = false
        stand.top.stands("mu2", seen = true)
        stand.heard(items("u1", "u2", "u3"), renewed = true)
        assertEquals("mu2" to false, stand.top.row to stand.follows)
        stand.heard(items("u1", "u3"))
        assertEquals("one that is taken back is no matter of this", "mu2", stand.top.row)
        stand.heard(items("u1", "u3"), renewed = true)
        assertEquals(null to true, stand.top.row to stand.follows)
    }

    @Test fun whoGoesUpEndsItAndWhoIsBackAtTheEndHasItAgain() {
        sees()
        repeat(3) { moves(20); come(1) }
        assertTrue(stand.follows)
        // As far with rows that come between as without.
        moves(20)
        assertFalse(stand.follows)
        assertEquals(rows[lowest], stand.place)
        come(4); moves(10); moves(-10)
        assertFalse("a little back is not its end", stand.follows)
        moves(-lowest * HIGH)
        assertTrue(stand.follows)
        // Of what reads the screen out it goes a screen at a time, and none of what was in sight is.
        moves(HIGH * 9)
        assertFalse(stand.follows)
        moves(-HIGH * 30)
        assertTrue(stand.follows)
    }

    @Test fun whoComesBackWithinMinutesIsAtTheRowTheyReadAndLaterAtItsEnd() {
        sees()
        moves(HIGH * 6 + 15)
        val read = rows[6]
        assertEquals(listOf(read, 15, HIGH, 400), listOf(stand.place, stand.under, stand.high, stand.wide))
        stand.leaves()
        come(30)
        time += ChatStand.KEPT - 1
        assertEquals(listOf(rows[lowest], 15), listOf(stand.place, stand.under))
        stand.comes()
        assertFalse(stand.follows)
        // The time counts from when they left it, however long they read.
        time += ChatStand.KEPT * 3
        assertFalse(stand.follows)
        stand.leaves()
        time += ChatStand.KEPT
        assertNull(stand.place)
        stand.comes()
        assertTrue(stand.follows)
        // Who left it at its end has its end.
        lowest = 0; under = 0; sees()
        stand.leaves()
        come(3)
        stand.comes()
        assertTrue(stand.follows)
        assertNull(stand.place)
    }

    /** What was pressed keeps its line, and what it opens comes under that: the end is followed again only from where it is in sight still. */
    @Test fun whatIsPressedAtTheEndLeavesItUntilItIsKnownWhereThatIs() {
        sees()
        stand.presses("s1", true)
        assertFalse(stand.follows)
        // It opens under its line, and pushes what stood there out of sight.
        under = 30; sees()
        assertFalse("not before all of it is laid out", stand.follows)
        stand.opened(30)
        assertFalse(stand.follows)
        // Words that come do not take it back to the end, though that is near; somebody does who goes there.
        under = 40; sees()
        assertFalse(stand.follows)
        moves(-20)
        assertTrue(stand.follows)
        // Folded again, the end is in sight as it was.
        stand.presses("s1", false)
        stand.opened(0)
        assertTrue(stand.follows)
        stand.presses("s1", true)
        stand.opened(null)
        assertFalse(stand.follows)
    }

    /** As the window has it (`place.rs`): the finger keeps its line, but for what would open where nobody sees it. */
    @Test fun whatOpensUnderTheViewComesIntoSight() {
        /** How far it goes on once a row that stands so far over the edge opens to rows, or in [itself], so high; the row that was under it is in sight still where these leave it there. */
        fun on(at: Int, high: Int, itself: Boolean = false, open: Boolean = true): Int {
            val under = ChatStand.Row("under", at - 40, 40)
            stand.next = { "under" }
            stand.sees(listOf(under, ChatStand.Row("line", at, 30)), null, SLACK, 400) { true }
            stand.presses("line", open)
            if (!itself && open) stand.next = { "new" }
            val line = if (itself) ChatStand.Row("line", at - high, 30 + high) else ChatStand.Row("line", at, 30)
            return stand.goesOn(listOfNotNull(under.copy(at = under.at - high).takeIf { it.at + it.high > 0 }, line), 540, 56)
        }
        assertEquals("all of it, and of much the half of a view", listOf(120, 80, 270, 270), listOf(on(0, 120, itself = true), on(20, 100, itself = true), on(0, 900, itself = true), on(0, 900)))
        assertEquals("some of it is in sight, or all", listOf(0, 0, 0), listOf(on(100, 900), on(50, 40), on(100, 900, itself = true)))
        assertEquals("it folds", 0, on(0, 0, open = false))
        assertEquals("nothing came yet", 0, stand.goesOn(emptyList(), 540, 56))
    }

    /** Over the end what waits is in sight too: what is read is a row of the conversation. */
    @Test fun whatWaitsUnderTheRowsIsNotWhatIsRead() {
        stand.sees(listOf(ChatStand.Row("s1", 0, HIGH)), 0, SLACK, 400) { true }
        stand.sees(listOf(ChatStand.Row("waits", -10, HIGH), ChatStand.Row("s1", 30, HIGH), ChatStand.Row("s0", 70, HIGH)), null, 5, 400) { it != "waits" }
        stand.follows = false
        assertEquals(listOf("s1", 0), listOf(stand.place, stand.under))
    }

    @Test fun aRowThatALineFoldsIsWhereThatLineIs() {
        lateinit var said: (ByteArray) -> Unit
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        val steps = (2..12).joinToString(",") { """{"id":"i$it","kind":"step","at":$it,"verb":"run","state":"done","turn":"i1"}""" }
        said("""{"hello":1,"chat":"9f","epoch":"k"}
{"n":1,"set":[{"id":"i1","kind":"turn","at":1},$steps]}
""".toByteArray())
        val items: List<ChatItem> = line.items
        val rows = chatRows(items, emptyMap(), working = true).asReversed()
        assertEquals(listOf("si12", "si11", "si10", "ri2"), rows.map { it.key })
        assertEquals(listOf(1, 3, 3, 3, -1), listOf("si11", "si9", "ri2", "ri5", "si40").map(rows::holding))
    }

    private companion object {
        const val HIGH = 40
        const val SLACK = 70
    }
}
