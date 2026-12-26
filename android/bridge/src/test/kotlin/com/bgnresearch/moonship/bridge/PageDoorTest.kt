package com.bgnresearch.moonship.bridge

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PageDoorTest {
    @Test fun onlyRecognizedLoopbackListenersSurviveAndIPv4Wins() {
        val rows = """
            p20
            cNode
            tIPv6
            n*:8080
            tIPv4
            n127.0.0.1:8080
            n0.0.0.0:443
            n10.1.2.3:1234
            n[fe80::1]:5123
            p77
            n*:4444
            cPython3.14
            tIPv6
            n[::1]:3030
            n*:8888
            p300
            cRubyScript
            n*:5555
            p301
            cRuby3
            nlocalhost:9988
            n127.0.0.1:65536
            n127.0.0.1:65535
        """.trimIndent()
        val servers = DevelopmentServer.parse(rows.toByteArray())
        assertEquals(listOf(DevelopmentServer(3030, "Python", true), DevelopmentServer(8080, "Node.js"),
            DevelopmentServer(8888, "Python", true), DevelopmentServer(65535, "Ruby")), servers)
        assertEquals("[::1]:3030", servers[0].address)
        assertEquals("localhost:8080", servers[1].address)
        val lots = "p1\ncVite\n" + (3000..3199).joinToString("\n") { "n*:$it" }
        assertEquals(128, DevelopmentServer.parse(lots.toByteArray()).size)
        assertThrows(LinkException::class.java) { DevelopmentServer.parse(ByteArray((256 shl 10) + 1)) }
    }

    @Test fun pairedInventoryMustAgreeExactlyWithThePreviewOpening() {
        val valid = """{"port":4173,"runtime":"Vite","ipv6":false}"""
        val entry = DevelopmentServer.decode("[$valid]".toByteArray()).single()
        val opening = ByteBuffer.wrap(entry.opening())
        assertEquals(opening.remaining() - 4, opening.int)
        val fields = JSONObject(ByteArray(opening.remaining()).also { opening.get(it) }.decodeToString())
        assertEquals(4173, fields.getInt("port"))
        assertEquals("Vite", fields.getString("runtime"))
        assertFalse(fields.getBoolean("ipv6"))
        assertEquals(3, fields.length())
        for (bad in listOf("$valid,$valid", valid.replace("false", "\"false\""), valid.replace("Vite", "unknown"),
            valid.replace("4173", "\"4173\""), valid.replace("4173", "-1"), valid.replace("4173", "22"),
            valid.replace("4173", "65536"), valid.replace("4173", "4294971469"))) {
            assertThrows(LinkException::class.java) { DevelopmentServer.decode("[$bad]".toByteArray()) }
        }
        assertThrows(LinkException::class.java) { DevelopmentServer(22, "Node.js").opening() }
    }

    private class Fragmented(data: ByteArray = ByteArray(0)) : BytePipe {
        val bytes = ByteArrayOutputStream()
        val input = ByteArrayInputStream(data)
        override fun write(bytes: ByteArray, offset: Int, count: Int) = this.bytes.write(bytes, offset, count)
        override fun read(target: ByteArray, offset: Int, count: Int) =
            input.read(target, offset, minOf(137, count)).coerceAtLeast(0)
        override fun close() {}
    }

    @Test fun framedPreviewHandlesSplitsHalfCloseAndOverflow() {
        val raw = Fragmented()
        val bytes = ByteArray(300_017) { (it and 255).toByte() }
        PreviewFrames(raw).write(bytes)
        val data = raw.bytes.toByteArray()
        assertEquals(65536, ByteBuffer.wrap(data).int)
        val preview = PreviewFrames(Fragmented(data + ByteArray(4) + data))
        assertArrayEquals(bytes, preview.readExactly(bytes.size))
        assertEquals(0, preview.read(ByteArray(1)))
        assertEquals(0, preview.read(ByteArray(1)))
        for (bad in listOf(-1, 65537, 4)) {
            val stream = PreviewFrames(Fragmented(ByteBuffer.allocate(4).putInt(bad).array()))
            assertThrows(LinkException::class.java) { stream.read(ByteArray(1)) }
        }
    }

    /** A place that says everything back, and then goodbye. */
    private class Echo : BytePipe {
        private val queue = LinkedBlockingQueue<ByteArray>()
        private var current = ByteArrayInputStream(ByteArray(0))
        @Volatile var stopped = false
        override fun write(bytes: ByteArray, offset: Int, count: Int) { queue.add(bytes.copyOfRange(offset, offset + count)) }
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            if (current.available() == 0) current = ByteArrayInputStream(queue.take())
            return current.read(target, offset, count).coerceAtLeast(0)
        }
        override fun close() { stopped = true; queue.offer(ByteArray(0)) }
        fun end() { queue.offer("bye".toByteArray()); queue.offer(ByteArray(0)) }
    }

    private val places = CopyOnWriteArrayList<FarPlace>()
    private val pipes = CopyOnWriteArrayList<Echo>()
    private fun echoes(far: Boolean = false) = PageWay(far) { place ->
        places += place
        Echo().let { pipes += it; PagePipe(it, it::end) }
    }

    private fun PageDoor.client() = Socket("127.0.0.1", port).apply { soTimeout = 8_000 }
    private fun Socket.say(bytes: ByteArray) = getOutputStream().write(bytes)
    private fun Socket.say(words: String) = say(words.toByteArray())
    private fun Socket.hear(count: Int) = getInputStream().readNBytes(count)

    /** How the web view asks for a place: the word that answers it. */
    private fun Socket.asksFor(host: String, port: Int): Int {
        say(byteArrayOf(5, 1, 0))
        assertArrayEquals(byteArrayOf(5, 0), hear(2))
        say(byteArrayOf(5, 1, 0, 3, host.length.toByte()) + host.toByteArray() + byteArrayOf((port shr 8).toByte(), port.toByte()))
        val answer = hear(10)
        assertEquals(10, answer.size)
        return answer[1].toInt()
    }

    @Test fun aPageSaysWhereToByNameOrByAddress() {
        fun wants(vararg bytes: Byte): Pair<FarPlace?, List<Int>> {
            val told = ByteArrayOutputStream()
            val place = runCatching { asked(ByteArrayInputStream(byteArrayOf(5, 1, 0) + bytes), told) }.getOrNull()
            return place to told.toByteArray().map(Byte::toInt)
        }
        fun name(name: String) = byteArrayOf(5, 1, 0, 3, name.length.toByte()) + name.toByteArray() + byteArrayOf(0x0b, 0xb8.toByte())
        assertEquals(FarPlace("localhost", 3000) to listOf(5, 0), wants(*name("localhost")))
        assertEquals(FarPlace("::1", 3000), wants(*name("[::1]")).first)
        assertEquals(FarPlace("10.0.0.7", 80), wants(5, 1, 0, 1, 10, 0, 0, 7, 0, 80).first)
        // Neither to listen there, nor what ends in the middle.
        assertEquals(null to listOf(5, 0, 5, 7, 0, 1, 0, 0, 0, 0, 0, 0), wants(5, 2, 0, 1, 10, 0, 0, 7, 0, 80))
        assertNull(wants(5, 1, 0, 3, 9, 'l'.code.toByte()).first)
        // What another program says that found the port: it gets no word back.
        for (hello in listOf(byteArrayOf(5, 2, 0, 2), byteArrayOf(4, 1, 0, 80), "GET / HTTP/1.1".toByteArray())) {
            val told = ByteArrayOutputStream()
            assertNull(asked(ByteArrayInputStream(hello), told))
            assertEquals(0, told.size())
        }
    }

    @Test fun aPlaceIsANameOrAnAddressAndTheComputersOwnGoByOneName() {
        for (host in listOf("wiki.acme.example", "nas", "10.0.0.7", "fd00::7", "my_host", "x".repeat(253))) assertTrue(host, FarPlace(host, 443).valid)
        for (host in listOf("", "-oProxyCommand=x", "a b", "a;b", "a/b", "é", "[::1]", "a%b", "x".repeat(254))) assertFalse(host, FarPlace(host, 443).valid)
        assertFalse(FarPlace("nas", 0).valid || FarPlace("nas", 65536).valid)
        for (host in listOf("localhost", "LOCALHOST.", "app.localhost", "127.0.0.1", "127.8.8.8", "0.0.0.0", "::"))
            assertEquals(host, FarPlace("localhost", 3000), FarPlace(host, 3000).told)
        assertEquals("::1", FarPlace("::1", 3000).told.host)
        for (host in listOf("localhost.example", "127.0.0.1.example", "128.0.0.1", "wiki")) {
            assertFalse(host, FarPlace(host, 3000).own)
            assertEquals(host, FarPlace(host, 3000).told.host)
        }
    }

    @Test fun whatAPageLoadsGoesOutFromTheComputerBothWaysToTheEnd() = runBlocking {
        PageDoor.forPages(may = { _, _ -> true }) { echoes() }.use { door ->
            door.client().use { one ->
                door.client().use { other ->
                    assertEquals(0, one.asksFor("wiki.acme.example", 8443))
                    assertEquals(0, other.asksFor("localhost", 3000))
                    assertEquals(listOf(FarPlace("wiki.acme.example", 8443), FarPlace("localhost", 3000)), places)
                    one.say("alpha")
                    other.say("beta")
                    // What is still to come once a page asks for no more comes.
                    one.shutdownOutput()
                    assertEquals("alphabye", one.getInputStream().readAllBytes().decodeToString())
                    assertEquals("beta", other.hear(4).decodeToString())
                }
            }
        }
    }

    @Test fun nobodyButTheWebViewComesIn() = runBlocking {
        val knocked = CopyOnWriteArrayList<Pair<Int, Int>>()
        PageDoor.forPages(may = { from, to -> knocked += from to to; false }) { echoes() }.use { door ->
            door.client().use { stranger ->
                val from = stranger.localPort
                stranger.say(byteArrayOf(5, 1, 0))
                assertEquals(-1, runCatching { stranger.getInputStream().read() }.getOrDefault(-1))
                assertEquals(listOf(from to door.port), knocked)
            }
        }
        assertTrue(places.isEmpty())
    }

    @Test fun aPageHearsWhyAPlaceWasNotReached() = runBlocking {
        val older = "moonship bridge through NAME [files | web PORT | servers] --phone ID is how a phone reaches another computer through this one."
        val answers = mapOf(
            LinkException(Failure.NotFound) to (4 to PageTrouble.Why.Unknown), LinkException(Failure.Silent) to (5 to PageTrouble.Why.Silent),
            LinkException(Failure.Denied) to (2 to PageTrouble.Why.Denied), LinkException(Failure.Channel) to (2 to PageTrouble.Why.Closed),
            LinkException(Failure.Unsupported) to (2 to PageTrouble.Why.Older), LinkException(Failure.Offline) to (3 to PageTrouble.Why.Away),
            LinkException(Failure.Refused, "Update Moonship on studio for this.") to (2 to PageTrouble.Why.Older),
            LinkException(Failure.Refused, older) to (2 to PageTrouble.Why.Older),
            LinkException(Failure.Refused, "nas is disconnected on studio.") to (5 to PageTrouble.Why.Said),
        )
        for ((error, answer) in answers) PageDoor.forPages(may = { _, _ -> true }) { PageWay { throw error } }.use { door ->
            door.client().use { assertEquals(answer.first, it.asksFor("wiki.acme.example", 443)) }
            assertEquals(answer.second, door.trouble("Wiki.acme.example.", 443)?.why)
            assertNull(door.trouble("wiki.acme.example", 80))
        }
        // What is no name is not asked for.
        PageDoor.forPages(may = { _, _ -> true }) { echoes() }.use { door -> door.client().use { assertEquals(4, it.asksFor("-oProxyCommand=x", 443)) } }
        assertTrue(places.isEmpty())
        // A command that carries it says only as it ends that it does not.
        val refuses = object : BytePipe {
            override fun read(target: ByteArray, offset: Int, count: Int): Int = throw LinkException(Failure.Refused, "nas is disconnected on studio.")
            override fun write(bytes: ByteArray, offset: Int, count: Int) = Unit
            override fun close() = Unit
        }
        PageDoor.forPages(may = { _, _ -> true }) { PageWay { PagePipe(refuses) {} } }.use { door ->
            door.client().use {
                assertEquals(0, it.asksFor("nas", 443))
                assertEquals(-1, runCatching { it.getInputStream().read() }.getOrDefault(-1))
            }
            assertEquals(PageTrouble(PageTrouble.Why.Said, "nas is disconnected on studio."), door.trouble("nas", 443))
        }
    }

    @Test fun aComputerThatIsAwayIsWaitedForAndAWayThatBrokeIsTakenAnew() = runBlocking {
        val back = CompletableDeferred<Unit>()
        val asked = AtomicInteger()
        val broken = PageWay(active = { false }) { throw LinkException(Failure.Offline) }
        PageDoor.forPages(may = { _, _ -> true }) { back.await(); if (asked.getAndIncrement() == 0) broken else echoes() }.use { door ->
            door.client().use { one ->
                one.say(byteArrayOf(5, 1, 0))
                one.hear(2)
                one.say(byteArrayOf(5, 1, 0, 3, 3) + "nas".toByteArray() + byteArrayOf(0, 80))
                one.soTimeout = 300
                assertThrows(java.net.SocketTimeoutException::class.java) { one.getInputStream().read() }
                one.soTimeout = 8_000
                back.complete(Unit)
                assertEquals(0, one.hear(10)[1].toInt())
                assertEquals(2, asked.get())
            }
        }
    }

    @Test fun oneMoreConnectionTakesThePlaceOfTheOneThatHasBeenQuietLongest() = runBlocking {
        val now = AtomicInteger()
        val most = AtomicInteger()
        val slow = PageWay(far = true) { place ->
            most.accumulateAndGet(now.incrementAndGet(), ::maxOf)
            kotlinx.coroutines.delay(20)
            now.decrementAndGet()
            echoes().open(place)
        }
        PageDoor.forPages(may = { _, _ -> true }) { slow }.use { door ->
            val open = List(24) { door.client() }
            open.map { one -> Thread { assertEquals(0, one.asksFor("nas", 80)) }.apply { start() } }.forEach(Thread::join)
            assertEquals(4, most.get())
            // The first is the only one that says nothing from here on.
            Thread.sleep(300)
            for (one in open.drop(1)) { one.say("x"); one.hear(1) }
            door.client().use { more -> assertEquals(0, more.asksFor("nas", 80)) }
            assertEquals(-1, runCatching { open.first().getInputStream().read() }.getOrDefault(-1))
            for (one in open.drop(1)) { one.say("y"); assertEquals("y", one.hear(1).decodeToString()) }
            open.forEach(Socket::close)
        }
    }

    @Test fun aSignInComesBackToTheComputerByThePortOfTheSameNumberHere() = runBlocking {
        val port = java.net.ServerSocket(0).use { it.localPort }
        val place = FarPlace("localhost", port)
        PageDoor.leadTo(place, { "" }) { echoes() }.use { lead ->
            assertEquals(port, lead.port)
            assertFalse(lead.rests(0))
            val taken = runCatching { PageDoor.leadTo(place, { "" }) { echoes() }.close() }.exceptionOrNull()
            assertEquals(Failure.Conflict, (taken as LinkException).failure)
            for (address in listOf("127.0.0.1", "::1")) Socket(address, port).use { browser ->
                browser.soTimeout = 8_000
                browser.say("GET /callback?code=1")
                browser.shutdownOutput()
                assertEquals("GET /callback?code=1bye", browser.getInputStream().readAllBytes().decodeToString())
            }
            assertEquals(listOf(place, place), places)
            assertTrue(lead.rests(0))
            assertFalse(lead.rests(60_000))
        }
        // The port is free again at once. Where the computer is away then, the browser says so, and another program that asks is told nothing.
        PageDoor.leadTo(place, { "studio <${it.why}>" }) { throw LinkException(Failure.Offline) }.use { lead ->
            fun hears(words: String) = Socket("127.0.0.1", port).use { it.soTimeout = 8_000; it.say(words); it.getInputStream().readAllBytes().decodeToString() }
            val page = hears("GET /callback?code=1 HTTP/1.1\r\n\r\n")
            assertTrue(page, page.startsWith("HTTP/1.1 503 ") && page.endsWith("studio &lt;Away>"))
            assertEquals("", hears("\u0016\u0003\u0001"))
            assertFalse(lead.rests(0))
        }
    }
}
