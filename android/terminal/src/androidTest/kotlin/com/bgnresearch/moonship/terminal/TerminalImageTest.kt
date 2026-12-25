package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.util.Base64
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.ByteArrayOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalImageTest {
    private fun picture(format: Int, w: Int, h: Int, bytes: ByteArray) =
        ("\u001b_Ga=T,i=3,f=" + format + ",s=" + w + ",v=" + h + ",c=2,r=1,q=2;" +
            Base64.encodeToString(bytes, Base64.NO_WRAP) + "\u001b\\").encodeToByteArray()

    @Test fun rawSamplingCopiesOnlyTheChosenPixelsWithAnOddFinalColumnAndRow() = onMain {
        for (stride in 3..4) {
            val raw = ByteArray(5 * 3 * stride) { it.toByte() }
            TerminalScreen(10, 4, initial = picture(stride * 8, 5, 3, raw)).use { screen ->
                val frame = screen.frame
                assertEquals(1, frame.imageCount)
                val serial = frame.images[0]
                assertArrayEquals(raw, screen.image(serial))
                val chosen = intArrayOf(0, 2, 4, 10, 12, 14)
                val expected = ByteArray(chosen.size * stride) { raw[chosen[it / stride] * stride + it % stride] }
                assertArrayEquals(expected, screen.image(serial, 2))
                assertNull(screen.image(serial, 0))
                assertNull(screen.image(serial, 3))
                assertNull(screen.image(serial + 1))
            }
        }
    }

    /** As Claude Code shows its pictures: fit in the middle of a box of cells, each cell its own part, nothing else drawn. */
    @Test fun anImageIsDrawnOnTheCellsPrintedForIt() = onMain {
        val rows = charArrayOf('\u0305', '\u030d')
        val columns = charArrayOf('\u0305', '\u030d', '\u030e', '\u0310')
        fun cells(row: Int, from: Int) = (from until 4).joinToString("") { "\udbfb\udeee" + rows[row] + columns[it] }
        // Red over blue, as wide as high, in a box of four by two cells: 40 by 40 of its 40 by 40 pixels.
        val pixels = ByteArray(2 * 2 * 3) { i -> if (i < 6) (if (i % 3 == 0) -1 else 0) else (if (i % 3 == 2) -1 else 0) }
        val sent = "\u001b_Ga=T,U=1,i=7,f=24,s=2,v=2,c=4,r=2,q=2;" + Base64.encodeToString(pixels, Base64.NO_WRAP) + "\u001b\\"
        // Its second row above, without the first column; its first row two rows below.
        val text = "\u001b[38;5;7m\u001b[1;1H" + cells(1, 1) + "\u001b[4;1H" + cells(0, 0) + "\u001b[m"
        TerminalScreen(8, 5, initial = (sent + text).encodeToByteArray()).use { screen ->
            assertEquals(2, screen.frame.imageCount)
            val shown = Bitmap.createBitmap(80, 100, Bitmap.Config.ARGB_8888)
            val drawer = TerminalImages {}
            drawer.draw(Canvas(shown), screen, screen.frame, 10, 20, behind = true)
            assertEquals(Color.BLUE, shown.getPixel(5, 12))
            assertEquals(Color.BLUE, shown.getPixel(25, 15))
            assertEquals(Color.RED, shown.getPixel(5, 65))
            assertEquals(Color.RED, shown.getPixel(35, 66))
            assertEquals(0, shown.getPixel(35, 12))
            assertEquals(0, shown.getPixel(45, 65))
            assertEquals(0, shown.getPixel(20, 30))
            assertEquals(0, shown.getPixel(20, 90))
            drawer.clear()
        }
    }

    @Test fun repeatedPlacementsShareOneImageAndTwoPagesFitTheBudget() {
        val count = 1024
        val placements = LongArray(count * TerminalFrame.IMAGE)
        for (i in 0 until count) {
            val index = i * TerminalFrame.IMAGE
            placements[index] = 42
            placements[index + 1] = 512
            placements[index + 2] = 512
        }
        assertEquals(1, TerminalImages.sampleFor(placements, count))
        for (i in 0 until count) placements[i * TerminalFrame.IMAGE] = (i % 64).toLong()
        val sample = TerminalImages.sampleFor(placements, count)
        assertTrue(sample >= 4)
        assertTrue(2L * 64 * (512 / sample) * (512 / sample) * 4 <= 24L shl 20)
    }

    @Test fun asynchronousPngCompletionDropsRetiredFrameAndRedrawsOnlyCurrentImage() {
        val ready = CountDownLatch(1)
        val pixels = Bitmap.createBitmap(120, 32, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(pixels)
        lateinit var drawer: TerminalImages
        lateinit var current: TerminalScreen
        var callbacks = 0
        fun png(color: Int): ByteArray {
            val bmp = Bitmap.createBitmap(21, 17, Bitmap.Config.ARGB_8888)
            bmp.eraseColor(color)
            val data = ByteArrayOutputStream()
            assertTrue(bmp.compress(Bitmap.CompressFormat.PNG, 100, data))
            return picture(100, bmp.width, bmp.height, data.toByteArray())
        }
        val first = png(Color.RED)
        val second = png(Color.GREEN)
        onMain {
            drawer = TerminalImages {
                callbacks++
                ready.countDown()
            }
            TerminalScreen(12, 4, initial = first).use { old ->
                assertEquals(1, old.frame.imageCount)
                drawer.draw(canvas, old, old.frame, 10, 20, behind = false)
                drawer.clear()
            }
            current = TerminalScreen(12, 4, initial = second)
            drawer.draw(canvas, current, current.frame, 10, 20, behind = false)
        }
        try {
            assertTrue(ready.await(5, TimeUnit.SECONDS))
            onMain {
                drawer.draw(canvas, current, current.frame, 10, 20, behind = false)
                assertEquals(Color.GREEN, pixels.getPixel(10, 10))
                assertEquals(1, callbacks)
            }
        } finally {
            onMain { drawer.clear(); current.close() }
        }
    }
}
