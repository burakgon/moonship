package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import androidx.core.graphics.createBitmap
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MovieWriterTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun encodeAndDecodeStableSilentTrackThroughResize() {
        val file = File.createTempFile("recording", ".mp4", context.cacheDir)
        try {
            val portrait = createBitmap(360, 640)
            portrait.eraseColor(Color.RED)
            val paint = android.graphics.Paint().apply { color = Color.BLUE }
            Canvas(portrait).drawRect(0f, 320f, 360f, 640f, paint)
            val landscape = createBitmap(640, 360)
            landscape.eraseColor(Color.GREEN)
            MovieWriter(file).use { writer ->
                writer.start(Dimensions(360, 640))
                repeat(40) { i -> writer.append(if (i < 18) portrait else landscape, i * 83_333L) }
                assertEquals(3_500_000L, writer.finish(3_500_000L))
                assertTrue(writer.samples > 30)
            }
            val reader = MediaExtractor()
            try {
                reader.setDataSource(file.path)
                assertEquals(1, reader.trackCount)
                val format = reader.getTrackFormat(0)
                assertEquals(MediaFormat.MIMETYPE_VIDEO_AVC, format.getString(MediaFormat.KEY_MIME))
                assertEquals(360, format.getInteger(MediaFormat.KEY_WIDTH))
                assertEquals(640, format.getInteger(MediaFormat.KEY_HEIGHT))
                assertEquals(3_500_000.0, format.getLong(MediaFormat.KEY_DURATION).toDouble(), 30_000.0)
                reader.selectTrack(0)
                var last = -1L
                do {
                    assertTrue(reader.sampleTime > last)
                    last = reader.sampleTime
                } while (reader.advance())
                assertTrue(last in 3_100_000L..3_500_000L)
            } finally {
                reader.release()
            }
            val frames = MediaMetadataRetriever()
            try {
                frames.setDataSource(file.path)
                fun frame(at: Long): Bitmap =
                    checkNotNull(frames.getFrameAtTime(at, MediaMetadataRetriever.OPTION_CLOSEST))
                val early = frame(200_000)
                assertTrue(Color.red(early.getPixel(180, 50)) > 190)
                assertTrue(Color.blue(early.getPixel(180, 550)) > 190)
                val late = frame(2_800_000)
                assertTrue(Color.red(late.getPixel(180, 50)) < 50)
                assertTrue(Color.green(late.getPixel(180, 310)) > 190)
                assertTrue(Color.blue(late.getPixel(180, 550)) < 50)
            } finally {
                frames.release()
            }
        } finally {
            file.delete()
        }
    }

    @Test fun interruptedRecordingLeavesNoPartialClip() {
        val file = File.createTempFile("recording", ".mp4", context.cacheDir)
        MovieWriter(file).use { writer ->
            writer.start(Dimensions(240, 160))
            writer.append(createBitmap(240, 160), 0)
        }
        assertFalse(file.exists())
    }
}
