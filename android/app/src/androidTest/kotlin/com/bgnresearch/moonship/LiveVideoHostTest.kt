package com.bgnresearch.moonship

import android.graphics.Color
import android.graphics.SurfaceTexture
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.ScreenKind
import com.bgnresearch.moonship.bridge.SharingState
import com.bgnresearch.moonship.bridge.VideoQuality
import com.bgnresearch.moonship.bridge.VideoRequest
import com.bgnresearch.moonship.bridge.screenCatalog
import com.bgnresearch.moonship.bridge.videoChannel
import java.util.UUID
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Opt in with tools/video-fixture.sh. All samples come from the Mac
 * TestPattern encoder. No host displays or input devices are accessed. */
@RunWith(AndroidJUnit4::class)
internal class LiveVideoHostTest : EmulatorClient() {
    private fun connect(): Direct {
        assumeTrue(options.getString("video") == "yes")
        loginDirect()
        return ui.runOnUiThread { host.link!!.direct!! }
    }

    @Test fun mediaCodecRendersEveryProfileFromTheMacEncoderOverAuthenticatedQuic() {
        val direct = connect()
        val catalog = runBlocking(Dispatchers.IO) { direct.screenCatalog() }
        assertEquals(ScreenKind.entries, catalog.sources.map { it.kind })
        assertEquals(SharingState.Available, catalog.state)
        assertTrue(catalog.allowsInput)
        val viewer = UUID.randomUUID()
        for ((index, quality) in VideoQuality.entries.withIndex()) {
            val updates = AtomicInteger()
            val texture = ui.runOnUiThread {
                val activity = ui.activity
                val width = activity.window.decorView.width.coerceAtMost(1280)
                TextureView(activity).also { view ->
                    view.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                        override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {}
                        override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}
                        override fun onSurfaceTextureUpdated(texture: SurfaceTexture) { updates.incrementAndGet() }
                        override fun onSurfaceTextureDestroyed(texture: SurfaceTexture) = true
                    }
                    activity.addContentView(view, ViewGroup.LayoutParams(width, width * 9 / 16))
                }
            }
            waitFor("surface ready") { texture.isAvailable }
            val output = ui.runOnUiThread { Surface(texture.surfaceTexture) }
            try {
                runBlocking(Dispatchers.IO) {
                    val request = VideoRequest(catalog.sources.first(), quality, viewer)
                    direct.videoChannel(request.takeUnless { index == 1 }).use { channel ->
                        val stream = channel.start(request)
                        val size = listOf(1600, 2048, 960)[index]
                        assertEquals(size, stream.header.width)
                        assertEquals(size * 9 / 16, stream.header.height)
                        assertTrue(stream.header.idleSignals)
                        LiveDecoder(stream.header, output).use { renderer ->
                            repeat(stream.header.rate + 1) { i ->
                                val frame = stream.next()
                                assertEquals(i + 1L, frame.number)
                                renderer.present(frame)
                                stream.acknowledge(frame)
                            }
                        }
                    }
                }
                waitFor("presented $quality frames") { updates.get() >= 3 }
                val image = ui.runOnUiThread { texture.getBitmap(320, 180)!! }
                try {
                    var light = 0
                    var dark = 0
                    for (y in 0 until image.height) for (x in 0 until image.width) {
                        val pixel = image.getPixel(x, y)
                        if (Color.green(pixel) > 160) light++
                        if (Color.green(pixel) < 70 && Color.blue(pixel) > 10) dark++
                    }
                    assertTrue("bright test pattern", light > 1200)
                    assertTrue("dark background", dark > 32_000)
                } finally { image.recycle() }
                if (index == 0) capture("live-codec")
            } finally {
                output.release()
                ui.runOnUiThread { (texture.parent as ViewGroup).removeView(texture) }
            }
        }
    }
}
