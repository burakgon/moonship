package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatMedia
import com.bgnresearch.moonship.bridge.ChatMediaPart
import com.bgnresearch.moonship.bridge.ChatRefusal
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** A film or a sound comes to the phone's player a stretch at a time, as that asks for it. */
class ChatMediaRoadTest {
    @get:Rule val folder = TemporaryFolder()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun over() = scope.cancel()

    /** The computer's side: it brings no more than [most] in one answer. */
    private inner class There(val all: ByteArray, val most: Int = Int.MAX_VALUE) {
        @Volatile var stamp = "one"
        @Volatile var refuses: String? = null
        var holds: CompletableDeferred<Unit>? = null
        val asks = AtomicInteger()
        val under = AtomicInteger()
        val highest = AtomicInteger()
        val told = AtomicInteger()
        val file = folder.newFile()
        val road = ChatMediaRoad(ChatMedia("x", 0, "/orbit/a.wav", "a.wav", "audio/wav", false, all.size.toLong(), null, null, null, null), scope, file, { told.incrementAndGet() }) { from, size ->
            asks.incrementAndGet()
            highest.accumulateAndGet(under.incrementAndGet(), ::maxOf)
            try {
                delay(3)
                holds?.await()
                refuses?.let { throw ChatRefusal(it) }
                val to = minOf(all.size.toLong(), from + minOf(size, most)).toInt()
                ChatMediaPart(all.copyOfRange(from.toInt(), to), all.size.toLong(), from, stamp)
            } finally { under.decrementAndGet() }
        }

        /** What a player has that reads from there on, [by] so much. */
        fun read(at: Long, by: Int): ByteArray {
            var out = ByteArray(0)
            val part = ByteArray(by)
            while (true) {
                val got = road.read(at + out.size, part, 0, part.size)
                if (got < 0) return out
                out += part.copyOf(got)
            }
        }
    }

    private fun bytes(size: Int) = ByteArray(size) { (it * 31 + it / 251).toByte() }

    @Test fun thePlayerHasItWholeAndNoMoreThanThreeAreUnderWay() {
        val there = There(bytes(ChatMediaRoad.STRETCH * 5 + 777), most = 100_000)
        assertArrayEquals(there.all, there.read(0, 65_536))
        assertTrue("${there.highest}", there.highest.get() in 2..ChatMediaRoad.AT_ONCE)
        val asked = there.asks.get()
        // Back in it: what came stays here.
        assertArrayEquals(there.all.copyOfRange(ChatMediaRoad.STRETCH + 5, there.all.size), there.read(ChatMediaRoad.STRETCH + 5L, 300_000))
        assertEquals(asked, there.asks.get())
        assertNull(there.road.lost)
        there.road.end()
        assertFalse("nothing of it stays", there.file.exists())
    }

    @Test fun onlyWhatIsPlayedIsAskedFor() {
        val there = There(bytes(ChatMediaRoad.STRETCH * 20))
        val end = there.all.size - 10L
        assertEquals(10, there.road.read(end, ByteArray(100), 0, 100))
        assertEquals(1, there.asks.get())
        there.road.end()
    }

    @Test fun whyNothingCameIsSaidOnce() {
        val there = There(bytes(4_000))
        there.refuses = "The file is no longer there."
        val why = runCatching { there.read(0, 100) }.exceptionOrNull()
        assertTrue(why is IOException && (why.cause as ChatRefusal).words == there.refuses && there.road.lost === why.cause)
        assertEquals(1, there.told.get())
        // It is asked for again as somebody plays it again.
        there.refuses = null
        assertArrayEquals(there.all, there.read(0, 1_000))
        there.road.end()
    }

    @Test fun oneThatWasWrittenAnewBeginsAgain() {
        val there = There(bytes(ChatMediaRoad.STRETCH * 8))
        there.road.read(0, ByteArray(10), 0, 10)
        there.stamp = "two"
        assertTrue(runCatching { there.read(0, 65_536) }.exceptionOrNull() is IOException)
        assertTrue(there.road.another && there.told.get() == 1)
        there.road.end()
    }

    /** A player that is let go waits for nothing any more, which would hold up the phone. */
    @Test fun whoeverWaitsIsLetGoAtItsEnd() {
        val there = There(bytes(4_000)).apply { holds = CompletableDeferred() }
        var why: Throwable? = null
        val player = thread { why = runCatching { there.road.read(0, ByteArray(10), 0, 10) }.exceptionOrNull() }
        while (there.asks.get() == 0) Thread.sleep(1)
        there.road.end()
        player.join(5_000)
        assertFalse(player.isAlive)
        assertTrue(why is IOException)
    }
}
