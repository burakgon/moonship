package com.bgnresearch.moonship

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import java.io.File
import java.util.UUID
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DeviceModelTest {
    private val test = InstrumentationRegistry.getInstrumentation()

    @Test fun encryptAndBindRecordsToTheirOriginalNames() = runBlocking {
        val context = test.targetContext
        val vault = Vault(context)
        val label = "test-" + UUID.randomUUID().toString()
        val source = File(context.noBackupFilesDir, "$label.vault")
        val copy = File(context.noBackupFilesDir, "$label-x.vault")
        val value = "A long test string that must not appear in cleartext Å ➜ 29"
        try {
            assertNull(vault.read(label))
            vault.write(label, value)
            assertTrue(source.isFile)
            assertFalse(source.readText().contains(value))
            assertEquals(value, Vault(context).read(label))
            val original = source.readBytes()
            copy.writeBytes(original)
            assertTrue(runCatching { vault.read("$label-x") }.isFailure)
            original[original.lastIndex] = (original.last().toInt() xor 1).toByte()
            source.writeBytes(original)
            assertTrue(runCatching { vault.read(label) }.isFailure)
        } finally {
            vault.write(label, null)
            vault.write("$label-x", null)
        }
        assertFalse(source.exists())
        assertFalse(copy.exists())
    }

    @Test fun numberedFramesPublishOnlyWhenCompleteAndNeverReuseBrokenData() {
        test.runOnMainSync {
            Snapshot().use { next ->
                assertNull(next.ingest(Reply.Attached(40, 5, 6), null))
                assertNull(next.ingest(Reply.Numbered(70), null))
                assertNull(next.ingest(Reply.Output("abc".encodeToByteArray()), null))
                val live = checkNotNull(next.ingest(Reply.Output("def".encodeToByteArray()), null))
                live.use {
                    assertEquals(70L, it.first)
                    assertTrue(it.text.contains("abcdef"))
                    assertNull(next.ingest(Reply.Output("ghi".encodeToByteArray()), it))
                    assertTrue(it.text.contains("abcdefghi"))
                    next.ingest(Reply.Attached(40, 10, 3), it)
                    assertThrows(LinkException::class.java) {
                        next.ingest(Reply.Output("toolong".encodeToByteArray()), it)
                    }
                    assertEquals(5, it.rows)
                    assertTrue(it.text.contains("abcdefghi"))
                }
            }
        }
    }

    @Test fun allBundledGlyphsAreValidPaths() {
        test.runOnMainSync {
            for (glyph in G.entries) for (path in glyph.paths) {
                assertFalse(androidx.compose.ui.graphics.vector.PathParser().parsePathString(path).toPath().isEmpty)
            }
        }
    }
}
