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
