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
        })
    }

    private fun json(blocks: List<MdBlock>): JSONArray = JSONArray().apply {
        for (b in blocks) put(when (b) {
            is MdBlock.Paragraph -> JSONObject().put("kind", "paragraph").put("spans", spans(b.spans))
            is MdBlock.Heading -> JSONObject().put("kind", "heading").put("level", b.level).put("spans", spans(b.spans))
            is MdBlock.Code -> JSONObject().put("kind", "code").put("lang", b.lang).put("text", b.text)
            is MdBlock.Quote -> JSONObject().put("kind", "quote").put("blocks", json(b.blocks))
            is MdBlock.Listing -> JSONObject().put("kind", "list").put("ordered", b.ordered).apply {
                if (b.ordered) put("start", b.start)
                put("items", JSONArray().apply {
                    for (item in b.items) put(JSONObject().apply {
                        if (item.check != null) put("check", item.check)
                        put("blocks", json(item.blocks))
                    })
                })
            }
            MdBlock.Rule -> JSONObject().put("kind", "rule")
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

    @Test fun everySharedCaseReadsAsItsBlocks() {
        val all = JSONObject(cases.readText()).getJSONArray("cases")
        assertTrue(all.length() >= 99)
        val wrong = ArrayList<String>()
        for (i in 0 until all.length()) {
            val case = all.getJSONObject(i)
            val got = json(ChatMarkdown.read(case.getString("md"), case.optBoolean("open")))
            val expected = case.getJSONArray("blocks")
            if (plain(expected) != plain(got)) wrong.add("${case.getString("name")}\n  md:   ${JSONObject.quote(case.getString("md"))}\n  want: $expected\n  got:  $got")
        }
        assertTrue("${wrong.size} of ${all.length()} cases differ:\n" + wrong.joinToString("\n"), wrong.isEmpty())
    }
}
