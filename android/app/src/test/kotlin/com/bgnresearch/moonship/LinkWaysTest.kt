package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a link that was pressed can be opened, and how its address is shown. */
class LinkWaysTest {
    private fun ways(link: String, reached: Boolean = true) = LinkWay.of(link, WebAddress.parse(link, typed = false), reached)

    @Test fun aPageOpensWhereItCanBeReached() {
        assertEquals(listOf(LinkWay.App, LinkWay.Here, LinkWay.Computer, LinkWay.Copy), ways("https://example.com/a?b=c#d"))
        assertEquals(listOf(LinkWay.App, LinkWay.Here, LinkWay.Copy), ways("https://example.com", reached = false))
        // The app's own browser opens no page from elsewhere without its lock.
        assertEquals(listOf(LinkWay.Here, LinkWay.Computer, LinkWay.Copy), ways("http://example.com/"))
        // What runs on the computer is not on the phone.
        for (own in listOf("http://localhost:5173/bench", "http://127.0.0.1:3000", "http://[::1]:8080/"))
            assertEquals(own, listOf(LinkWay.App, LinkWay.Computer, LinkWay.Copy), ways(own))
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
