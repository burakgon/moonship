package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A link that fills the page of new work: what it is written as is what is read of it, and more it never does. */
class NewLinkTest {
    private fun refused(address: String) = (runCatching { NewLink.read(address) }.exceptionOrNull() as? NewLink.Refused)?.why

    @Test fun whatIsCopiedAsALinkIsReadAsTheSame() {
        for (link in listOf(NewLink("Mend the list & its tests = all?\n\n- “ışık” 🚀 100 %", "claude", "opus", "orbit #2"), NewLink("One line"), NewLink("a+b c", "codex"))) {
            val address = link.address()
            assertTrue(address, NewLink.isOne(address) && address.none { it.isWhitespace() || it.code > 126 })
            assertEquals(link, NewLink.read(address))
        }
        assertEquals("a model of no agent is not named", "moonship://new?prompt=Go%20on", NewLink("Go on", model = "opus").address())
    }

    @Test fun whatIsNoneOrTooMuchIsNotOpened() {
        for (other in listOf("moonship://pair?x=1", "https://example.com/new?prompt=a", "moonship://newer")) assertFalse(other, NewLink.isOne(other))
        assertTrue(NewLink.isOne("moonship:new?prompt=a") && NewLink.isOne("MOONSHIP://New/?prompt=a"))
        assertEquals(R.string.new_link_empty, refused("moonship://new?agent=claude"))
        assertEquals(R.string.new_link_long, refused("moonship://new?prompt=" + "a".repeat(NewLink.MOST + 1)))
        val hidden = NewLink.read("moonship://new?prompt=Go%E2%80%AE%20on")
        assertEquals("Go on" to 1, hidden.words to hidden.hidden)
    }
}
