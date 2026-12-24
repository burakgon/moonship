package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Sidebar
import org.junit.Assert.*
import org.junit.Test

class ClientSearchTest {
    private val layout = Sidebar(
        rows = listOf(Pane.Terminal(11), Pane.Terminal(1)),
        pins = setOf(1), unseen = setOf(1), parents = mapOf(3 to 1, 4 to 3, 12 to 11),
    )
    private val request = Facts(1, name = "Işık", folder = "/home/builder/Developer/Dünya", program = "codex",
        status = "working", openAsyncQuestions = 1)

    @Test fun multilingualTermsIncludeVisibleMetaAndRespectWholeIds() {
        fun found(query: String, row: Facts = request) =
            ClientSearch(query).score(row, "Örnek", layout, true) != null
        assertTrue(found("ORNEK isik COＤEX #1 dunya"))
        assertFalse(found("#1", request.copy(id = 11)))
        assertFalse(found("1", request.copy(id = 11)))
        assertFalse(found("developer"))
        assertTrue(found("developer/dun"))
        assertTrue(found("sabitlenmis okunmamis soru bekliyor"))
        assertTrue(found("waiting unread pinned"))
        assertTrue(found("calisiyor", request.copy(openAsyncQuestions = 0)))
        assertTrue(found("yardimci #3", request.copy(id = 3)))
        assertFalse(found("#1 #11"))
        assertFalse(found("working", request.copy(exitStatus = 0)))
    }

    /** By the words that its row says, and by those that a person may know from before. */
    @Test fun aTerminalOfAComputerThatIsAwayIsNotConnectedAndNothingElse() {
        for (words in listOf("not connected", "bağlı değil", "offline", "cevrimdisi")) {
            assertTrue(words, ClientSearch(words).score(request, "Lab", layout, false) != null)
            assertNull(words, ClientSearch(words).score(request, "Lab", layout, true))
        }
        assertNull(ClientSearch("waiting").score(request, "Lab", layout, false))
    }

    @Test fun collapsedHelpersAreHiddenOnlyUnderTheirOwnParent() {
        assertEquals(listOf(11, 12, 1, 3, 4), layout.visibleIds(emptySet()))
        assertEquals(listOf(11, 12, 1), layout.visibleIds(setOf(1)))
        assertEquals(listOf(11, 1, 3), layout.visibleIds(setOf(11, 3)))
        assertEquals(layout.ordered, layout.visibleIds(setOf(9)))
    }

    @Test fun directNamesSortBeforePrefixesSubstringsAndMetadata() {
        val query = ClientSearch("dosya")
        assertEquals(0, query.score("Dosya"))
        assertEquals(1, query.score("Dosya aç"))
        assertEquals(2, query.score("Projede dosya"))
        assertEquals(3, query.score("Aç", "DOSYA"))
        assertNull(query.score("Oturumlar"))
    }
}
