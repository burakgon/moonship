package com.bgnresearch.moonship.bridge

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** An account whose shell prints something at its start (a line in ~/.bashrc) still gets its Bridge over SSH: what
 * comes before the Bridge's first bytes is let go, as the desktop does (`bridge/worker.rs`, `greeting`). */
class GreetingTest {
    @Test fun keeperFailureIsRetryableAndNeverAGreeting() {
        val bytes = "hello MOONKP01".encodeToByteArray() + byteArrayOf(1) + ByteArray(27)
        val error = assertThrows(LinkException::class.java) { Greeting.read(Pieces(bytes, 10, 4)) }
        assertEquals(Failure.Offline, error.failure)
        assertEquals("keeper-mac", error.detail)
    }

    private val greeting = Greeting(ByteArray(16) { 7 }.base64(), ByteArray(12) { 3 }.base64())

    /** Hands out [bytes] in the given pieces, then ends; [taken] says how much was read. */
    private class Pieces(bytes: ByteArray, vararg sizes: Int) : BytePipe {
        private val pieces = ArrayDeque<ByteArray>().apply {
            var at = 0
            for (size in sizes) { add(bytes.copyOfRange(at, at + size)); at += size }
            if (at < bytes.size) add(bytes.copyOfRange(at, bytes.size))
        }
        var taken = 0
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            val piece = pieces.removeFirstOrNull() ?: return -1
            val n = minOf(count, piece.size)
            piece.copyInto(target, offset, 0, n)
            if (n < piece.size) pieces.addFirst(piece.copyOfRange(n, piece.size))
            taken += n
            return n
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) = Unit
        override fun close() = Unit
    }

    @Test fun wordsBeforeTheBridgeAreLetGoInOneReadAndSplitInTheMiddleOfItsFirstBytes() {
        val words = "Welcome aboard, ada\nLast login: today\n".encodeToByteArray()
        val bridge = greeting.encoded()
        val after = "mux".encodeToByteArray()
        // In one read: everything at once, and nothing of what follows the greeting is taken.
        val whole = Pieces(words + bridge + after, words.size + bridge.size + after.size)
        assertEquals(greeting, Greeting.read(whole))
        assertEquals(words.size + bridge.size, whole.taken)
        // Split in the middle of "MOONBR01": the part that may become it is kept.
        val split = Pieces(words + bridge + after, words.size + 4, 3, 29)
        assertEquals(greeting, Greeting.read(split))
        assertEquals(words.size + bridge.size, split.taken)
        // "MOO" that is not the start, then the start.
        assertEquals(greeting, Greeting.read(Pieces("MOO".encodeToByteArray() + bridge)))
        // No words at all, as before.
        assertEquals(greeting, Greeting.read(Pieces(bridge, 36)))
    }

    @Test fun upTo64KiBOfWordsIsLetGoAndMoreIsNoGreeting() {
        val long = ByteArray(60 shl 10) { 'x'.code.toByte() } + greeting.encoded()
        assertEquals(greeting, Greeting.read(Pieces(long, 4096)))
        val words = ByteArray((64 shl 10) + 100) { 'x'.code.toByte() } + greeting.encoded()
        val error = assertThrows(LinkException::class.java) { Greeting.read(Pieces(words, 4096)) }
        assertEquals(Failure.Incompatible, error.failure)
        // A pipe that ends first has ended.
        assertEquals(Failure.Ended, assertThrows(LinkException::class.java) { Greeting.read(Pieces("Welcome".encodeToByteArray())) }.failure)
    }
}
