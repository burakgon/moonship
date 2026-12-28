package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The window's cases, `a_link_leads_to_a_file_by_its_path_or_its_address_and_to_its_line`. */
class ChatLinkTest {
    @get:Rule val folder = TemporaryFolder()

    /** The window's cases, `plain_words_that_name_a_file_are_a_link_and_code_and_parts_of_words_stay`. */
    @Test fun plainWordsThatNameAFileAreALinkAndCodeAndPartsOfWordsStay() {
        fun spans(blocks: List<MdBlock>): List<MdSpan> = blocks.flatMap { block ->
            when (block) {
                is MdBlock.Paragraph -> block.spans
                is MdBlock.Heading -> block.spans
                is MdBlock.Folded -> block.title + spans(block.blocks)
                is MdBlock.Quote, is MdBlock.Callout, is MdBlock.Listing, is MdBlock.Notes -> spans(block.inside.map { it.second })
                is MdBlock.Table -> (block.head + block.rows.flatten()).flatten()
                is MdBlock.Code, is MdBlock.Formula, MdBlock.Rule, is MdBlock.Page, is MdBlock.Pictures -> emptyList()
            }
        }
        fun links(text: String, vararg words: String): List<String> {
            val files = words.mapNotNull { LinkedFile.of(JSONObject().put("words", it).put("path", "/w/" + it.substringBefore(':')).put("line", 7)) }
            val before = ChatMarkdown.read(text)
            val after = LinkedFile.linking(before, files)
            // Its words stay as they are.
            assertEquals(spans(before).joinToString("") { it.text }, spans(after).joinToString("") { it.text })
            return spans(after).mapNotNull { span -> span.link?.let { "${span.text} > $it" } }
        }
        val one = "src/a.rs > /w/src/a.rs#L7"
        assertEquals(listOf(one, "src/a.rs:7 > /w/src/a.rs#L7", one), links("Look at src/a.rs, src/a.rs:7 and **src/a.rs**.", "src/a.rs", "src/a.rs:7"))
        assertEquals(listOf("src/a.rs > b.rs"), links("- `src/a.rs` and [src/a.rs](b.rs)\n- x/src/a.rs or src/a.rs2", "src/a.rs"))
        assertEquals(listOf(one), links("| File |\n|---|\n| src/a.rs |", "src/a.rs"))
        assertEquals(listOf(one, one, one), links("> See (src/a.rs) … src/a.rs.\n\n# src/a.rs", "src/a.rs"))
        assertEquals(emptyList<String>(), links("Look at src/a.rs"))
        assertEquals(ChatLink("/w/my notes/a.md", 7), ChatLink.of("/w/my notes/a.md#L7"))
    }

    /** The files that answers name are asked for as those are in sight, and once more when their turn is over; one that no press opens from here stays words. */
    @Test fun theFilesOfAnAnswerInSightAreAskedForOnceAndOnceMoreAtTheEndOfItsTurn() = played(folder.root) {
        program.paths = true
        program.knows["paths"] = JSONObject(
            """{"paths":{"i1":[{"words":"src/a.rs:7","path":"/orbit/src/a.rs","line":7},{"words":"/etc/hosts","path":"/etc/hosts"}]}}""")
        fun answer(id: String, text: String) = program.set(JSONObject().put("id", id).put("kind", "text").put("at", id.drop(1).toInt()).put("turn", "t0").put("text", text))
        val phone = phone()
        answer("i1", "I changed src/a.rs:7, as /etc/hosts says.")
        answer("i2", "Nothing else.")
        settled()
        fun near(running: String?) = phone.linked.near(listOf("i1", "i2").map(phone::item), running)
        fun asked() = program.did("paths").map { it.getJSONArray("of").toString() }
        repeat(2) {
            near("t0")
            settled()
        }
        assertEquals(listOf("[\"i1\"]"), asked())
        val here = CodeFiles("/orbit", listOf("/orbit"))
        assertEquals(listOf(LinkedFile("src/a.rs:7", "/orbit/src/a.rs", "/orbit/src/a.rs#L7")), phone.linked.of("i1", here))
        assertEquals(emptyList<LinkedFile>(), phone.linked.of("i1", null))
        near(null)
        settled()
        assertEquals(listOf("[\"i1\"]", "[\"i1\"]"), asked())
    }

    @Test fun aLinkLeadsToAFileAndToItsLine() {
        for ((target, path, line) in listOf(
            Triple("src/render.rs", "src/render.rs", null),
            Triple("./src/render.rs", "src/render.rs", null),
            Triple("src/render.rs:42", "src/render.rs", 42),
            Triple("src/render.rs#L42", "src/render.rs", 42),
            Triple("/w/orbit/notes.txt:12:7", "/w/orbit/notes.txt", 12),
            Triple("/w/orbit/Makefile", "/w/orbit/Makefile", null),
            Triple("file:///w/orbit/my%20notes%C4%9F.txt", "/w/orbit/my notes\u011f.txt", null),
            Triple("file:///w/orbit/notes.txt#L12-L30", "/w/orbit/notes.txt", 12),
            Triple("../server/src/draw.rs:4", "../server/src/draw.rs", 4),
            Triple("../../server/draw.rs#L7", "../../server/draw.rs", 7),
            Triple("~/orbit/notes.txt:12", "~/orbit/notes.txt", 12),
        )) assertEquals(target, ChatLink(path, line), ChatLink.of(target))
    }

    @Test fun whatIsNoFileIsNone() {
        for (target in listOf("file:///w/orbit/../secret.txt", "/w/../secret.txt", "~/../secret.txt", "src/../draw.rs", "../a/../b.rs", "../", "..", "../..",
            "//example.com/a.txt", "https://example.com/a.txt#L4", "https://example.com/", "mailto:a@example.com", "#usage", "usage", ""))
            assertNull(target, ChatLink.of(target))
    }

    @Test fun aFileIsFoundInItsProjectFromTheChatsFolder() {
        val here = ChatLink.of("src/render.rs:3")!!
        assertEquals("crates/app/src/render.rs", here.inside("/w/orbit", "/w/orbit/crates/app"))
        assertEquals("src/render.rs", here.inside("/w/orbit/", "/w/orbit"))
        assertNull(here.inside("/w/other", "/w/orbit"))
        assertEquals("README.md", ChatLink.of("/w/orbit/README.md")!!.inside("/w/orbit", "/tmp"))
        assertNull(ChatLink.of("/w/orbit/README.md")!!.inside("/w/orb", "/tmp"))
        assertNull(ChatLink.of("/w/orbit")!!.inside("/w/orbit", "/tmp"))
        // Out of the chat's folder, and out of the project.
        val over = ChatLink.of("../../README.md")!!
        assertEquals("README.md", over.inside("/w/orbit", "/w/orbit/crates/app"))
        assertNull(over.inside("/w/orbit", "/w/orbit"))
        assertNull(over.inside("/w/orbit", "/"))
        // Under the home folder of whoever has the project.
        val home = ChatLink.of("~/orbit/README.md")!!
        for (root in listOf("/home/dev/orbit", "/Users/ada/orbit", "/root/orbit")) assertEquals(root, "README.md", home.inside(root, "/tmp"))
        assertNull(home.inside("/srv/orbit", "/srv/orbit"))
    }

    /** Where an agent works in one repository of a project and another lies beside it. */
    private val both = CodeFiles("/home/dev/web", listOf("/home/dev/web", "/home/dev/server"))

    @Test fun codeThatNamesAFileOfTheProjectOpensIt() {
        for (code in listOf("src/draw.rs", "draw.rs:12", "../server/src/draw.rs:12", "../server/README.md", "/home/dev/server/src/draw.rs",
            "~/server/src/draw.rs", "/home/dev/web/Makefile:3", "file:///home/dev/web/a.txt")) assertTrue(code, both.names(code))
    }

    @Test fun codeThatNamesNoFileOfTheProjectStaysWords() {
        for (code in listOf("cargo test", "src/app", "/compact", "/api/v1/users", "/etc/hosts", "/etc/hosts.allow", "../notes/a.md", "/home/dev/web",
            "/home/dev/web/src", "/home/dev/server-old/a.md", "https://example.com/a.txt", "--all", "")) assertFalse(code, both.names(code))
    }
}
