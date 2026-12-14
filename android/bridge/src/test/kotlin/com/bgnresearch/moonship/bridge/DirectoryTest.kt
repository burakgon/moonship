package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class DirectoryTest {
    private fun peer(name: String, address: String, os: String = "linux") = JSONObject()
        .put("HostName", name).put("Online", true).put("OS", os)
        .put("TailscaleIPs", JSONArray().put(address))

    private fun report(vararg values: JSONObject): JSONObject {
        val peers = JSONObject()
        values.forEachIndexed { i, p -> peers.put("private-$i", p) }
        return JSONObject().put("Peer", peers)
    }

    private fun JSONObject.parse() = ComputerDirectory.parse(toString().encodeToByteArray())

    private fun rejected(block: () -> Unit) = assertThrows(LinkException::class.java, block)

    @Test fun offlineFilesYieldOnlyOnlineComputerHintsAndNeverProfileMaterial() {
        val v6 = "fd7a:115c:a1e0::1"
        val source = peer("Desk", v6).put("DNSName", "Desk.Team.ts.net.")
            .put("TailscaleIPs", JSONArray().put(v6).put("100.80.0.1"))
            .put("sshHostKeys", JSONArray().put("not a usable SSH pin"))
            .put("ControlURL", "sensitive").put("UserID", 66)
        val peers = report(
            peer("Second", "100.90.1.2"), peer("Alpha", "fd7a:115c:a1e0::2"),
            peer("Third", "100.80.0.1"), peer("Offline", "100.100.0.1").put("Online", false),
            peer("Expired", "100.80.3.4").put("Expired", true),
            peer("Guest", "100.80.3.8").put("ShareeNode", true),
            peer("Phone", "100.80.3.10", "Android"), peer("Phone", "100.80.3.11", "ios"),
            peer("Provider", "100.80.3.13").put("DNSName", "Vpn.MULLVAD.ts.net."),
            peer("Relay", "100.80.3.12").put("ExitNodeOption", true).put("Location", JSONObject()),
            peer("Bad", "100.80.3.14").put("Expired", "false"),
            peer("Local", "192.168.1.3"), peer("Extra", "fd7a:115c:a1e0:0:0:0:0:2"),
        ).put("Self", source).parse()
        assertEquals(listOf("Desk", "Alpha", "Second"), peers.map { it.name })
        assertTrue(peers[0].source && peers[0].publishedSSH && peers[0].matches("desk.team.ts.NET."))
        assertTrue(peers[1].matches("[FD7A:115C:A1E0:0:0:0:0:2]"))
        assertFalse(peers[0].matches("Desk"))
        assertEquals("100.80.0.1", peers[0].address)
        assertFalse(peers.toString().contains("sensitive"))
        assertFalse(peers.toString().contains("100."))
    }

    @Test fun pinVerificationNeverUsesAnUnrelatedIpAddressOrABadDomain() {
        for (address in listOf("1.1.1.1", "100.63.1.1", "100.128.1.0", "100.64.1.01", "100.64.0.256",
            "100.77.1.2%eth0", "fd7a:115c:a1e1::1", "::1", "fd7a:115c:a1e0::10%eth0", "localhost")) {
            assertTrue(report(peer("bad", address)).parse().isEmpty())
        }
        val row = report(peer("B\u202Ead", "100.64.0.1").put("DNSName", "bad..example")).parse().single()
        assertEquals(row.address, row.name)
        assertNull(row.dns)
        assertFalse(row.matches("100.64.0.1.example"))
        assertTrue(row.matches("100.64.0.1"))
    }

    @Test fun malformedAndExcessiveDataNeverReachesARecursiveDecoder() {
        val root = report(peer("a", "100.64.0.1"))
        assertEquals(Failure.Offline, rejected { root.put("BackendState", "Starting").parse() }.failure)
        rejected { JSONObject().parse() }
        rejected { ComputerDirectory.parse(ByteArray(ComputerDirectory.MAXIMUM + 1)) }
        rejected { ConnectionCard.parse("[".repeat(7000).encodeToByteArray()) }
        rejected { ComputerDirectory.parse("{\"Peer\":{}} extra".encodeToByteArray()) }
        rejected { ComputerDirectory.parse("{\"Peer\":{'test':[]}}".encodeToByteArray()) }
        val many = (0..2048).map { peer("Computer", "100.65.${it / 256}.${it % 256}") }
        assertEquals(Failure.Overflow, rejected { report(*many.toTypedArray()).parse() }.failure)
        assertEquals("Test [ \" ]'//", report(peer("Test [ \" ]'//", "100.127.255.255")).parse().single().name)
    }

    @Test fun pairedArrayChecksTypesUniquenessAndIdentityOfTheSource() {
        val first = JSONObject().put("name", "Study").put("address", "100.90.1.1")
            .put("system", "macOS").put("publishedSSH", true).put("source", true)
        val second = JSONObject(first.toString()).put("address", "100.90.1.2")
        fun read(vararg rows: JSONObject) = ComputerDirectory.decode(JSONArray(rows.toList()).toString().encodeToByteArray())
        assertTrue(read(first).single().publishedSSH)
        rejected { read(first, second) }
        rejected { read(first, second.put("source", false).put("address", "100.90.1.1")) }
        rejected { read(first.put("name", "A\nB")) }
        rejected { read(first.put("name", "Study").put("source", "true")) }
        rejected { read(first.put("source", true).put("address", "::1")) }
    }
}
