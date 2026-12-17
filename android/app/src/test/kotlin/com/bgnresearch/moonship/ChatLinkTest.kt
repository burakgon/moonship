package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The window's cases, `a_link_leads_to_a_file_by_its_path_or_its_address_and_to_its_line`. */
class ChatLinkTest {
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
        )) assertEquals(target, ChatLink(path, line), ChatLink.of(target))
    }

    @Test fun whatIsNoFileIsNone() {
        for (target in listOf("file:///w/orbit/../secret.txt", "/w/../secret.txt", "../secret.txt", "//example.com/a.txt",
            "https://example.com/a.txt#L4", "https://example.com/", "mailto:a@example.com", "#usage", "usage", ""))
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
    }
}
