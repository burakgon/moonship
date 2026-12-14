package com.bgnresearch.moonship.bridge

import java.nio.ByteBuffer
import java.util.concurrent.LinkedBlockingQueue
import kotlin.coroutines.ContinuationInterceptor
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class LiveInputTest {
    private val click = ControlPacket(ControlKind.Click, .2, .4)
    private val move = ControlPacket(ControlKind.Move, .3, .6)
    private val scroll = ControlPacket(ControlKind.Scroll, .3, .6, 6.0, -750.0)
    private val key = ControlPacket(ControlKind.Key, key = ControlKey.Enter)
    private val type = ControlPacket(ControlKind.Type, text = "İstanbul 🌙")
    private fun unpack(data: ByteArray): JSONObject {
        assertEquals(data.size - 4, ByteBuffer.wrap(data).int)
        assertTrue(data.size <= 4100)
        return JSONObject(data.decodeToString(4))
    }

    @Test fun packetsMatchTheControlWireWithoutStoringTextInLabels() {
        for (packet in listOf(click, move, scroll, key, type, ControlPacket(ControlKind.DoubleClick),
            ControlPacket(ControlKind.AlternateClick), ControlPacket(ControlKind.Drag, .3, .9, .1, .4))
        ) {
            val data = unpack(packet.encode())
            assertEquals(packet.kind.value, data.getString("kind"))
            assertEquals(packet.x, data.getDouble("x"), 0.0)
            assertEquals(packet.y, data.getDouble("y"), 0.0)
            assertEquals(packet.dx, data.getDouble("dx"), 0.0)
            assertEquals(packet.dy, data.getDouble("dy"), 0.0)
            assertEquals(packet === key, data.has("key"))
            assertEquals(if (packet === type) "İstanbul 🌙" else "", data.getString("text"))
            assertFalse(packet.toString().contains("İstanbul"))
        }
        for (value in ControlKey.entries) {
            val command = ControlPacket(ControlKind.Key, key = value)
            assertEquals(value.value, unpack(command.encode()).getString("key"))
        }
    }

    @Test fun outOfRangeCoordinatesAndInvalidUnicodeNeverReachTheTransport() {
        for (bad in listOf(
            ControlPacket(ControlKind.Key), ControlPacket(ControlKind.Move, Double.NaN),
            ControlPacket(ControlKind.Click, 1.01), ControlPacket(ControlKind.Drag, dx = -0.1),
            ControlPacket(ControlKind.Scroll, dy = 1201.0), ControlPacket(ControlKind.Move, dy = Double.POSITIVE_INFINITY),
            ControlPacket(ControlKind.Type), ControlPacket(ControlKind.Type, text = "a\u0000b"),
            ControlPacket(ControlKind.Type, text = "🌙".repeat(257)), ControlPacket(ControlKind.Type, text = "\uD8FF"),
            ControlPacket(ControlKind.Click, text = "unrelated"), ControlPacket(ControlKind.Move, key = ControlKey.Enter),
        )) {
            assertFalse(bad.valid)
            assertThrows(LinkException::class.java) { bad.encode() }
        }
        assertTrue(ControlPacket(ControlKind.Type, text = "🌙".repeat(256)).valid)
        assertTrue(ControlPacket(ControlKind.Scroll, dx = -1200.0, dy = 1200.0).valid)
    }

    @Test fun latestMotionRespectsAgeAndACompletedGestureSupersedesIt() {
        val ledger = ControlWindow()
        repeat(8) { assertSame(move, ledger.admit(move, it.toLong())) }
        assertNull(ledger.admit(scroll, 10))
        assertNull(ledger.admit(scroll, 80))
        assertNull(ledger.release(85))
        assertEquals(88L, ledger.acknowledge(88))
        val merged = ledger.release(88)!!
        assertEquals(12.0, merged.dx, 0.0)
        assertEquals(-1200.0, merged.dy, 0.0)
        assertNull(ledger.release(89))
        ledger.admit(move, 90)
        assertNull(ledger.admit(scroll, 91))
        ledger.acknowledge(206)
        assertNull(ledger.release(206))
        ledger.admit(move, 207)
        assertNull(ledger.admit(scroll, 208))
        assertSame(click, ledger.admit(click, 209))
        repeat(2) { ledger.acknowledge(211) }
        assertNull(ledger.release(211))
        ledger.clear()
        assertFalse(ledger.awaiting)
    }

    @Test fun boundedQueueUsesTheOldestOutstandingCommandAndRejectsLateReceipts() {
        val pending = ControlWindow()
        repeat(32) { assertSame(key, pending.admit(key, it * 50L)) }
        assertEquals(1L, pending.remaining(1_999))
        assertThrows(LinkException::class.java) { pending.admit(click, 1_999) }
        assertEquals(1_999L, pending.acknowledge(1_999))
        assertEquals(50L, pending.remaining(2_000))
        val late = assertThrows(LinkException::class.java) { pending.acknowledge(2_050) }
        assertEquals(Failure.Timeout, late.failure)
        assertTrue(pending.awaiting)
        pending.clear()
        assertNull(pending.remaining(9_000))
        assertThrows(LinkException::class.java) { pending.acknowledge(9_000) }
    }

    private class Pipe : BytePipe {
        val frames = LinkedBlockingQueue<ByteArray>()
        val answers = LinkedBlockingQueue<Int>()
        var closed = false
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            val response = answers.take()
            if (response < 0) return 0
            target[offset] = response.toByte()
            return 1
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            frames.add(bytes.copyOfRange(offset, offset + count))
        }
        override fun close() { closed = true; answers.add(-1) }
    }

    private suspend fun until(test: () -> Boolean) {
        withTimeout(3_500) { while (!test()) delay(5) }
    }

    @Test fun unansweredInputStopsAndNeedsACompletelyNewChannel() = runBlocking {
        val dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher
        val pipe = Pipe()
        val control = LiveInput(pipe, { true }, dispatcher)
        val warnings = mutableListOf<Boolean>()
        control.onStopped = { warnings.add(it) }
        assertFalse(control.send(click))
        control.start()
        assertTrue(control.send(click))
        until { pipe.frames.size == 1 }
        assertTrue(control.awaiting)
        until { pipe.closed }
        assertEquals(listOf(true), warnings)
        assertFalse(control.send(key))
        assertFalse(control.active)
        val newPipe = Pipe()
        val fresh = LiveInput(newPipe, { true }, dispatcher)
        fresh.start()
        try {
            assertTrue(fresh.send(type))
            until { newPipe.frames.size == 1 }
            pipe.answers.add(1)
            assertTrue(fresh.awaiting)
            newPipe.answers.add(1)
            until { !fresh.awaiting }
            assertEquals("type", unpack(newPipe.frames.single()).getString("kind"))
            assertEquals("click", unpack(pipe.frames.single()).getString("kind"))
        } finally { fresh.close() }
    }

    @Test fun strayRejectedAndUnconfirmedPacketsFailClosed() = runBlocking {
        for ((send, reply) in listOf(false to 1, true to 0, true to -1)) {
            val pipe = Pipe()
            val control = LiveInput(pipe, { true }, coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
            var uncertain: Boolean? = null
            control.onStopped = { uncertain = it }
            control.start()
            if (send) assertTrue(control.send(click))
            pipe.answers.add(reply)
            until { uncertain != null }
            assertEquals(send, uncertain)
            assertTrue(pipe.closed)
            assertFalse(control.send(key))
        }
    }
}
