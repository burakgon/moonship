package com.bgnresearch.moonship

import android.content.pm.PackageManager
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

    /** Android lists on its page of the app what the app may ask for. So nothing stands there that it has no use for, nor what a library
     * would bring along. */
    @Test fun theAppMayAskOnlyForWhatItUses() {
        val app = test.targetContext
        val asked = app.packageManager.getPackageInfo(app.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions.orEmpty()
        val used = listOf("INTERNET", "ACCESS_NETWORK_STATE", "ACCESS_LOCAL_NETWORK", "USE_BIOMETRIC", "CAMERA").map { "android.permission.$it" }
        // The app's own, which keeps other apps from what its parts tell each other.
        assertEquals((used + "${app.packageName}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION").sorted(), asked.sorted())
    }

    @Test fun opaqueCoverSurvivesPngAttachmentAndReadOnlyExport() = runBlocking {
        val context = test.targetContext
        val source = android.graphics.Bitmap.createBitmap(125, 100, android.graphics.Bitmap.Config.ARGB_8888)
        source.eraseColor(android.graphics.Color.MAGENTA)
        val marks = Marks()
        marks.begin(MarkTool.Cover, MarkColor.Blue, .805f, .2f)
        marks.move(.1f, .683f)
        assertTrue(marks.finish(interrupted = true))
        val reviewed = marks.snapshot(Dimensions(125, 100), "")
        val cover = reviewed.marks.single().cover(reviewed.size)
        marks.undo()
        val item = Attachment.capture(context) { MarkPainter(source).flatten(reviewed) }
        val shared = item.export(context)
        try {
            assertEquals("image/png", shared.mime)
            val decoded = android.graphics.BitmapFactory.decodeFile(shared.file.path)
            assertEquals(125, decoded.width)
            for (y in 0 until decoded.height) {
                for (x in 0 until decoded.width) {
                    val inside = x in cover.left until cover.right && y in cover.top until cover.bottom
                    val expected = if (inside) android.graphics.Color.BLACK else android.graphics.Color.MAGENTA
                    assertEquals(expected, decoded.getPixel(x, y))
                    assertEquals(expected, item.image!!.getPixel(x, y))
                }
            }
            assertEquals(android.graphics.Color.MAGENTA, source.getPixel(49, 51))
        } finally {
            shared.close()
            item.close()
        }
        assertFalse(shared.file.exists())
    }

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
            assertEquals(listOf(label), Vault(context).names(label))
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

    @Test fun aDraftOfAFileIsFoundAgainForItsComputerAloneAndCannotBeReadInItsRecord() = runBlocking {
        val context = test.targetContext
        fun draft(name: String) = KeptFile(UUID.randomUUID().toString(), FileOwner(UUID.randomUUID().toString(), "alex", "here", emptyList()),
            "/orbit", name, "one\n", "1", crlf = false, "confidential\n", 3, 1)
        val (mine, other) = draft("Mine.txt") to draft("Other.txt")
        val archive = FileArchive(Vault(context))
        val record = File(context.noBackupFilesDir, "file-${mine.owner.computer}-${mine.id}.vault")
        try {
            archive.store(mine, 1)
            archive.store(other, 1)
            for (word in listOf("confidential", "Mine.txt", "alex")) assertFalse(word, record.readText().contains(word))
            assertEquals(listOf(mine), FileArchive(Vault(context)).drafts(mine.owner.computer))
        } finally {
            archive.forget(mine.owner.computer)
        }
        assertFalse(record.exists())
        assertEquals(listOf(other), FileArchive(Vault(context)).drafts(other.owner.computer))
        archive.forget(other.owner.computer)
        assertTrue(FileArchive(Vault(context)).drafts(other.owner.computer).isEmpty())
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

    @Test fun exportsStayPrivateAndReadOnly() {
        val context = test.targetContext
        val authority = context.packageName + ".exports"
        val name = "moonship-" + UUID.randomUUID() + ".txt"
        val body = "Mavi ay 🌙\n".encodeToByteArray()
        val document = SharedDocument.create(context, name)
        document.use {
            it.file.writeBytes(body)
            val uri = androidx.core.content.FileProvider.getUriForFile(context, authority, it.file)
            assertArrayEquals(body, context.contentResolver.openInputStream(uri)!!.use { input -> input.readBytes() })
            assertThrows(java.io.FileNotFoundException::class.java) {
                context.contentResolver.openOutputStream(uri)?.close()
            }
            assertThrows(IllegalArgumentException::class.java) {
                androidx.core.content.FileProvider.getUriForFile(context, authority, File(context.noBackupFilesDir, name))
            }
        }
        assertFalse(document.file.exists())
        SharedDocument.create(context, "../not-a-name").use {
            assertEquals("Moonship.bin", it.name)
            assertTrue(it.file.canonicalPath.startsWith(File(context.cacheDir, "exports").canonicalPath + "/"))
        }
    }

    /** The phone's camera could not write the picture it was asked for, and it was lost. */
    @Test fun onlyAPictureThatIsAskedForIsWritten() {
        val context = test.targetContext
        val shot = SharedDocument.photo(context)
        val uri = androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".exports", shot)
        try {
            context.contentResolver.openOutputStream(uri)!!.use { it.write(byteArrayOf(1, 2, 3)) }
            assertArrayEquals(byteArrayOf(1, 2, 3), shot.readBytes())
        } finally {
            shot.delete()
        }
    }

    @Test fun saveThroughDocumentProvider() = runBlocking {
        org.junit.Assume.assumeTrue(android.os.Build.VERSION.SDK_INT >= 29 &&
            android.os.Build.FINGERPRINT.contains("sdk_gphone"))
        if (android.os.Build.VERSION.SDK_INT < 29) return@runBlocking
        val context = test.targetContext
        val resolver = context.contentResolver
        val name = "moonship-" + UUID.randomUUID() + ".txt"
        val values = android.content.ContentValues().apply {
            put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(android.provider.MediaStore.MediaColumns.MIME_TYPE, "text/plain")
            put(android.provider.MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = checkNotNull(resolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
        try {
            val body = "Merhaba 🌙\n".repeat(20_000).encodeToByteArray()
            SharedDocument.create(context, name).use {
                it.file.writeBytes(body)
                it.export(context, uri)
                assertArrayEquals(body, resolver.openInputStream(uri)!!.use { input -> input.readBytes() })
            }
        } finally {
            resolver.delete(uri, null, null)
        }
        Unit
    }

    @Test fun allBundledGlyphsAreValidPaths() {
        test.runOnMainSync {
            for (glyph in G.entries) for (path in glyph.paths) {
                assertFalse(androidx.compose.ui.graphics.vector.PathParser().parsePathString(path).toPath().isEmpty)
            }
        }
    }
}
