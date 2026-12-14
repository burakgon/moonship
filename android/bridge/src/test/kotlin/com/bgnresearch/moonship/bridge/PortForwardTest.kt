package com.bgnresearch.moonship.bridge

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PortForwardTest {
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

    private class Echo : BytePipe {
        private val queue = LinkedBlockingQueue<ByteArray>()
        private var current = ByteArrayInputStream(ByteArray(0))
        val sent = ByteArrayOutputStream()
        val stopped = AtomicBoolean()
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            if (stopped.get()) throw IOException()
            sent.write(bytes, offset, count)
            queue.add(bytes.copyOfRange(offset, offset + count))
        }
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            if (current.available() == 0) current = ByteArrayInputStream(queue.take())
            return current.read(target, offset, count).coerceAtLeast(0)
        }
        override fun close() { stopped.set(true); queue.offer(ByteArray(0)) }
        fun halfClose() { queue.offer("done".toByteArray()); queue.offer(ByteArray(0)) }
    }

    private val opened = CopyOnWriteArrayList<Echo>()
    private fun route(account: String = "guest", port: Int = 3000, ipv6: Boolean = false) =
        ForwardRoute(port, ipv6, listOf("ssh", "key", account), null, { true }) {
            val pipe = Echo()
            opened.add(pipe)
            ForwardPipe(pipe, pipe::halfClose)
        }

    private fun PortForward.client() = Socket("127.0.0.1", localPort).apply { soTimeout = 3000 }

    private fun Socket.send(data: String) {
        getOutputStream().write(data.toByteArray())
        getOutputStream().flush()
    }

    private fun Socket.ended() = try { getInputStream().read() == -1 } catch (_: java.net.SocketException) { true }

    @Test fun independentLoopbackClientsDrainAfterHalfCloseAndRejectPortCollisions() = runBlocking {
        PortForward.start(route()).use { link ->
            assertTrue(link.active)
            assertEquals("127.0.0.1", link.localHost)
            link.client().use { first ->
                link.client().use { second ->
                    first.send("alpha")
                    second.send("beta")
                    first.shutdownOutput()
                    assertEquals("alphadone", first.getInputStream().readBytes().decodeToString())
                    second.send("-client")
                    second.shutdownOutput()
                    assertEquals("beta-clientdone", second.getInputStream().readBytes().decodeToString())
                }
            }
            val failure = runCatching { PortForward.start(route(), link.localPort).close() }.exceptionOrNull()
            assertEquals(Failure.Conflict, (failure as LinkException).failure)
            link.pause()
            assertTrue(link.closed)
        }
    }

    @Test fun privateHttpChecksOneHostBeforeOpeningAnyRemoteSocket() = runBlocking {
        PortForward.start(route(), privateHttp = true).use { link ->
            val name = "${link.localHost}:${link.localPort}"
            for (bad in listOf("127.0.0.1:${link.localPort}", "$name.evil", "$name\r\nHost: $name")) {
                link.client().use { client ->
                    client.send("GET / HTTP/1.1\r\nHost: $bad\r\n\r\n")
                    assertTrue(client.ended())
                }
            }
            assertTrue(opened.isEmpty())
            link.client().use { client ->
                val text = "POST /web HTTP/1.1\r\nhOsT: $name\r\nContent-Length: 5\r\n\r\norbit"
                text.chunked(3).forEach { client.send(it) }
                client.shutdownOutput()
                assertEquals(text + "done", client.getInputStream().readBytes().decodeToString())
                assertEquals(text, opened.single().sent.toString("UTF-8"))
            }
        }
    }

    @Test fun suspendedPortIsReservedAndNeverReplaysAWriteOrAcceptsAnAccountChange() = runBlocking {
        PortForward.start(route(), recoverable = true).use { link ->
            val local = link.localPort
            link.client().use { client ->
                client.send("A")
                assertEquals('A'.code, client.getInputStream().read())
                link.pause()
                assertTrue(client.ended())
                assertFalse(link.active)
                link.client().use { assertTrue(it.ended()) }
                assertEquals(1, opened.size)
                assertTrue(opened[0].stopped.get())
                link.resume(route())
                assertEquals(local, link.localPort)
                link.client().use { next ->
                    next.send("B")
                    next.shutdownOutput()
                    assertEquals("Bdone", next.getInputStream().readBytes().decodeToString())
                }
                assertEquals(listOf("A", "B"), opened.map { it.sent.toString("UTF-8") })
            }
            link.pause()
            assertThrows(LinkException::class.java) { link.resume(route("other")) }
            assertTrue(link.closed)
        }
    }

    @Test fun afterLossNeitherAnExpiredNorADifferentEndpointCanResume() = runBlocking {
        PortForward.listen(route(), 0, true, false, 50).use { link ->
            link.pause()
            withTimeout(3_000) { link.awaitClosed() }
            assertTrue(link.closed)
            assertThrows(LinkException::class.java) { link.resume(route()) }
        }
        val first = route()
        PortForward.start(first, recoverable = true).use { link ->
            val second = route()
            assertFalse(link.replace(first, route(port = 8080)))
            assertTrue(link.replace(first, second))
            assertFalse(link.replace(first, route()))
            link.pause()
            assertThrows(LinkException::class.java) { link.resume(route(ipv6 = true)) }
        }
        Unit
    }

    @Test fun connectionFailuresDoNotReplayOrCloseTheListener() = runBlocking {
        val attempts = AtomicInteger()
        val refused = ForwardRoute(3000, false, listOf("ssh", "identity"), null, { true }) {
            attempts.incrementAndGet()
            throw LinkException(Failure.Denied)
        }
        PortForward.start(refused, recoverable = true).use { link ->
            repeat(3) {
                link.client().use { assertTrue(it.ended()) }
                assertEquals(it + 1, attempts.get())
                assertTrue(link.active)
            }
        }
    }
}
