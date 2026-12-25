package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
