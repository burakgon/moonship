package com.bgnresearch.moonship

import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test

class PublicReleaseTest {
    private val notes = """
        ## 0.15.5 · 2026-12-15

        ### Projects

        - Open a folder.
        - Return to the same terminal.

        ### Mobile source

        - Türkçe · Keep reading.
    """.trimIndent()

    @Test fun theTaggedReleaseKeepsItsHeadingsAndLiteralItems() {
        val release = checkNotNull(PublicRelease.parse("0.15.5", notes.encodeToByteArray()))
        assertEquals("0.15.5", release.version)
        assertEquals("2026-12-15", release.date)
        assertEquals(listOf("Projects", "Mobile source"), release.sections.map { it.title })
        assertEquals(listOf("Open a folder.", "Return to the same terminal."), release.sections.first().items)
        assertEquals("Türkçe · Keep reading.", release.sections.last().items.single())
    }

    @Test fun aSingleReleaseMustMatchTheTagAndHaveARealDate() {
        fun parse(version: String, source: String) = PublicRelease.parse(version, source.encodeToByteArray())
        assertNull(parse("0.15.6", notes))
        for (tag in listOf("", "v0.15.5", "0.15", "0.015.5", "0.15.5-dev", "٠.١٥.٥", "0.15.4294967296")) {
            assertNull(tag, parse(tag, notes.replace("0.15.5", tag)))
        }
        for (day in listOf("2026-02-29", "2026-12", "2026-12-15 XYZ", "0000-01-01", "2026-12-15\t")) {
            assertNull(day, parse("0.15.5", notes.replace("2026-12-15", day)))
        }
        assertNull(parse("0.15.5", "$notes\n$notes"))
        assertNull(parse("0.15.5", notes.substringBefore("- ")))
        assertNull(parse("0.15.5", "$notes\n### Empty section\n"))
        assertNull(parse("0.15.5", "$notes\n-   "))
        assertNotNull(parse("0.15.5", notes.replace("\n", "\r\n")))
    }

    @Test fun untrustedContentMustFitThePlainTextLimits() {
        fun parse(s: String) = PublicRelease.parse("0.15.5", s.encodeToByteArray())
        assertNull(PublicRelease.parse("0.15.5", notes.encodeToByteArray() + 0xff.toByte()))
        for (item in listOf("go\u0000", "fake\u202Etitle", "\u2067RTL", "title\u2028line", "\uFEFFtext",
            "text\t", "one\r- two", "<a href='app://x'>", "![image](https://a)", "[link][ref]",
            "```bash", "ğ".repeat(384))) {
            assertNull(item.take(32), parse("$notes\n- $item"))
        }
        assertNull(parse("$notes\n### " + "a".repeat(101) + "\n- Item"))
        assertNull(parse(notes + "\n- Next".repeat(92)))
        assertNull(parse(notes + "\n".repeat(32768)))
        assertNotNull(parse(notes + "\n- " + "a".repeat(766)))
    }

    private val latest = "https://github.com/burakgon/moonship/releases/latest/download/release-notes.md"
    private val tagged = "https://github.com/burakgon/moonship/releases/download/v0.15.5/release-notes.md"
    private val asset = "https://release-assets.githubusercontent.com/github-production-release-asset/1489206358/asset?sig=offline"

    private open class Reply(
        url: URL, private val redirect: String?, body: ByteArray, private val length: Long = -1,
    ) : HttpURLConnection(url) {
        override fun getContentLengthLong() = length
        val stream = body.inputStream()
        var closed = false
        override fun connect() = Unit
        override fun disconnect() { closed = true }
        override fun usingProxy() = false
        override fun getResponseCode() = if (redirect == null) 200 else 302
        override fun getHeaderField(name: String) = if (name == "Location") redirect else null
        override fun getInputStream() = stream
    }

    @Test fun onlyTheExplicitPublicRequestCanFollowGitHubToTheTypedReleaseAsset() {
        val opened = mutableListOf<Reply>()
        val result = runBlocking {
            ReleaseFeed.load { url ->
                val next = listOf(tagged, asset, null)[opened.size]
                Reply(url, next, notes.encodeToByteArray()).also { opened.add(it) }
            }
        }
        assertEquals("0.15.5", result?.version)
        assertEquals(listOf(latest, tagged, asset), opened.map { it.url.toString() })
        for (request in opened) {
            assertFalse(request.instanceFollowRedirects)
            assertFalse(request.useCaches)
            assertTrue(request.closed)
            assertTrue(request.connectTimeout in 1..12000 && request.readTimeout in 1..12000)
            assertEquals("no-store", request.getRequestProperty("Cache-Control"))
            assertEquals("Moonship", request.getRequestProperty("User-Agent"))
            assertEquals("identity", request.getRequestProperty("Accept-Encoding"))
            assertEquals(setOf("Cache-Control", "User-Agent", "Accept-Encoding"), request.requestProperties.keys)
        }
    }

    @Test fun otherHostsPathsTagsAndFragmentsStopBeforeTheNextRequest() = runBlocking {
        suspend fun rejects(vararg redirects: String) {
            var opened = 0
            val release = ReleaseFeed.load { url ->
                Reply(url, redirects.getOrNull(opened++), notes.encodeToByteArray())
            }
            assertNull(redirects.joinToString(), release)
            assertTrue(opened <= redirects.size.coerceAtLeast(1))
        }
        rejects()
        for (bad in listOf(latest, asset, tagged.replace("https:", "http:"), tagged.replace("com", "com:443"),
            tagged.replace("burakgon", "other"), tagged.replace("0.15.5", "0.15.5-dev"), "$tagged#bad")) {
            rejects(bad)
        }
        for (bad in listOf(tagged, "file://invalid", asset.replace("https:", "http:"), "$asset#next",
            asset.replace("com/", "com@other.example/"), asset.replace("1489206358", "1"),
            asset.replace("1489206358", ".."), asset + "\nTarget")) {
            rejects(tagged, bad)
        }
        rejects(tagged, asset, asset)
        assertNull(ReleaseFeed.load { url ->
            Reply(url, if (url.toString() == latest) tagged else null, notes.replace("0.15.5", "0.15.6").encodeToByteArray())
        })
    }

    @Test fun aMissingTruncatedOrOversizedAssetNeverBecomesARelease() = runBlocking {
        val data = notes.encodeToByteArray()
        suspend fun read(body: ByteArray, length: Long) = ReleaseFeed.load { url ->
            Reply(url, if (url.toString() == latest) tagged else null, body, length)
        }
        assertEquals("0.15.5", read(data, data.size.toLong())?.version)
        assertNull(read(data, data.size + 1L))
        assertNull(read(data, Long.MAX_VALUE))
        assertNull(read(data, 0))
        val large = ByteArray(128 * 1024)
        lateinit var response: Reply
        assertNull(ReleaseFeed.load { url ->
            Reply(url, if (url.toString() == latest) tagged else null, large).also { response = it }
        })
        assertEquals(32769, large.size - response.stream.available())
        assertTrue(response.closed)
        assertNull(ReleaseFeed.load { throw java.io.IOException("Offline") })
    }

    @Test fun leavingDuringAStalledReadClosesItWithoutFollowingALateRedirect() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val stopped = CountDownLatch(1)
        val connections = AtomicInteger()
        val fetch = launch {
            ReleaseFeed.load { url ->
                connections.incrementAndGet()
                object : Reply(url, tagged, ByteArray(0)) {
                    override fun getResponseCode(): Int {
                        started.complete(Unit)
                        stopped.await(2, TimeUnit.SECONDS)
                        return 302
                    }
                    override fun disconnect() { stopped.countDown() }
                }
            }
        }
        withTimeout(5_000) { started.await() }
        fetch.cancel()
        assertTrue(stopped.await(1, TimeUnit.SECONDS))
        fetch.join()
        assertEquals(1, connections.get())
    }

    @Test fun releaseOrderUsesNumbersAndIgnoresThePrivateBuildSuffix() {
        fun compare(version: String) = checkNotNull(PublicRelease.parse(
            version, notes.replace("0.15.5", version).encodeToByteArray(),
        )).comparedTo("0.15.6-dev")
        assertEquals(0, compare("0.15.6"))
        assertTrue(compare("0.15.10") > 0)
        assertTrue(compare("0.14.700") < 0)
        assertTrue(compare("1.0.0") > 0)
    }
}
