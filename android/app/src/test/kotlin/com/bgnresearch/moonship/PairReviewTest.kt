package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ConnectionCard
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.NetworkProxy
import com.bgnresearch.moonship.bridge.ProxyKind
import java.util.Base64
import org.junit.Assert.*
import org.junit.Test

class PairReviewTest {
    private fun pin(id: Int) = "SHA256:" + Base64.getEncoder().withoutPadding().encodeToString(ByteArray(32) { id.toByte() })
    private val endpoint = Endpoint("studio.local", "deniz", 2200, listOf(pin(1), pin(2)))
    private val card = ConnectionCard.SSH("Computer", endpoint, "100.80.0.20")
    private val saved = Profile("Study", endpoint.copy(host = "Studio.Local.", fingerprints = listOf(pin(2))))

    @Test fun offerTheMissingAddressOnlyOnceWithoutChangingPins() {
        val match = card.review(listOf(saved))
        assertFalse(match.conflict)
        assertEquals(saved.id, match.saved!!.id)
        assertEquals(saved.endpoint, match.saved.endpoint)
        assertEquals(card.alternate, match.candidate)
        val other = saved.copy(endpoint = saved.endpoint.copy(host = card.alternate))
        assertEquals(card.endpoint.host, card.review(listOf(other)).candidate)
        assertNull(card.review(listOf(saved.copy(alternate = "manual.lan"))).candidate)
        assertNull(card.copy(alternate = "Studio.Local").review(listOf(saved)).candidate)
        assertNull(card.copy(alternate = "").review(listOf(saved)).candidate)
    }

    @Test fun anyConflictWinsRegardlessOfOrderEvenWhenOneEndpointIsTrusted() {
        val different = Profile("Other", endpoint.copy(host = card.alternate, fingerprints = listOf(pin(3))))
        for (list in listOf(listOf(saved, different), listOf(different, saved))) {
            val match = card.review(list)
            assertTrue(match.conflict)
            assertNull(match.candidate)
            assertEquals(different.id, match.saved!!.id)
        }
        assertTrue(card.review(listOf(saved.copy(endpoint = endpoint.copy(fingerprints = emptyList())))).conflict)
        val other = Profile("Second", endpoint.copy(host = card.alternate))
        val match = card.review(listOf(other, saved))
        assertEquals(saved.id, match.saved!!.id)
        assertNull(match.candidate)
    }

    @Test fun onlyUnproxiedMoonshipProfilesForTheSameAccountParticipate() {
        val unrelated = listOf(
            saved.copy(endpoint = endpoint.copy(port = 22)),
            saved.copy(endpoint = endpoint.copy(user = "Deniz")),
            saved.copy(endpoint = endpoint.copy(host = "elsewhere.local")),
            saved.copy(mode = Mode.Shell),
            saved.copy(jump = "other"),
            saved.copy(proxy = NetworkProxy(ProxyKind.SOCKS5, "hop", 8080)),
        )
        assertEquals(SshReview(), card.review(unrelated))
        assertEquals(card.review(listOf(saved)), card.review(unrelated + saved))
    }

    @Test fun equivalentIPv6LiteralsCannotBypassASavedKey() {
        val source = card.copy(endpoint = endpoint.copy(host = "fd00::a"), alternate = "")
        val conflict = saved.copy(endpoint = endpoint.copy(host = "[fd00:0:0:0:0:0:0:a]", fingerprints = listOf(pin(9))))
        assertTrue(source.review(listOf(conflict)).conflict)
        assertEquals("SshReview(conflict=true)", source.review(listOf(conflict)).toString())
    }

    @Test fun reviewChangesWithIdentityOrAddressButNotWithTerminalActivity() {
        val initial = card.review(listOf(saved))
        assertNotEquals(initial, card.review(listOf(saved.copy(alternate = "private.lan"))))
        assertNotEquals(initial, card.review(listOf(saved.copy(keeper = "changed"))))
        assertNotEquals(initial, card.review(listOf(saved.copy(endpoint = endpoint))))
        assertEquals(initial, card.review(listOf(saved.copy(selected = 7))))
    }

    @Test fun aLoginKeepsCurrentTerminalMetadataButRejectsConfigurationChanges() {
        val active = saved.copy(selected = 7, receipts = mapOf(7 to "read"))
        assertTrue(saved.sameConfiguration(active))
        assertFalse(saved.sameConfiguration(active.copy(route = Route.SSH)))
        assertFalse(saved.sameConfiguration(active.copy(alternate = "new.example")))
        assertFalse(saved.sameConfiguration(active.copy(name = "Renamed")))
        assertEquals(active, saved.keepActivity(active))
        val changed = saved.copy(endpoint = endpoint.copy(user = "other"))
        assertNull(changed.keepActivity(active).selected)
        assertTrue(changed.keepActivity(active).receipts.isEmpty())
    }
}
