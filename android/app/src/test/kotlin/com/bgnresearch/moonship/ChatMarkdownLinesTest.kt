package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** On which lines of its text each block was written, and what notes on the lines of a plan say to its agent: the shared cases that every Moonship client of a
 * chat reads alike. */
class ChatMarkdownLinesTest {
    private val cases = JSONObject(File("../../crates/moonship/tests/markdown/cases.json").readText())

    private fun json(place: MdPlace, block: MdBlock): JSONObject = JSONObject().put("from", place.from).put("to", place.to).apply {
        when (block) {
            is MdBlock.Quote -> put("blocks", json(place.blocks, block.blocks))
            is MdBlock.Listing -> put("items", JSONArray(block.items.zip(place.items) { item, inside ->
                JSONObject().put("from", inside.from).put("to", inside.to).put("blocks", json(inside.blocks, item.blocks))
            }))
            else -> Unit
        }
    }

    private fun json(places: List<MdPlace>, blocks: List<MdBlock>): JSONArray {
        assertEquals(blocks.size, places.size)
        return JSONArray(places.zip(blocks, ::json))
    }

    /** Kotlin values, so two trees compare whatever the order of their members. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        else -> value
    }

    @Test fun aBlockIsOnTheLinesItWasWrittenOn() {
        val all = cases.getJSONArray("lines").objects(Int.MAX_VALUE)
        assertTrue(all.size >= 15)
        for (case in all) {
            // Of a formula only where those are drawn.
            if (case.optBoolean("drawn") && ChatMarkdown.read("$\$a$$").single() is MdBlock.Paragraph) continue
            val md = case.getString("md")
            val (blocks, places) = ChatMarkdown.placed(md)
            assertEquals(ChatMarkdown.read(md), blocks)
            assertEquals(case.getString("name"), plain(case.getJSONArray("lines")), plain(json(places, blocks)))
        }
    }

    @Test fun theNotesOnAPlanGoWithItsAnswerAsWritten() {
        val all = cases.getJSONArray("notes").objects(Int.MAX_VALUE)
        assertTrue(all.size >= 4)
        for (case in all) {
            val md = case.getString("md")
            val written = case.getJSONArray("notes").objects(Int.MAX_VALUE).map { checkNotNull(PlanNote.of(it.getInt("from")..it.getInt("to"), "p", md, "a", it.getString("text"))) }
            val message = case.getString("message")
            assertEquals(case.getString("name"), message, PlanNote.message(written, case.optString("words")))
            // Each of them is found in it again, and no other.
            for (note in written) {
                assertTrue(note.went(message))
                assertFalse(note.went("My notes on your plan."))
            }
        }
    }
}
