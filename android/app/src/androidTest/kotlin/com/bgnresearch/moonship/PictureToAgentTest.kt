package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.media.ExifInterface
import androidx.core.content.FileProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** What leaves the phone of a picture no model is shown as it is, told by what it is and not by its name (0.48). */
class PictureToAgentTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext

    /** A bitmap, its upper half red and its lower one blue. */
    private fun bitmap(width: Int, height: Int): ByteArray {
        val row = (width * 3 + 3) / 4 * 4
        val all = ByteBuffer.allocate(54 + row * height).order(ByteOrder.LITTLE_ENDIAN)
        all.put("BM".toByteArray()).putInt(54 + row * height).putInt(0).putInt(54).putInt(40).putInt(width).putInt(height)
        all.putShort(1).putShort(24).putInt(0).putInt(row * height)
        // From the lowest row up, each pixel blue, green, red.
        for (y in 0 until height) for (x in 0 until width) all.put(54 + y * row + x * 3 + if (y < height / 2) 0 else 2, -1)
        return all.array()
    }

    private fun chosen(name: String, bytes: ByteArray): Attachment {
        val document = SharedDocument.create(app, name)
        document.file.writeBytes(bytes)
        val uri = FileProvider.getUriForFile(app, app.packageName + ".exports", document.file)
        return runBlocking { Attachment.read(app, uri, false) }.also { document.close() }
    }

    @Test fun aPictureNoModelIsShownIsMadeAJpegAndAnyOtherFileStaysAsItIs() = runBlocking {
        val made = checkNotNull(chosen("Scan.heic", bitmap(5152, 400)).forAgent())
        assertEquals("Scan.jpg", made.name)
        assertEquals(made.file.length(), made.size)
        val seen = BitmapFactory.decodeFile(made.file.path)
        assertEquals(2000 to 155, seen.width to seen.height)
        assertTrue(Color.red(seen.getPixel(1000, 15)) > 200 && Color.blue(seen.getPixel(1000, 140)) > 200)
        made.close()
        val notes = chosen("notes.bmp", "BM is no picture".toByteArray())
        assertSame(notes, notes.forAgent())
        notes.close()
        // Nothing of it can be read.
        val shut = chosen("shut.tiff", byteArrayOf(73, 73, 42, 0, 8, 0, 0, 0))
        assertNull(shut.forAgent())
        shut.close()
    }

    /** A screenshot stays a PNG, and a photo is upright although what tells how it was held does not go along. */
    @Test fun aPictureThatIsTooLargeGoesAsASmallerOneOfItsKind() = runBlocking {
        val drawn = checkNotNull(bitmap(2400, 1200).let { BitmapFactory.decodeByteArray(it, 0, it.size) })
        fun packed(kind: Bitmap.CompressFormat) = ByteArrayOutputStream().also { drawn.compress(kind, 90, it) }.toByteArray()
        val screen = checkNotNull(chosen("Screen.png", packed(Bitmap.CompressFormat.PNG)).forAgent())
        assertEquals("Screen.png", screen.name)
        assertEquals(screen.file.length(), screen.size)
        val told = BitmapFactory.Options()
        BitmapFactory.decodeFile(screen.file.path, told)
        assertEquals(Triple("image/png", 2000, 1000), Triple(told.outMimeType, told.outWidth, told.outHeight))
        screen.close()
        val held = File(app.cacheDir, "held.jpg")
        held.writeBytes(packed(Bitmap.CompressFormat.JPEG))
        ExifInterface(held.path).apply {
            setAttribute(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_ROTATE_90.toString())
            saveAttributes()
        }
        val photo = checkNotNull(chosen("Photo.jpg", held.readBytes()).forAgent())
        held.delete()
        val seen = BitmapFactory.decodeFile(photo.file.path)
        assertEquals(1000 to 2000, seen.width to seen.height)
        // What was above is at the right.
        assertTrue(Color.red(seen.getPixel(900, 1000)) > 200 && Color.blue(seen.getPixel(100, 1000)) > 200)
        photo.close()
    }
}
