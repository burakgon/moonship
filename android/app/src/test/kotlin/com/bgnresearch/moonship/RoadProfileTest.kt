package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RoadWay
import com.bgnresearch.moonship.bridge.Ticket
import com.bgnresearch.moonship.bridge.base64
import java.io.Closeable
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** A computer that the road leads to (ADR-0087): in which order what lets the phone in is asked, and what of it is kept. */
class RoadProfileTest {
    private val way = RoadWay("ab".repeat(32), listOf("192.0.2.7:47762"), listOf("studio.local:47762"))
    private val endpoint = Endpoint("100.64.0.9", "someone", 22, listOf("SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')))
    private val device = ByteArray(16) { 3 }.base64()
    private fun ticket(expires: Long) = Ticket.restored(JSONObject().put("grant", JSONObject().put("port", 4317)
        .put("certificate", ByteArray(80) { 7 }.base64()).put("expires", expires)).toString())
    private fun paired(expires: Long = 4_000_000_000L) = DirectAccess(ticket(expires), endpoint.user, device)
    private val known = Profile("Studio", endpoint, installation = device, keeper = ByteArray(12) { 7 }.base64(), login = Credential.password("fixture"), link = way)

    private fun List<Direct>.told() = map { if (it.road == null) it.host else "road" }

    @Test fun theRoadComesFirstAndLeadsToWhereThePhoneKnowsItToo() {
        assertEquals(listOf("192.0.2.7:47762", "100.64.0.9:47762"), known.road!!.at)
        assertEquals(listOf("road"), known.entries.told())
        assertEquals("Moonship Direct is for one whose Moonship is older again", listOf("road", "100.64.0.9", "studio.lan"), known.copy(direct = paired(), alternate = "studio.lan").entries.told())
        assertEquals("What the phone was let in by for a time is over, the road is not", listOf("road"), known.copy(direct = paired(1)).entries.told())
        assertEquals(listOf("100.64.0.9"), known.copy(link = null, direct = paired()).entries.told())
        // A person wants SSH alone, or it is reached over a server in between.
        for (other in listOf(known.copy(route = Route.SSH), known.copy(jump = "other"), known.copy(mode = Mode.Shell), known.copy(installation = null)))
            assertEquals(emptyList<String>(), other.entries.told())
    }

    @Test fun itIsKeptWithTheComputer() {
        val restored = Profile.restored(known.storage())
        assertEquals(known.login!!.storage(), restored.login!!.storage())
        assertEquals(known, restored.copy(login = known.login))
        val before = known.copy(link = null)
        assertFalse(before.storage().has("link"))
        assertTrue(known.comesBack && !known.directOnly)
        assertTrue("Nothing but the road leads there", known.copy(endpoint = endpoint.copy(fingerprints = emptyList()), login = null).directOnly)
    }

    @Test fun whichOfThemIsUsedIsChosenWithoutAPairing() {
        assertEquals(Route.SSH, known.withTransport(Route.SSH, "")?.route)
        assertEquals(Route.Automatic, known.copy(route = Route.SSH).withTransport(Route.Automatic, "")?.route)
        assertNull("Neither is there", known.copy(link = null).withTransport(Route.Automatic, ""))
        // One that was paired before goes on with what is written of it, also where that is over.
        assertEquals("10.0.0.4", known.copy(direct = paired(1)).withTransport(Route.Automatic, "10.0.0.4")?.access?.address)
    }

    private class Line(val name: String) : Closeable { override fun close() = Unit }

    @Test fun theOthersAreAskedLater() {
        val both = known.copy(direct = paired(), alternate = "studio.lan").entries
        assertEquals(listOf(0L, 700L, 765L), both.indices.map(both.pace()))
        val direct = both.drop(1)
        assertEquals(listOf(0L, 65L), direct.indices.map(direct.pace()))
    }

    @Test fun oneThatTurnsThePhoneAwayByTheRoadMayKnowItAsBefore() = runBlocking {
        suspend fun first(vararg how: Pair<Long, Any>): String = try {
            firstOf(how.toList(), { 0 }, { !it.retryable && it != Failure.Forgotten }) { (wait, comes) ->
                delay(wait)
                if (comes is Failure) throw LinkException(comes)
                Line(comes as String)
            }.name
        } catch (error: LinkException) { error.failure.name }
        assertEquals("direct", first(0L to Failure.Forgotten, 30L to "direct"))
        assertEquals("Forgotten", first(0L to Failure.Forgotten, 5L to Failure.Offline))
        assertEquals("Forgotten", first(5L to Failure.Forgotten, 0L to Failure.Offline))
        assertEquals("Another computer answers there", "Installation", first(0L to Failure.Installation, 3_600_000L to "direct"))
    }

    @Test fun aSignInBesideTheRoadSaysWhatIsTheMatter() = runBlocking {
        suspend fun came(road: suspend () -> Line, login: suspend () -> Line): String = try {
            soonest(listOf(road, login), 20, telling = 1) { it == Failure.Keeper }.name
        } catch (error: LinkException) { error.failure.name }
        fun fails(failure: Failure): suspend () -> Line = { throw LinkException(failure) }
        assertEquals("road", came({ Line("road") }, { error("Nobody signs in") }))
        assertEquals("ssh", came(fails(Failure.Timeout)) { Line("ssh") })
        assertEquals("ssh", came({ delay(3_600_000); Line("road") }) { Line("ssh") })
        assertEquals("Authentication", came(fails(Failure.Timeout), fails(Failure.Authentication)))
        assertEquals("A person decides that, and nobody signs in for it", "Keeper", came(fails(Failure.Keeper)) { error("Nobody signs in") })
    }
}
