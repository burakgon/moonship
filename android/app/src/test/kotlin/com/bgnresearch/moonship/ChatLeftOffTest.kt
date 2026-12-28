package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The line "New", as the window has it (`left_off.rs`), and the way to the end that says so. */
class ChatLeftOffTest {
    private fun items(vararg set: String): List<ChatItem> {
        lateinit var said: (ByteArray) -> Unit
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        said(("""{"hello":1,"chat":"9f","epoch":"k"}""" + "\n" + """{"n":1,"set":[${set.joinToString(",")}]}""" + "\n").toByteArray())
        return line.items.toList()
    }

    private fun user(id: String, at: Int, text: String, more: String = "") = """{"id":"$id","kind":"user","at":$at,"text":"$text"$more}"""
    private fun said(id: String, at: Int, text: String, turn: String = "t") = """{"id":"$id","kind":"text","at":$at,"text":"$text","turn":"$turn"}"""
    private fun read(id: String, at: Int) = """{"id":"$id","kind":"step","at":$at,"verb":"read","title":"Read","what":"$id.rs","state":"done","turn":"t"}"""
    private fun turn(end: String = "", id: String = "t") = """{"id":"$id","kind":"turn","at":2,"began":1$end}"""

    private val first = arrayOf(user("u", 1, "Mend it"), turn(), said("a", 3, "I look."), read("s", 4))

    /** The rows by what they say, with the line after [place]. */
    private fun rows(items: List<ChatItem>, place: LeftPlace?, opened: Map<String, Boolean> = emptyMap()): List<String> {
        val rows = chatRows(items, opened, working = false, Shows.HIDE).toMutableList()
        place?.over(rows, items)?.let { rows.add(it, ChatRow.New) }
        return rows.mapNotNull { row ->
            when (row) {
                ChatRow.New -> "New"
                is ChatRow.Working, is ChatRow.Fold -> "turn"
                is ChatRow.Run -> "${row.items.size} steps"
                is ChatRow.Foot -> null
                is ChatRow.Said -> row.item.text
                is ChatRow.Words -> row.item.text
                else -> row.key
            }
        }
    }

    @Test fun aLineStandsOverWhatWasSaidWhileNobodyLooked() {
        val left = LeftPlace.last(items(*first))!!
        // A step more is no news.
        assertNull(left.seen(items(*first, read("s2", 5))))
        val more = arrayOf(read("s2", 5), said("b", 6, "Found it."))
        var now = items(*first, *more)
        val after = left.seen(now)
        assertEquals(listOf("Mend it", "turn", "I look.", "New", "2 steps", "Found it."), rows(now, after))
        // The turn ends, and what was seen folds into its line: it is over that. Opened, it is where it was.
        val done = arrayOf(first[0], turn(""","ms":60000,"end":"done""""), first[2], first[3], *more)
        now = items(*done)
        assertEquals(listOf("Mend it", "New", "turn", "Found it."), rows(now, after))
        assertEquals(listOf("Mend it", "turn", "I look.", "New", "2 steps", "Found it."), rows(now, after, mapOf("t" to true)))
        // What the person wrote elsewhere is not new to them, nor is what stands before it.
        val thanks = user("u2", 7, "Thanks", ""","by":"Terminal"""")
        assertNull(left.seen(items(*done, thanks)))
        now = items(*done, thanks, said("c", 8, "Gladly.", turn = ""))
        assertEquals(listOf("Thanks", "New", "Gladly."), rows(now, left.seen(now)).takeLast(3))
        // What an agent wrote there is.
        val gladly = LeftPlace.last(now)!!
        now = items(*done, thanks, said("c", 8, "Gladly.", turn = ""), user("u3", 9, "Look again", ""","by":"Codex""""))
        assertEquals(listOf("Gladly.", "New", "Look again"), rows(now, gladly.seen(now)).takeLast(3))
    }

    /** A message that waited as they looked away goes by itself, after the answer that came meanwhile: that is new all the same, also once another goes while the line
     * stands. */
    @Test fun aMessageThatWaitedAndWentHidesNothingThatWasSaid() {
        val waits = ""","state":"waiting""""
        val unread = ""","state":"sent","unread":true"""
        val line = ChatLeftOff { 0 }
        val begun = items(*first, user("w1", 5, "Then this", waits), user("w2", 6, "And this", unread))
        line.comes(begun, true)
        line.leaves(begun, sleeps = false)
        val since = arrayOf(*first, read("s2", 6), said("b", 7, "Mended."), user("w1", 8, "Then this"))
        line.comes(items(*since, user("w2", 9, "And this", unread)), true)
        assertEquals("a", line.after?.id)
        assertEquals(listOf("Mend it", "turn", "I look.", "New", "2 steps", "Mended.", "Then this"), rows(items(*since), line.after))
        line.told(items(*since, user("w2", 10, "And this")), true)
        assertEquals("a", line.after?.id)
        // One they wrote elsewhere since says that they have read it.
        line.told(items(*since, user("w2", 10, "And this"), user("u3", 11, "Thanks")), true)
        assertNull(line.after)
    }

    /** One that streams on, and a program that counts its items anew. */
    @Test fun wordsThatWentOnAreNewAndAPlaceIsFoundByWhatWasSaidThere() {
        val left = LeftPlace.last(items(*first))!!
        val grown = items(first[0], first[1], said("a", 3, "I look. It is"), first[3])
        assertEquals(listOf("Mend it", "turn", "New", "I look. It is"), rows(grown, left.seen(grown)).take(4))

        val anew = arrayOf(user("2-u", 1, "Mend it"), turn(id = "2-t"), said("2-a", 3, "I look.", "2-t"))
        val more = arrayOf(said("2-b", 6, "Found it.", "2-t"), said("2-c", 7, "Mended.", "2-t"))
        // Only its last items at first: the place is not among them yet.
        val part = items(*more)
        val after = left.seen(part)
        assertNotNull(after)
        assertFalse("New" in rows(part, after))
        val whole = items(*anew, *more)
        assertEquals(listOf("I look.", "New", "Found it.", "Mended."), rows(whole, after).takeLast(4))
    }

    @Test fun itStaysAsTheyLookAwayAgainAndGoesAsTheyWrite() {
        var time = 0L
        val line = ChatLeftOff { time }
        val begun = items(*first)
        line.comes(begun, true)
        // A page lies over the chat, and nothing comes: nothing is new then.
        line.leaves(begun, sleeps = false)
        line.comes(begun, true)
        val more = items(*first, said("b", 6, "Found it."))
        line.told(more, true)
        assertNull(line.after)
        // The app is away: what came is known once the chat is told anew, however late.
        line.leaves(more, sleeps = true)
        line.comes(more, true)
        time = 9_000
        line.told(more, false)
        time = 12_000
        val further = items(*first, said("b", 6, "Found it."), said("c", 7, "Mended."))
        line.told(further, true)
        assertEquals("b", line.after?.id)
        // It stays where nothing more is said, and goes with what they write elsewhere.
        line.leaves(further, sleeps = false)
        line.comes(further, true)
        assertEquals("b", line.after?.id)
        line.told(items(*first, said("b", 6, "Found it."), said("c", 7, "Mended."), user("u2", 8, "Thanks")), true)
        assertNull(line.after)
        // Nothing came within the moment that is waited for: what comes then is seen.
        line.leaves(further, sleeps = true)
        line.comes(further, true)
        time += 1_000
        line.told(further, true)
        time += 3_000
        line.told(items(*first, said("b", 6, "Found it."), said("c", 7, "Mended."), said("d", 9, "Done.")), true)
        assertNull(line.after)
    }

    /** What this phone kept of the chat as the app ended stands there first: what was said since is new to them, however long its computer takes to tell it, and also where the chat was opened before
     * the copy was read. */
    @Test fun whatWasSaidSinceTheCopyIsNew() {
        for (opened in listOf(false, true)) {
            var time = 0L
            val line = ChatLeftOff { time }
            if (opened) line.comes(emptyList(), false)
            line.kept(items(*first))
            line.comes(items(*first), false)
            line.told(items(*first), false)
            assertNull(line.after)
            time = 60_000
            val now = items(*first, said("b", 6, "Found it."))
            line.told(now, true)
            assertEquals("a", line.after?.id)
            assertEquals(listOf("I look.", "New", "ss", "Found it."), rows(now, line.after).takeLast(4))
        }
        // Nothing was: what comes while they look is no news.
        val line = ChatLeftOff { 0 }
        line.comes(emptyList(), false)
        line.kept(items(*first))
        line.told(items(*first), true)
        line.told(items(*first, said("b", 6, "Found it.")), true)
        assertNull(line.after)
        // One who looked already when it was read has nothing behind them.
        val seen = ChatLeftOff { 0 }
        seen.comes(items(*first), true)
        seen.kept(items(first[0]))
        seen.told(items(*first), true)
        assertNull(seen.after)
    }

    @Test fun theWayToTheEndSaysThatSomethingNewWasSaidThere() {
        val stand = ChatStand { 0 }
        stand.heard(items(*first))
        stand.follows = false
        // A step is no words, nor is a message that waits or an older page.
        stand.heard(items(said("z", 0, "Long ago"), *first, read("s2", 5)))
        stand.heard(items(*first, user("w", 9, "Later", ""","state":"waiting"""")))
        assertFalse(stand.unseen)
        // The same words are, once there are more of them.
        val grown = arrayOf(first[0], first[1], said("a", 3, "I look. It is"), first[3])
        stand.heard(items(*grown))
        assertTrue(stand.unseen)
        stand.follows = true
        assertFalse(stand.unseen)
        // What was seen at the end is not new once that is left again.
        stand.heard(items(*grown, said("b", 6, "Found it.")))
        stand.follows = false
        stand.heard(items(*grown, said("b", 6, "Found it."), read("s3", 7)))
        assertFalse(stand.unseen)
        stand.heard(items(*grown, said("b", 6, "Found it."), said("c", 8, "Mended.")))
        assertTrue(stand.unseen)
    }
}
