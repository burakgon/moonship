package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a link that was pressed can be opened, and how its address is shown. */
class LinkWaysTest {
    private fun ways(link: String) = LinkWay.of(link, WebAddress.parse(link, typed = false))

    @Test fun aPageOpensOnThisPhoneOrByWayOfTheComputer() {
        for (page in listOf("https://example.com/a?b=c#d", "http://example.com/", "http://wiki_2.acme.example:8443/", "http://10.0.0.7:9000"))
            assertEquals(page, listOf(LinkWay.Here, LinkWay.Via, LinkWay.Copy), ways(page))
    }

    @Test fun aLetterIsWrittenHereAndWhatOpensAnotherAppIsOnlyCopied() {
        assertEquals(listOf(LinkWay.Here, LinkWay.Copy), ways("mailto:hello@example.com"))
        for (other in listOf("vscode://file/etc/hosts", "tel:+905550000000", "file:///etc/hosts", "intent://scan/#Intent;scheme=zxing;end",
            "https://user:secret@example.com/", "https://example.com/\u202Etxt.exe", "mailto:a@b.c\nBcc: d@e.f"))
            assertEquals(other, listOf(LinkWay.Copy), ways(other))
    }

    @Test fun anAddressIsShownWithoutWhatOnlySaysThatItIsOne() {
        assertEquals("localhost:5173/bench", shownLink("http://localhost:5173/bench"))
        assertEquals("Example.com/A", shownLink("HTTPS://Example.com/A"))
        assertEquals("hello@example.com?subject=Hi", shownLink("mailto:hello@example.com?subject=Hi"))
        assertEquals("vscode://file/etc/hosts", shownLink("vscode://file/etc/hosts"))
        assertEquals("mailto:", shownLink("mailto:"))
        // What does not show is seen to be there.
        assertEquals("a\uFFFDb", shownLink("a\u202Eb"))
    }
}
