package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** The shared cases every Moonship client of a chat reads alike. */
class ChatMarkdownTest {
    private val cases = File("../../crates/moonship/tests/markdown/cases.json")

    private fun spans(spans: List<MdSpan>) = JSONArray().apply {
        for (s in spans) put(JSONObject().put("text", s.text).apply {
            if (s.bold) put("bold", true)
            if (s.italic) put("italic", true)
            if (s.strike) put("strike", true)
            if (s.code) put("code", true)
            if (s.link != null) put("link", s.link)
            if (s.formula != null) put("formula", s.formula)
            for ((name, has) in listOf("sub" to s.sub, "sup" to s.sup, "under" to s.under, "mark" to s.mark, "small" to s.small, "note" to s.note)) if (has) put(name, true)
            if (s.note) remove("link")
        })
    }

    /** [drawn]: as a client tells them that draws diagrams and formulas. */
    private fun json(blocks: List<MdBlock>, drawn: Boolean): JSONArray = JSONArray().apply {
        for (b in blocks) put(when (b) {
            is MdBlock.Paragraph -> JSONObject().put("kind", "paragraph").put("spans", spans(b.spans))
            is MdBlock.Heading -> JSONObject().put("kind", "heading").put("level", b.level).put("spans", spans(b.spans))
            is MdBlock.Code -> JSONObject().put("kind", "code").put("lang", b.lang).put("text", b.text).apply { if (drawn && b.open) put("open", true) }
            is MdBlock.Formula -> JSONObject().put("kind", "formula").put("text", b.text)
            is MdBlock.Quote -> JSONObject().put("kind", "quote").put("blocks", json(b.blocks, drawn))
            is MdBlock.Listing -> JSONObject().put("kind", "list").put("ordered", b.ordered).apply {
                if (b.ordered) put("start", b.start)
                put("items", JSONArray().apply {
                    for (item in b.items) put(JSONObject().apply {
                        if (item.check != null) put("check", item.check)
                        if (item.mark.isNotEmpty()) put("mark", item.mark)
                        put("blocks", json(item.blocks, drawn))
                    })
                })
            }
            is MdBlock.Callout -> JSONObject().put("kind", "callout").put("of", b.of.said).put("blocks", json(b.blocks, drawn))
            is MdBlock.Folded -> JSONObject().put("kind", "folded").apply { if (b.title.isNotEmpty()) put("title", spans(b.title)); if (b.open) put("open", true) }.put("blocks", json(b.blocks, drawn))
            is MdBlock.Notes -> JSONObject().put("kind", "notes").put("notes", JSONArray().apply { b.notes.forEach { put(JSONObject().put("name", it.name).put("blocks", json(it.blocks, drawn))) } })
            MdBlock.Rule -> JSONObject().put("kind", "rule")
            is MdBlock.Page -> JSONObject().put("kind", "page").put("file", b.page.file)
            is MdBlock.Pictures -> JSONObject().put("kind", "pictures")
            is MdBlock.Table -> JSONObject().put("kind", "table").put("align", JSONArray(b.align))
                .put("head", JSONArray().apply { b.head.forEach { put(spans(it)) } })
                .put("rows", JSONArray().apply { b.rows.forEach { row -> put(JSONArray().apply { row.forEach { put(spans(it)) } }) } })
        })
    }

    /** Kotlin values, so two trees compare whatever the order of their members. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        is Number -> value.toLong()
        else -> value
    }

    @Test fun everySharedCaseReadsAsItsBlocks() = readsAll("cases", 99)
    @Test fun everySharedCaseOfWhatIsDrawnReadsAsItsBlocks() = readsAll("drawn", 39)

    @Test fun everySharedCaseOfWhatStandsApartReadsAsItsBlocks() = readsAll("more", 48)
    @Test fun everySharedCaseOfWhatAPersonTypedReadsAsItsBlocks() = readsAll("typed", 19)

    private fun readsAll(list: String, least: Int) {
        val all = JSONObject(cases.readText()).getJSONArray(list)
        assertTrue(all.length() >= least)
        val wrong = ArrayList<String>()
        for (i in 0 until all.length()) {
            val case = all.getJSONObject(i)
            val got = json(if (list == "typed") ChatTyped.read(case.getString("md")) else ChatMarkdown.read(case.getString("md"), case.optBoolean("open")), drawn = list == "drawn")
            val expected = case.getJSONArray("blocks")
            if (plain(expected) != plain(got)) wrong.add("${case.getString("name")}\n  md:   ${JSONObject.quote(case.getString("md"))}\n  want: $expected\n  got:  $got")
        }
        assertTrue("${wrong.size} of ${all.length()} cases differ:\n" + wrong.joinToString("\n"), wrong.isEmpty())
    }

    /** Texts that anyone can write into a comment or an agent into its answer, made to ask for more work than they have letters. */
    @Test fun hostileTextsReadInAMoment() {
        fun many(unit: String, first: String = "", last: String = "") = first + unit.repeat(MANY / unit.length) + last
        // Each run of backticks is of a length of its own.
        fun runs(between: String) = (1..890).joinToString(between) { "`".repeat(it) }
        val texts = listOf(
            "|a".repeat(8_000) + "\n" + "|-".repeat(8_000) + "\n" + "|\n".repeat(16_000),
            many("|a", last = "\n|-"), many("```\n"), many("- x\n1. x\n"), many("\n", "- a\n"), many("> - > - > - x\n"),
            many(">"), many("- "), many("1. "), many("#"), many("-"), many(" ", last = "a"), many("\\"),
            many("*"), many("~"), many("`"), many("*_"), many("*a** "), many("_a__ "), many("~~a **b *c "),
            many("\\``"), runs("a"), runs(" *a"),
            many("["), many("!["), many("[a", last = "]"), "[".repeat(MANY / 2) + "]".repeat(MANY / 2),
            many("[a]("), many("[a](<"), many("[](x \"", last = "'"), many("[a](b)"),
            "[a](".repeat(MANY / 8) + " ".repeat(MANY / 4) + "\"" + "a".repeat(MANY / 4),
            many("<a"), many("<a", last = ">"), many("<ab:"), many("http://"), many(")", "https://x"), many("(", "https://x"),
            many("\\[x\n", last = "\\]"), many("\\[x\n", "- x\n", "\\]"), many("> > > \\[x\n", last = "> > > \\]"), many("\\[x\n"), many("$\$x\n", last = "$$"), many("$$\n"),
            many("- \\[x\n"), many("$"), many("\$5 "), many("$\$a "), many("\\(a "), many("\\("), many("\\( \\) "), many("*\\(*\\) "),
            many("[^1]: a\n"), many("[^"), many("[^a] "), many("<details>\n"), many("<details><summary>"), many("★ Insight ─────\n"), many("> [!NOTE]\n> "), many("<a href='"), many("<img src=\"a\" "),
            many("<a b"), many("<sub>"), many("*a* "), many("~~a"), many("[a](b) "), many("/a/b.c "),
            many("\\(", "|a|\n|-|\n|", "\\|\\)|"), many("\$a\\|", "|a|\n|-|\n|"), many("\$a\$ "),
        )
        for (text in texts) for (open in listOf(false, true)) {
            val began = System.nanoTime()
            if (open) ChatTyped.read(text)
            ChatMarkdown.read(text, open)
            val took = (System.nanoTime() - began) / 1_000_000
            assertTrue("$took ms: ${JSONObject.quote(text.take(24))} … ${JSONObject.quote(text.takeLast(8))}, open: $open", took < 2_000)
        }
    }

    /** Rows are as long as their table's head: those that would be given more cells than any table needs are text. */
    @Test fun rowsMuchTooShortForTheirTableAreText() {
        val head = "|a".repeat(1000) + "\n" + "|-".repeat(1000) + "\n"
        val blocks = ChatMarkdown.read(head + "|x|\n".repeat(5000))
        assertEquals(2, blocks.size)
        val rows = (blocks[0] as MdBlock.Table).rows
        assertEquals(10, rows.size)
        assertTrue(rows.all { it.size == 1000 && it[0] == listOf(MdSpan("x")) && it[999].isEmpty() })
        assertEquals("|x|\n".repeat(4990).trimEnd(), (blocks[1] as MdBlock.Paragraph).spans.single().text)
    }

    private companion object {
        /** So many letters that one who looks to the end again for each of them takes many seconds. */
        const val MANY = 400_000
    }
}
