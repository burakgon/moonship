package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteRevision
import org.junit.Assert.*
import org.junit.Test

class DocumentDraftTest {
    @Test fun preservesNewlinesBomAndMultibyteScalars() {
        for (text in listOf("hello", "\ufeffx\r\ny\r\n", "a\nb\n", "a\rb", "a\nb\r\n", "🌛 merhaba", "")) {
            val original = text.encodeToByteArray()
            val source = SourceText(original)
            assertArrayEquals(original, source.encode(source.text))
        }
        val dos = SourceText("\ufeffMavi\r\nAy".encodeToByteArray())
        assertEquals("Mavi\nAy", dos.text)
        assertEquals("\ufeffMavi\r\nAy\r\n🌙", dos.encode(dos.text + "\n🌙").decodeToString())
    }

    @Test fun rejectsMalformedUtf8AndNullsEvenOnSave() {
        for (invalid in listOf(byteArrayOf(0), byteArrayOf(1, -1, -2))) {
            assertEquals(Failure.CannotRead, assertThrows(LinkException::class.java) { SourceText(invalid) }.failure)
        }
        val source = SourceText(byteArrayOf())
        for (bad in listOf("\ud800", "a\u0000b")) {
            assertEquals(Failure.CannotRead, assertThrows(LinkException::class.java) { source.encode(bad) }.failure)
        }
    }

    @Test fun encodedLimitIncludesExpansionToWindowsNewlines() {
        val source = SourceText("\r\n".toByteArray())
        assertEquals(RemoteRevision.LIMIT, source.encode("\n".repeat(RemoteRevision.LIMIT / 2)).size)
        assertEquals(Failure.Overflow, assertThrows(LinkException::class.java) {
            source.encode("\n".repeat(RemoteRevision.LIMIT / 2 + 1))
        }.failure)
    }
}
