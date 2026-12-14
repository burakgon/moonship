package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PairingTest {
    private val now = 2_000_000_000L
    private val pin = "SHA256:" + ByteArray(32) { 3 }.base64().trimEnd('=')
    private val endpoint = Endpoint("fe80::2", "dev", 2222, listOf(pin))
    private fun ssh() = JSONObject().put("version", 1).put("name", "Office").put("endpoint", endpoint.toJson())
    private fun direct() = JSONObject().put("version", 2).put("name", "Çalışma / Pro")
        .put("host", "192.168.1.20").put("alternate", "100.64.1.2").put("user", "dev")
        .put("nonce", ByteArray(32) { 1 }.base64()).put("server", ByteArray(32) { 2 }.base64())
        .put("expires", now + 120).put("port", 47761)
    private fun parse(json: JSONObject) = ConnectionCard.parse(json.toString().toByteArray(), now)
    private fun rejects(json: JSONObject, expected: Failure = Failure.Invalid) {
        assertEquals(expected, assertThrows(LinkException::class.java) { parse(json) }.failure)
    }

    @Test fun reviewShowsTheExactAccountAndPort() {
        val card = parse(ssh())
        assertEquals("dev@[fe80::2]:2222", card.endpoint.account)
        assertEquals(listOf(pin), card.endpoint.fingerprints)
        assertEquals("dev@studio", Endpoint("studio", "dev").account)
        assertTrue(validAddress("[::1]"))
    }

    @Test fun rejectAmbiguousOrUnsafeCards() {
        for (host in listOf(" ", "bad/name", "user@server", "[::1]:22", "host\n", "host\u202e", "[host]")) {
            rejects(ssh().put("endpoint", endpoint.copy(host = host).toJson()))
        }
        for (pins in listOf(listOf(), listOf(pin, pin), listOf(pin.dropLast(1)), listOf(pin + "="))) {
            rejects(ssh().put("endpoint", endpoint.copy(fingerprints = pins).toJson()))
        }
        rejects(ssh().put("name", "\u2066fake"))
        rejects(ssh().put("alternate", "invalid:22"))
        rejects(ssh().put("version", 1.5))
        rejects(ssh().put("endpoint", endpoint.toJson().put("port", 4_294_967_318L)))
        assertThrows(LinkException::class.java) { ConnectionCard.parse(ByteArray(8192)) }
        assertThrows(LinkException::class.java) { ConnectionCard.parse(byteArrayOf(0xc0.toByte(), 0x80.toByte())) }
    }

    @Test fun directDoesNotTreatTheCertificateAsAnSSHKey() {
        val direct = parse(direct()) as ConnectionCard.Direct
        assertEquals("192.168.1.20", direct.endpoint.host)
        assertEquals("100.64.1.2", direct.alternate)
        assertTrue(direct.endpoint.fingerprints.isEmpty())
        assertEquals(22, direct.endpoint.port)
        assertEquals(47761, direct.port)
        assertFalse(direct.toString().contains("nonce"))
    }

    @Test fun directRejectsExpiredAndUnusableAddressesWithoutContactingThem() {
        for (host in listOf("127.1", "localhost", "::", "::ffff:127.0.0.1", "255.255.255.255", "ff02::1", "000.2.3.4")) {
            rejects(direct().put("host", host))
        }
        rejects(direct().put("nonce", ByteArray(31).base64()))
        rejects(direct().put("expires", now), Failure.Expired)
        rejects(direct().put("expires", now + 181), Failure.Expired)
        rejects(direct().put("alternate", "192.168.1.20"))
    }

    @Test fun credentialsCannotAccidentallyPrintSecrets() {
        val secret = "an example only"
        assertFalse(Credential.password(secret).toString().contains(secret))
        assertFalse(NetworkProxy(ProxyKind.HTTP, "proxy", 8080, "dev", secret).toString().contains(secret))
    }
}
