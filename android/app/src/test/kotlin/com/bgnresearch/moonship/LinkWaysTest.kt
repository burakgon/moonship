package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.FarPlace
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Where a link that was pressed can be opened, and how its address is shown. */
class LinkWaysTest {
    private fun ways(link: String) = LinkWay.of(link, WebAddress.parse(link, typed = false))

    @Test fun aPageOpensOnThisPhoneOrByWayOfTheComputer() {
        for (page in listOf("https://example.com/a?b=c#d", "http://example.com/", "http://wiki_2.acme.example:8443/", "http://10.0.0.7:9000"))
            assertEquals(page, listOf(LinkWay.Here, LinkWay.Via, LinkWay.Copy), ways(page))
    }

    @Test fun aSignInThatComesBackToTheComputerIsKnownByWhereItIsSentTo() {
        fun back(words: String) = comesBack("https://accounts.example.com/authorize?client_id=a&$words")
        assertEquals(FarPlace("localhost", 8085), back("redirect_uri=http%3A%2F%2Flocalhost%3A8085%2Fcallback&state=1"))
        assertEquals(FarPlace("127.0.0.1", 54545), back("redirect_uri=http://127.0.0.1:54545"))
        assertEquals(FarPlace("::1", 1455), back("redirect%5Furi=http%3A%2F%2F%5B%3A%3A1%5D%3A1455%2F%3Fa%3Db#top"))
        for (other in listOf("https%3A%2F%2Flocalhost%3A8085%2F", "http%3A%2F%2Flocalhost%2Fcallback", "http%3A%2F%2Flocalhost%3A80%2F", "http%3A%2F%2Flocalhost%3A65536%2F",
            "http%3A%2F%2Flocalhost.example.com%3A8085%2F", "http%3A%2F%2F10.0.0.7%3A8085%2F", "moonship%3A%2F%2Flocalhost%3A8085", "%zz", ""))
            assertNull(other, back("redirect_uri=$other"))
        // With two of them nobody knows which one counts, and what stands behind the "#" goes to no service.
        assertNull(back("redirect_uri=http://localhost:8085/&redirect_uri=http://localhost:8086/"))
        assertNull(back("state=http://localhost:8085/#redirect_uri=http://localhost:8085/"))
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
