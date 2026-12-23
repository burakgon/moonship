package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Shell
import java.io.ByteArrayOutputStream
import java.io.InputStream
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class AttachmentTest {
    @Test fun stageBoundsApplyEvenWhenProviderReportsNoSize() {
        val data = ByteArray(98_023) { (it % 231).toByte() }
        val out = ByteArrayOutputStream()
        assertEquals(64L shl 20, ATTACHMENT_LIMIT)
        assertEquals(data.size.toLong(), runBlocking { stageAttachment(data.inputStream(), out, data.size.toLong()) })
        assertArrayEquals(data, out.toByteArray())
        out.reset()
        val error = assertThrows(LinkException::class.java) {
            runBlocking { stageAttachment(data.inputStream(), out, data.size - 1L) }
        }
        assertEquals(Failure.Overflow, error.failure)
        assertTrue(out.size() < data.size)
    }

    @Test fun brokenProviderCannotSpinReadingZeroBytes() {
        val zero = object : InputStream() {
            override fun read() = 0
            override fun read(bytes: ByteArray, off: Int, len: Int) = 0
        }
        val error = assertThrows(LinkException::class.java) {
            runBlocking { stageAttachment(zero, ByteArrayOutputStream()) }
        }
        assertEquals(Failure.CannotRead, error.failure)
    }

    @Test fun aPathStandsInTheMessageAsAShellReadsIt() {
        val path = "/home/review/önder's file $(date) .png"
        val link = FileReference(path)
        val changed = link.addTo("Look at")
        assertEquals("Look at " + Shell.pathForPaste(path) + " ", changed)
        assertTrue(changed.contains("'\\''"))
        assertEquals("Look at\n" + link.quoted + " ", link.addTo("Look at\n"))
        assertThrows(LinkException::class.java) { FileReference("/home/test\nsecond command") }
        assertThrows(LinkException::class.java) { FileReference("/home/file\u202Etxt") }
    }
}
