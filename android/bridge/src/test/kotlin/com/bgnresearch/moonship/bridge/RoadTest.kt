package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Where a computer is found by the road, as it says it itself. */
class RoadTest {
    private val id = "ab".repeat(32)

    @Test fun aWayIsReadAsItWasWritten() {
        val way = RoadWay(id, listOf("192.0.2.7:47762", "[2001:db8::7]:47762"), listOf("studio.local:47762"), "https://relay.example")
        assertEquals(way, RoadWay.of(way.json()))
        assertEquals(listOf("192.0.2.7", "2001:db8::7", "studio.local"), way.hosts)
        assertEquals(RoadWay(id), RoadWay.of(JSONObject().put("id", id)))
    }

    @Test fun aLaterComputerMaySayMoreAndWhatIsNoWayIsNone() {
        val later = JSONObject("""{"id":"$id","at":["192.0.2.7:47762",7,""],"names":"studio","relay":{},"by":"satellite"}""")
        assertEquals(RoadWay(id, listOf("192.0.2.7:47762")), RoadWay.of(later))
        for (other in listOf("""{}""", """{"id":7}""", """{"id":"${id.uppercase()}"}""", """{"id":"${id.drop(1)}"}"""))
            assertNull(other, RoadWay.of(JSONObject(other)))
        assertNull(RoadWay.of(null))
    }

    /** The phone knows its computers under addresses that they themselves do not: that of a Tailscale network, or a name. */
    @Test fun whatThePhoneKnowsItByLeadsThereToo() {
        val way = RoadWay(id, listOf("192.0.2.7:50123"))
        assertEquals("At the port that it has", listOf("192.0.2.7:50123", "100.64.0.9:50123"), way.known("100.64.0.9").at)
        assertEquals(listOf("192.0.2.7:50123", "[2001:db8::9]:50123"), way.known("[2001:db8::9]").at)
        assertEquals(listOf("studio.tail.example:50123"), way.known("studio.tail.example").names)
        assertEquals("Once", way, way.known("192.0.2.7"))
        assertEquals(way, way.known(""))
        assertEquals("One that a router opened for it is that one's alone", listOf("198.51.100.4:6001", "192.0.2.7:47762", "100.64.0.9:47762"),
            RoadWay(id, listOf("198.51.100.4:6001", "192.0.2.7:47762")).known("100.64.0.9").at)
        assertEquals(listOf("studio.local:47762"), RoadWay(id).known("studio.local").names)
    }
}
