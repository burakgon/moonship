package com.bgnresearch.moonship

import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Test

class WebAddressTest {
    private fun site(text: String) = checkNotNull(WebAddress.parse(text))

    @Test fun everyWayToWriteTheComputerItselfIsKnown() {
        for (local in listOf("localhost.", "App.Localhost", "127.0.0.1", "127.3", "127.0.1", "0.0.0.0",
            "127.12.18.1", "0177.0.0.1", "0x7f000001", "0x7f.0.1", "2130706433", "[::1]", "[::]",
            "[0:0:0:0:0:0:0:1]", "[::ffff:127.0.0.1]", "[::ffff:7f00:1]", "１２７。０。０。１")) {
            val address = site("http://$local")
            assertTrue(local, address.local)
            assertFalse(address.tls)
            assertEquals(80, address.port)
        }
        // What is typed without its beginning has a certificate where it is a name of the internet's kind.
        for (named in listOf("127.example.org", "localhost.example.com", "example.com", "ünicode.example")) {
            assertFalse(named, site(named).local)
            assertTrue(named, site(named).tls)
        }
        for (near in listOf("128.0.0.1", "0x80000001", "128.3", "[::2]", "[::ffff:192.0.2.7]", "wiki", "nas.local", "render_box:8080")) {
            assertFalse(near, site(near).local)
            assertFalse(near, site(near).tls)
        }
        assertEquals("http://localhost:3000", site("3000").url)
        assertEquals("https://127.0.0.1", site("https://127.1").url)
        assertEquals("http://render_box.acme.example:8080/a", site("http://Render_box.acme.example:8080/a").url)
    }

    @Test fun neverAllowUserInfoSchemesControlsBadPortsOrAmbiguousHosts() {
        for (bad in listOf("file:///data", "javascript:location", "content://phone", "ftp://a", "//example.org",
            "http://dev\\@example.org", "https://dev@example.org", "https://dev:x@example.org", "https://a%40b.example",
            "http://@localhost:4173", "http://127.0.0.1:0", "65536", "localhost:+80", "localhost:65536",
            "host:-1", "http://example.org/abc\ndef", "https://bad\u202e.org", "http://01008.1", "0x100000000",
            "http://256.0.0.1", "http://1.2.3.4.5", "http://[::1%lo]", "http://[::1]wrong", "a".repeat(8192))) {
            assertNull(bad.take(16), WebAddress.parse(bad))
        }
        assertNull(WebAddress.parse("localhost:3020", typed = false))
        assertNull(WebAddress.parse("javascript:void(0)", typed = false))
    }

    @Test fun whatIsKeptOfAPageSaysWhatWasAskedForOnlyWhereItIsWanted() {
        val site = site("http://[::1]:4279/test%2Ftest/İçerik?q=two words#frag")
        assertEquals("http://[::1]:4279/test%2Ftest/%C4%B0%C3%A7erik", site.saved(false))
        assertTrue(site.saved(true).endsWith("?q=two%20words#frag"))
        assertFalse(site.toString().contains("frag"))
    }

    @Test fun recentLinksRetainBalancedPathsAndRejectCredentials() {
        val one = "https://example.org/to/a_(b)"
        val two = "http://localhost:3001"
        val text = "Open ($one), then $two. $one \nhttps://someone@example.invalid/path"
        assertEquals(listOf(one, two), WebAddress.links(text).map { it.url })
    }

}
