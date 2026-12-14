package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.LinkedBlockingQueue
import kotlin.coroutines.ContinuationInterceptor

class ProtocolTest {
    private val greeting = Greeting(ByteArray(16) { 7 }.base64(), ByteArray(12) { 3 }.base64())

    @Test fun acceptTrailingConversationAndPendingQuestionsWhileAnAgentWorks() {
        fun facts(vararg tail: Int) = (Reply.decode(Writer().apply {
            tag(14, 7)
            string("work"); string("codex"); flag(false); int(0)
            string("working"); string(""); string("Codex"); string("busy"); long(9)
            flag(false); string("/project"); string("Test")
            tail.forEach(::int)
        }.data()) as Reply.Info).facts
        assertFalse(facts().needsAttention)
        assertFalse(facts(1).needsAttention)
        assertTrue(facts(1).conversation)
        assertTrue(facts(0, 3, 42, 0).needsAttention)
        assertEquals(3, facts(0, 3, 42, 0).openAsyncQuestions)
        assertThrows(LinkException::class.java) { facts(0, 3) }
        assertThrows(LinkException::class.java) { facts(0, 3, 0, 0) }
        assertThrows(LinkException::class.java) { facts(0, 129, 1, 0) }
        assertEquals(0, facts(1).questionRevision)
        assertEquals(0x2_0000_0003L, facts(1, 5, 3, 2, 9).questionRevision)
        assertEquals("working", facts(0, 3, 42, 0).status)
    }

    @Test fun askAndStartTabsUseTheSameQuestionPayloadButDistinctCommands() {
        assertArrayEquals(byteArrayOf(5, 0, 0, 0, 40, 14, 0, 0, 0), Request.overview().frame)
        val helper = Request.ask(7, "codex", "model", false, "question", "receipt").frame
        for ((tab, start, code) in listOf(
            Triple(false, false, 1), Triple(false, true, 6), Triple(true, false, 15), Triple(true, true, 17),
        )) {
            val request = Request.ask(7, "codex", "model", false, "question", "receipt", tab, start)
            assertArrayEquals(helper.copyOf().apply { this[5] = code.toByte() }, request.frame)
        }
    }

    @Test fun humanReplyAndReminderCarryExactUserIdentityAndRevision() {
        val normal = Request.reply(12, "id", "reply", "key").frame
        assertEquals(7, normal[5].toInt())
        assertArrayEquals(normal.copyOf().apply { this[5] = 18 }, Request.reply(12, "id", "reply", "key", true).frame)
        assertArrayEquals(
            byteArrayOf(13, 0, 0, 0, 49, 8, 0, 0, 0, -1, -1, -1, -1, 1, 0, 0, 0),
            Request.dismissQuestions(8, 0x1ffffffffL).frame,
        )
    }

    @Test fun reassembleOuterPacketsAndCoreFramesAcrossEveryBoundary() {
        val payload = ByteArray(190_000) { (it % 251).toByte() }
        val request = Request.write(17, payload)
        val bytes = Packet.request(request, 8)
        for (step in listOf(1, 13, 257, 32767, 131072)) {
            val queue = ByteQueue()
            val core = ByteQueue()
            var opening = 0
            var offset = 0
            while (offset < bytes.size) {
                val end = minOf(offset + step, bytes.size)
                queue.append(bytes.copyOfRange(offset, end))
                offset = end
                while (true) {
                    val packet = queue.packet() ?: break
                    assertEquals(8, packet.id)
                    when (packet.kind) {
                        1 -> opening++
                        2 -> {
                            assertTrue(packet.body.size in 1..32768)
                            core.append(packet.body)
                        }
                        else -> fail()
                    }
                }
            }
            assertEquals(1, opening)
            val decoded = Reader(core.frame()!!)
            assertEquals(4, decoded.byte())
            assertEquals(17, decoded.int())
            assertArrayEquals(payload, decoded.blob())
            decoded.finish()
            assertEquals(0, queue.available)
            assertEquals(0, core.available)
        }
    }

    @Test fun rejectOverlargeLengthsBeforeReadingThePayload() {
        for (n in listOf(-1, 32769, Int.MAX_VALUE)) {
            val q = ByteQueue()
            q.append(Writer().apply { tag(2, 1, n) }.data())
            assertThrows(LinkException::class.java) { q.packet() }
        }
        for (n in listOf(-1, 0, 64 * MIB + 1, Int.MAX_VALUE)) {
            val q = ByteQueue()
            q.append(Writer().apply { int(n) }.data())
            assertThrows(LinkException::class.java) { q.frame() }
        }
    }

    @Test fun readNestedLayoutAndHelpersOnceInSidebarOrder() {
        val frame = Writer().apply {
            tag(13, 4)
            int(1); int(2)
            int(0); int(3); long(3)
            int(0); int(1); long(2)
            int(0); int(2)
            int(0); int(4)
            int(0); int(5)
            int(1); int(3) // pins
            int(1); int(4) // unseen
            int(2); int(4); int(1); int(5); int(4)
            int(4) // focused id + 1
        }.data()
        val layout = (Reply.decode(frame) as Reply.Layout).sidebar
        assertEquals(listOf(3, 1, 4, 5, 2), layout.ordered)
        assertEquals(listOf(4, 5), layout.helpers(1))
        assertEquals(3, layout.focus)
        assertEquals(0, layout.inboxRevision)
        val tail = Writer().apply { long(0x700000002L); int(8) }.data()
        assertEquals(layout.copy(inboxRevision = 0x700000002L), (Reply.decode(frame + tail) as Reply.Layout).sidebar)
        assertEquals(2, layout.rows.size)
        assertEquals(listOf(3L, 2L), (layout.rows.first() as Pane.Split).weights)
        assertEquals(setOf(4), layout.unseen)
        assertEquals(setOf(3), layout.pins)
    }

    @Test fun rejectInvalidGridsRangesAndDuplicateDestinations() {
        for (body in listOf(
            Writer().apply { tag(8, 0); long(1) },
            Writer().apply { tag(8, (70 shl 16) + 10); long(-1) },
            Writer().apply { tag(11); long(10); long(11); long(14); int(0) },
            Writer().apply { tag(13, 2, 0, 4, 0, 4, 0, 0, 0, 0) },
            Writer().apply { tag(13, 2, 0, 4, 0, 5, 0, 0, 1, 4, 5, 0) },
            Writer().apply { tag(18, 3); raw(byteArrayOf(0xff.toByte(), 0, 0)) },
        )) assertThrows(LinkException::class.java) { Reply.decode(body.data()) }
    }

    @Test fun wheelPressureLeavesAllKeyboardSlotsAndNoReplayBuffer() {
        val receipts = Receipts()
        repeat(32) {
            assertTrue(receipts.canWrite(5, true))
            receipts.add(1, 5, true, it.toLong())
        }
        assertFalse(receipts.canWrite(1, true))
        assertFalse(receipts.awaitingKey)
        repeat(64) {
            assertTrue(receipts.canWrite(1, false))
            receipts.add(2 + it % 2, 1, false, 200L + it)
        }
        assertFalse(receipts.canWrite(1, false))
        assertTrue(receipts.awaitingKey)
        repeat(32) { assertTrue(receipts.acknowledge()) }
        assertEquals(263L, receipts.lastKeyAt)
        assertEquals(setOf(2, 3), receipts.clear())
        assertTrue(receipts.clear().isEmpty())
        assertFalse(receipts.acknowledge())
        assertFalse(receipts.canWrite(2 * MIB + 1, false))
    }

    private class Scripted(greeting: Greeting) : BytePipe {
        private val incoming = LinkedBlockingQueue<ByteArray>().apply { add(greeting.encoded()) }
        val outgoing = LinkedBlockingQueue<ByteArray>()
        var closed = false
        fun feed(bytes: ByteArray) { incoming.add(bytes) }
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            val bytes = incoming.take()
            check(bytes.size <= count)
            bytes.copyInto(target, offset)
            return bytes.size
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            outgoing.add(bytes.copyOfRange(offset, offset + count))
        }
        override fun close() {
            closed = true
            incoming.offer(byteArrayOf())
        }
    }

    @Test fun replacementKeeperStopsBeforeAnySubscriptionOrInput() = runBlocking {
        val pipe = Scripted(greeting)
        val error = runCatching { Bridge.prepare(pipe, greeting.installation, "different") }.exceptionOrNull()
        assertEquals(Failure.Keeper, (error as LinkException).failure)
        assertTrue(pipe.closed)
        assertTrue(pipe.outgoing.isEmpty())
    }

    @Test fun unconfirmedInputIsScopedToOnlyItsOriginalPane() = runBlocking {
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        var missing = setOf<Int>()
        bridge.onLostInput = { missing = it }
        bridge.start()
        assertTrue(bridge.write(5, "x".toByteArray()))
        assertTrue(bridge.write(8, "wheel".toByteArray(), wheel = true))
        assertTrue(bridge.write(9, "y".toByteArray()))
        pipe.feed(Packet.make(2, 1, Writer().apply { tag(3) }.frame()))
        pipe.feed(Packet.make(9, 0))
        withTimeout(2_000) { while (bridge.active) kotlinx.coroutines.delay(1) }
        assertEquals(setOf(9), missing)
        assertFalse(bridge.write(5, "x".toByteArray()))
        assertTrue(pipe.closed)
    }

    @Test fun resumeOpeningContainsOnlyReadOnlySubscriptions() {
        val proof = Bridge.resumeProof(greeting, 12)
        assertEquals(greeting, Greeting.parse(proof.copyOf(36)))
        val q = ByteQueue()
        q.append(proof.copyOfRange(36, proof.size))
        for ((index, request) in listOf(Request.sidebar(), Request.attach(12)).withIndex()) {
            val open = q.packet()!!
            val frame = q.packet()!!
            assertEquals(index + 1, open.id)
            assertEquals(1, open.kind)
            assertEquals(open.id, frame.id)
            assertEquals(2, frame.kind)
            assertArrayEquals(request.frame, frame.body)
        }
        assertEquals(0, q.available)
    }
}
