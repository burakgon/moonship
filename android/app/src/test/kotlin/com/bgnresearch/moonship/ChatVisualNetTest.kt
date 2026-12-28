package com.bgnresearch.moonship

import java.io.ByteArrayInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What a page of an answer may load, and from where: the six places, and nothing else. */
class ChatVisualNetTest {
    @get:Rule val folder = TemporaryFolder()

    private class Site(at: URL, private val code: Int, private val headers: Map<String, String>, private val body: ByteArray) : HttpURLConnection(at) {
        val sent = LinkedHashMap<String, String>()
        override fun setRequestProperty(key: String, value: String) { sent[key] = value }
        override fun connect() = Unit
        override fun disconnect() = Unit
        override fun usingProxy() = false
        override fun getResponseCode() = code
        override fun getHeaderField(name: String): String? = headers[name]
        override fun getContentType(): String? = headers["Content-Type"]
        override fun getContentLengthLong(): Long = headers["Content-Length"]?.toLong() ?: -1
        override fun getInputStream(): InputStream = ByteArrayInputStream(body)
    }

    private val asked = mutableListOf<String>()
    private var sites: (URL) -> Site = { Site(it, 200, mapOf("Content-Type" to "text/javascript; charset=utf-8"), "draw()".encodeToByteArray()) }
    private var time = 1_000_000L
    private fun net(at: File = folder.root) = PageNet(at, { time }) { url ->
        synchronized(asked) { asked += url.toString() }
        sites(url)
    }

    @Test fun onlyTheSixPlacesByTheirUsualWay() {
        for (address in listOf("https://cdn.jsdelivr.net/npm/chart.js", "https://UNPKG.com/d3@7", "https://fonts.googleapis.com:443/css2?family=Inter", "https://esm.sh/x#part", "https://fonts.googleapis.com/css?family=Inter|Roboto"))
            assertTrue(address, PageNet.placeOf(address) != null)
        assertEquals("https://fonts.googleapis.com/css?family=Inter%7CRoboto", PageNet.placeOf("https://fonts.googleapis.com/css?family=Inter|Roboto#a"))
        for (address in listOf("http://cdn.jsdelivr.net/npm/chart.js", "https://cdn.jsdelivr.net:8443/a", "https://orbit@cdn.jsdelivr.net/a", "https://cdn.jsdelivr.net.orbit.example/a", "https://evilunpkg.com/a", "https://jsdelivr.net/a",
            "https://a.unpkg.com/a", "ftp://unpkg.com/a", "file:///etc/hosts", "content://com.bgnresearch.moonship/a", "data:text/plain,a", "https://127.0.0.1/a", "https://cdn.jsdelivr.net\\@orbit.example/a", "//unpkg.com/a", "", "https://"))
            assertNull(address, net().get(address))
        assertEquals("nobody was asked", emptyList<String>(), asked)
    }

    @Test fun nothingIsSaidOfWhoAsks() {
        lateinit var site: Site
        sites = { url -> Site(url, 200, mapOf("Content-Type" to "text/css"), "a{}".encodeToByteArray()).also { site = it } }
        val came = net().get("https://unpkg.com/a.css")!!
        assertEquals(listOf("text/css", null, "a{}"), listOf(came.type, came.charset, came.bytes.decodeToString()))
        assertEquals(setOf("User-Agent", "Accept"), site.sent.keys)
        assertTrue(site.sent.values.none { "Moonship" in it })
    }

    /** One of the places may send on, as to a version, but to none that is no place of these. */
    @Test fun itIsLedOnWithinThePlacesAlone() {
        sites = { url -> when (url.path) {
            "/d3" -> Site(url, 302, mapOf("Location" to "/d3@7.9.0"), ByteArray(0))
            "/d3@7.9.0" -> Site(url, 301, mapOf("Location" to "https://cdn.jsdelivr.net/npm/d3@7.9.0"), ByteArray(0))
            "/out" -> Site(url, 302, mapOf("Location" to "https://orbit.example/a"), ByteArray(0))
            "/down" -> Site(url, 302, mapOf("Location" to "http://unpkg.com/a"), ByteArray(0))
            "/round" -> Site(url, 302, mapOf("Location" to "/round"), ByteArray(0))
            else -> Site(url, 200, mapOf("Content-Type" to "text/javascript"), "d3".encodeToByteArray())
        } }
        assertEquals("d3", net().get("https://unpkg.com/d3")!!.bytes.decodeToString())
        for (path in listOf("out", "down", "round")) assertNull(path, net().get("https://unpkg.com/$path"))
        assertTrue(asked.toString(), asked.none { "orbit" in it || it.startsWith("http:") })
        assertTrue("it is not led on for ever", asked.count { it.endsWith("/round") } < 10)
    }

    @Test fun whatIsTooLargeOrNotThereIsNone() {
        for (site in listOf<(URL) -> Site>({ Site(it, 404, emptyMap(), ByteArray(0)) }, { Site(it, 200, mapOf("Content-Length" to "99000000"), ByteArray(9)) }, { Site(it, 200, emptyMap(), ByteArray(13 shl 20)) }, { throw IOException("no net") })) {
            sites = site
            assertNull(net().get("https://unpkg.com/a"))
        }
    }

    @Test fun itStaysForAWhileAndWithTheNetAway() {
        val address = "https://unpkg.com/a.js"
        assertEquals("draw()", net().get(address)!!.bytes.decodeToString())
        folder.root.listFiles()!!.single().setLastModified(time)
        // The app was started again.
        val kept = net().get(address)!!
        assertEquals(listOf("text/javascript", "utf-8", "draw()"), listOf(kept.type, kept.charset, kept.bytes.decodeToString()))
        assertEquals(1, asked.size)
        // A long time later it is asked for again, and what is here does where nobody answers.
        time += 30L * 24 * 60 * 60_000
        sites = { throw IOException("no net") }
        assertEquals("draw()", net().get(address)!!.bytes.decodeToString())
        assertEquals(2, asked.size)
    }

    @Test fun severalThatWantItAreAnsweredByOneAsking() {
        val goes = CountDownLatch(1)
        sites = { url -> goes.await(); Site(url, 200, mapOf("Content-Type" to "text/javascript"), "d3".encodeToByteArray()) }
        val net = net()
        val had = AtomicInteger()
        val all = List(6) { thread { if (net.get("https://unpkg.com/d3")?.bytes?.decodeToString() == "d3") had.incrementAndGet() } }
        Thread.sleep(100)
        goes.countDown()
        all.forEach { it.join(5_000) }
        assertEquals(6 to 1, had.get() to asked.size)
    }
}
