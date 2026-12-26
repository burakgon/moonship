package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is marked over the texts of a chat, and what of it is copied: the same as on the iPhone. */
class ChatMarksTest {
    private fun said(id: String, at: Int, text: String, kind: String = "text") = JSONObject().put("id", id).put("kind", kind).put("at", at).put("text", text)

    /** The rows that these make, the newest first. */
    private fun rows(vararg items: JSONObject): List<ChatRow> {
        val line = ChatLine(1, "test", "Ada")
        lateinit var tell: (ByteArray) -> Unit
        line.connect { _, receive, _ ->
            tell = receive
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        val hello = JSONObject().put("hello", 1).put("version", "0.18.0").put("chat", "9f").put("epoch", "k").put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit")
        val set = JSONObject().put("n", 1).put("first", true).put("more", false).put("set", JSONArray(items.toList())).put("state", JSONObject().put("phase", "quiet"))
        tell("$hello\n$set\n".toByteArray())
        return line.items.map { if (it.kind == "user") ChatRow.Said(it) else ChatRow.Words(it) }.asReversed()
    }

    private fun marks(rows: List<ChatRow>) = ChatMarks { row ->
        if (row is ChatRow.Words) ChatPiece.of(ChatMarkdown.read(row.item.text, false)) else ChatPiece.of(row)
    }.apply { has(rows) }

    private fun place(row: String, offset: Int, vararg path: Int) = ChatMarks.Place(ChatMarks.Key(row, path.toList()), offset)

    @Test fun allThatIsMarkedIsCopiedAsItReads() {
        val answer = """
            Alpha **one**

            - first
              1. deeper
              2. and on
            - [x] done

            > said

            ```
            a
            b
            ```

            | Part | Time |
            |---|---|
            | Rows | 4 |
        """.trimIndent()
        val rows = rows(said("a", 1, "Question", "user"), said("b", 2, answer), said("c", 3, "Then this"))
        val marks = marks(rows)
        marks.mark(marks.edge(rows.last(), last = false), marks.edge(rows.first(), last = true))
        assertEquals("Question\n\nAlpha one\n\n- first\n  1. deeper\n  2. and on\n- [x] done\n\nsaid\n\na\nb\n\nPart\tTime\nRows\t4\n\nThen this", marks.copied)
        // A part of one text is only that, and one that begins within an item has no mark of the list.
        marks.mark(place("tb", 0, 1, 0, 0), place("tb", 3, 1, 0, 0))
        assertEquals("fir", marks.copied)
        marks.mark(place("tb", 2, 1, 0, 0), place("tb", 6, 1, 0, 1, 0, 0))
        assertEquals("rst\n  1. deeper", marks.copied)
        // Whichever end was drawn, the earlier one is the first.
        marks.mark(place("tc", 0, 0), place("ua", 4, 0))
        assertEquals("ua", marks.span?.first?.text?.row)
        assertTrue(marks.copied, marks.copied.startsWith("tion\n\nAlpha one") && marks.copied.endsWith("Rows\t4"))
    }

    @Test fun whatIsMarkedGoesWithItsRows() {
        val (a, b, c) = Triple(said("a", 1, "One", "user"), said("b", 2, "Two\n\nThree"), said("c", 3, "Four"))
        val marks = marks(rows(b, c))
        marks.mark(place("tb", 1, 1), place("tc", 2, 0))
        // One that comes before them, and one that comes after, changes nothing.
        marks.has(rows(a, b, c, said("d", 4, "Five")))
        assertEquals("hree\n\nFo", marks.copied)
        // First all of the messages that it is in, then all of the chat.
        marks.markAll()
        assertEquals("Two\n\nThree\n\nFour", marks.copied)
        marks.markAll()
        assertEquals("One\n\nTwo\n\nThree\n\nFour\n\nFive", marks.copied)
        marks.has(rows(a, b, c))
        assertFalse(marks.stands)
    }
}
