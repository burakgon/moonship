package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** The line of an answer that shows a page: the shared cases every Moonship client reads alike. */
class ChatVisualLineTest {
    private val cases = JSONObject(File("../../crates/moonship/tests/markdown/pages.json").readText())

    private fun of(list: String, least: Int): List<JSONObject> = cases.getJSONArray(list).let { all -> (0 until all.length()).map(all::getJSONObject) }.also { assertTrue(it.size >= least) }
    private fun JSONArray.words() = (0 until length()).map(::getString)
    private fun answerBlocks(text: String, open: Boolean) = answerBlocks(text, open, ChatMarkdown::read)
    private fun page(file: String, title: String) = MdBlock.Page(ChatVisual(file, title))

    @Test fun aLineShowsAPageOnlyWhenTheWholeOfItSaysSo() {
        for (case in of("lines", 65)) {
            val line = case.getString("line")
            val page = case.optJSONObject("page")?.let { ChatVisual(it.getString("file"), it.getString("title")) }
            assertEquals(line, page == null, case.has("why"))
            assertEquals("$line: ${case.optString("why")}", page, VisualLines.named(line))
        }
        for (case in of("long", 5)) {
            val file = "ö".repeat(case.getInt("name") - 5) + ".html"
            var line = "::moonship-visual{file=\"$file\" title=\"${"ğ".repeat(case.optInt("title", 1))}\""
            if (case.has("line")) line += " ".repeat(case.getInt("line") - 1 - line.length)
            assertEquals(case.getString("about"), case.getBoolean("page"), VisualLines.named("$line}") != null)
        }
    }

    /** Lengths are counted in characters, also in those that take two places in a text of ours. */
    @Test fun aLongNameOfAnotherScriptIsCountedByItsLetters() {
        fun line(letters: Int) = "::moonship-visual{file=\"${"𐐷".repeat(letters)}.html\"}"
        assertNotNull(VisualLines.named(line(123)))
        assertNull(VisualLines.named(line(124)))
    }

    @Test fun anAnswerShowsItsPagesAndIsCopiedWithoutTheirLines() {
        for (case in of("answers", 18)) {
            val (name, md) = case.getString("name") to case.getString("md")
            val pages = case.getJSONArray("pages").words()
            assertEquals(name, pages, VisualLines.placed(md).map { it.visual.title })
            assertEquals(name, case.getString("plain"), VisualLines.without(md))
            // Each stands as a block of its own where its line does, and the words around it read as they do by themselves.
            val blocks = answerBlocks(md, open = false)
            assertEquals(name, pages, blocks.filterIsInstance<MdBlock.Page>().map { it.page.title })
            assertFalse(name, pages.isNotEmpty() && "::moonship-visual{file=\"${pages[0]}.html" in blocks.filter { it !is MdBlock.Page && it !is MdBlock.Code }.toString())
        }
        val around = answerBlocks("One.\n::moonship-visual{file=\"a.html\"}\n- two\n", open = false)
        assertEquals(ChatMarkdown.read("One.") + page("a.html", "a") + ChatMarkdown.read("- two"), around)
    }

    @Test fun aLineThatIsBeingWrittenIsNotSeenBeforeItIsAPage() {
        for (case in of("coming", 15)) {
            assertEquals(case.getString("shown"), VisualLines.coming(case.getString("md")))
            assertEquals(answerBlocks(case.getString("shown"), open = true), answerBlocks(case.getString("md"), open = true))
        }
        val whole = "Here:\n\n::moonship-visual{file=\"a.html\" title=\"Süre\"}"
        for (end in 6..whole.length) assertEquals(whole.take(end), ChatMarkdown.read("Here:", open = true), answerBlocks(whole.take(end), open = true))
        assertEquals(listOf(page("a.html", "Süre")), answerBlocks("$whole\n", open = true).drop(1))
        // It stays what it was as the words go on after it.
        assertEquals(page("a.html", "Süre"), answerBlocks("$whole\nThe nor", open = true)[1])
    }

    /** An answer with nothing of the kind is read once and as before. */
    @Test fun anAnswerWithoutAPageIsReadAsItWas() {
        val words = "A **bold** word: `::moonship-visual{`.\n\n- one\n- two"
        assertEquals(ChatMarkdown.read(words), answerBlocks(words, open = false))
        assertSame(words, VisualLines.without(words))
    }

    /** What is marked in an answer, copied or quoted has nothing of the line. */
    @Test fun nothingOfTheLineIsCopied() {
        fun item(kind: String) = toldItem(JSONObject().put("id", "x1").put("kind", kind).put("at", 1).put("text", "Here:\n\n::moonship-visual{file=\"a.html\"}\n\nSee?"))
        val item = item("text")
        assertEquals("Here:\n\nSee?", item.copied)
        assertEquals(listOf("Here:", "See?"), ChatPiece.of(answerBlocks(item.text, open = false)).map { it.words })
        // A person who wrote the same meant the words.
        val own = item("user")
        assertEquals(own.text, own.copied)
        assertEquals("Here:\n\nSee?", item.plainWords)
        // What it only thought shows none.
        assertEquals(item("thought").text, item("thought").copied)
    }
}
