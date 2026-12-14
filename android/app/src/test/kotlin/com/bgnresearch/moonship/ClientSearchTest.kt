package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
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

    @Test fun filterStatusAndHostDataNeverSearchHiddenRoutesOrCredentials() {
        val profile = Profile("Ölçüm", Endpoint("studio.local", "deniz", 2222), alternate = "secret-route.lan")
        assertTrue(ClientSearch("olcum CONNECTED DENIZ 2222").matches(profile, Phase.Online))
        assertTrue(ClientSearch("bagli cevrimici").matches(profile, Phase.Online))
        assertFalse(ClientSearch("connected").matches(profile, Phase.Idle))
        assertFalse(ClientSearch("secret-route").matches(profile, Phase.Online))
        assertTrue(ClientSearch("cevrimdisi").score(request, "Lab", layout, false) != null)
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
