package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The kinds of rows that no chat shows, and chats that show the last answers alone: the window's cases (`talk/feed/hidden.rs`). */
class ChatHidesTest {
    private val work = listOf(
        """{"id":"a","kind":"text","turn":"t","at":3,"text":"I look first."}""", """{"id":"b","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"a.rs","state":"done"}""",
        """{"id":"c","kind":"step","turn":"t","at":5,"verb":"run","title":"Ran","what":"make","state":"done"}""",
        """{"id":"d","kind":"step","turn":"t","at":6,"verb":"run","title":"Ran","what":"make test","state":"failed"}""", """{"id":"e","kind":"text","turn":"t","at":7,"text":"It is done."}""")

    /** What stands there by its item, and the line of what is hidden. */
    private fun shown(ended: Boolean, shows: Shows, vararg opened: String, more: String = ""): List<String> {
        val turn = """{"id":"t","kind":"turn","at":2,"began":1000${if (ended) ""","end":"done","ms":9000,"steps":3""" else ""}$more}"""
        val items = toldLine(*(listOf("""{"id":"u","kind":"user","at":1,"text":"Look at it."}""", turn) + work).map(::JSONObject).toTypedArray()).items
        return chatRows(items, opened.associateWith { true }, !ended, shows).mapNotNull { row ->
            when (row) {
                is ChatRow.Said -> row.item.id
                is ChatRow.Words -> row.item.id
                is ChatRow.Step -> row.item.id
                is ChatRow.Hidden -> "${row.items.size} hidden" + if (row.open) ", open" else ""
                else -> null
            }
        }
    }

    private fun item(json: String): ChatItem = toldItem(JSONObject(json))

    @Test fun theWordsOfANewerMoonshipStay() {
        assertEquals(setOf(RowKind.Reads, RowKind.Commands), RowKind.all("reads, dreams commands reads"))
        assertEquals("reads commands web dreams", RowKind.kept("reads, dreams commands reads", RowKind.Web, hidden = true))
        assertEquals("reads dreams", RowKind.kept("reads commands dreams", RowKind.Commands, hidden = false))
        assertEquals("none", RowKind.kept("reads", RowKind.Reads, hidden = false))
        for (nothing in listOf("", "none")) assertEquals(emptySet<RowKind>(), RowKind.all(nothing))
    }

    @Test fun aKindThatIsHiddenGoesButForWhatFailedAndItsLineBringsItBack() {
        val hides = Shows("everything", setOf(RowKind.Reads, RowKind.Commands))
        assertEquals(listOf("u", "a", "d", "2 hidden", "e"), shown(true, hides, "t"))
        assertEquals(listOf("u", "a", "b", "c", "d", "2 hidden, open", "e"), shown(true, hides, "t", hiddenKey("t")))
        assertFalse(shown(true, Shows.EVERYTHING, "t").any { "hidden" in it })
    }

    @Test fun onlyTheLastAnswerOfATurnShowsWhereThatIsAllOneWants() {
        assertEquals(listOf("u", "e"), shown(true, Shows.ANSWERS))
        // At work: what was asked alone, and what a find led to.
        assertEquals(listOf("u"), shown(false, Shows.ANSWERS))
        assertEquals(listOf("u", "a"), shown(false, Shows.ANSWERS, "a"))
    }

    @Test fun whatRanGoesButForARunThatFailed() {
        val passed = item("""{"id":"t","kind":"turn","at":1,"end":"done","ran":{"line":"passed"}}""")
        val failed = item("""{"id":"t","kind":"turn","at":1,"end":"done","ran":{"line":"failed"}}""")
        val hides = Shows("everything", setOf(RowKind.Ran))
        assertTrue(hides.hidesRan(passed))
        assertFalse(hides.hidesRan(failed))
        assertFalse(Shows.EVERYTHING.hidesRan(passed))
    }
}
