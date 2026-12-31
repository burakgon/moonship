package com.bgnresearch.moonship

import android.graphics.Color
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.test.ext.junit.rules.ActivityScenarioRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.DeviceLine
import com.bgnresearch.moonship.bridge.DeviceWait
import com.bgnresearch.moonship.bridge.DeviceWay
import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import kotlin.math.abs
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The pictures of a device on this phone's glass, by this phone's own decoder: what comes of a screen that is turned, goes off, comes back or loses a picture on its way. The
 * computer is made up, and an encoder of this phone makes its pictures. */
@RunWith(AndroidJUnit4::class)
class DevicePlaybackTest {
    @get:Rule val ui = ActivityScenarioRule(ComponentActivity::class.java)

    /** The far end of a line, which only hears. */
    private class Far : BytePipe {
        val heard = CopyOnWriteArrayList<JSONObject>()
        private val says = LinkedBlockingQueue<ByteArray>().apply { add("MOONDV01".toByteArray()) }
        private var got = ByteArray(0)
        override fun read(target: ByteArray, offset: Int, count: Int): Int = says.take().let { it.copyInto(target, offset); it.size }
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            got += bytes.copyOfRange(offset, offset + count)
            while (got.size >= 5) {
                val size = ByteBuffer.wrap(got).getInt()
                if (got.size < 5 + size) return
                heard += JSONObject(got.decodeToString(5, 5 + size))
                got = got.copyOfRange(5 + size, got.size)
            }
        }
        override fun close() { says += ByteArray(0) }
        fun saw(watch: Int) = heard.filter { it.getString("do") == "ack" && it.getInt("watch") == watch }.map { it.getInt("number") }
        fun asked(what: String) = heard.count { it.getString("do") == what }
    }

    /** Pictures of one colour each, as a computer sends them. */
    private class Encoder(val width: Int, val height: Int) {
        private val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC).apply {
            configure(MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
                setInteger(MediaFormat.KEY_BIT_RATE, 1_000_000)
                setInteger(MediaFormat.KEY_FRAME_RATE, 30)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 100)
                setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            }, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            start()
        }
        private var sets = emptyList<ByteArray>()
        private var count = 0

        /** What stands between the starts of a stream's units. */
        private fun units(bytes: ByteArray): List<ByteArray> {
            val starts = (0..bytes.size - 4).filter { bytes[it].toInt() == 0 && bytes[it + 1].toInt() == 0 && bytes[it + 2].toInt() == 1 }
            return starts.mapIndexed { at, from ->
                val to = starts.getOrNull(at + 1)?.let { if (bytes[it - 1].toInt() == 0) it - 1 else it } ?: bytes.size
                bytes.copyOfRange(from + 3, to)
            }
        }

        /** The next picture, which has the [light] all over; as the picture [number] of a watch. */
        fun picture(number: Long, light: Int): ByteArray {
            val slot = codec.dequeueInputBuffer(5_000_000)
            val image = codec.getInputImage(slot)!!
            for ((at, plane) in image.planes.withIndex()) {
                val (wide, high) = if (at == 0) width to height else width / 2 to height / 2
                for (y in 0 until high) for (x in 0 until wide) plane.buffer.put(y * plane.rowStride + x * plane.pixelStride, (if (at == 0) light else 128).toByte())
            }
            codec.queueInputBuffer(slot, 0, width * height * 3 / 2, count++ * 33_333L, 0)
            val info = MediaCodec.BufferInfo()
            while (true) {
                val out = codec.dequeueOutputBuffer(info, 5_000_000)
                if (out < 0) continue
                val bytes = ByteArray(info.size).also { codec.getOutputBuffer(out)!!.apply { position(info.offset) }.get(it) }
                codec.releaseOutputBuffer(out, false)
                val all = units(bytes)
                all.filter { it[0].toInt() and 31 in 7..8 }.takeIf { it.isNotEmpty() }?.let { sets = it }
                val rest = all.filter { it[0].toInt() and 31 !in 7..8 }
                if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0 || rest.isEmpty()) continue
                val before = if (info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0) sets else emptyList()
                val packet = ByteBuffer.allocate(17 + before.sumOf { it.size + 2 } + rest.sumOf { it.size + 4 }).putLong(number).putLong(number * 33_333).put(before.size.toByte())
                before.forEach { packet.putShort(it.size.toShort()).put(it) }
                rest.forEach { packet.putInt(it.size).put(it) }
                return packet.array()
            }
        }

        fun close() = codec.release()
    }

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val far = Far()
    private val line = runBlocking { DeviceLine.open(DeviceWay { far }, 5_000) }
    private val encoders = mutableListOf<Encoder>()
    private var asked = 0
    private lateinit var playback: DevicePlayback
    private lateinit var stamp: DeviceStamp

    @Before fun begins() = ui.scenario.onActivity {
        playback = DevicePlayback { asked++ }
        stamp = DeviceStamp(it, playback)
        it.setContentView(stamp, ViewGroup.LayoutParams(320, 640))
    }.let { }

    @After fun ends() {
        main { stamp.shows(null); playback.close() }
        encoders.forEach(Encoder::close)
        line.close()
    }

    private fun <T> main(block: () -> T): T {
        var told: Result<T>? = null
        instrumentation.runOnMainSync { told = runCatching(block) }
        return told!!.getOrThrow()
    }

    private fun until(what: String, met: () -> Boolean) {
        val end = System.nanoTime() + 20_000_000_000
        // As the page does with each picture that comes to be shown.
        while (!main { stamp.shows(playback.glass); met() }) {
            check(System.nanoTime() < end) { "never came: $what; heard ${far.heard.takeLast(12)}" }
            Thread.sleep(20)
        }
    }

    private fun encoder(width: Int, height: Int) = Encoder(width, height).also { encoders += it }
    private fun watch() = main { playback.watch("one", DeviceWatching.small(false), line) }
    private fun told(watch: Int, what: String) = playback.hears(JSONObject(what).put("watch", watch))
    private fun screen(watch: Int, of: Encoder) =
        told(watch, """{"is":"screen","width":${of.width},"height":${of.height},"turn":0,"quarter":0,"corners":[0,0,0,0],"points":[160,320]}""")

    /** How light it is in the middle of what is seen. */
    private fun light(): Int {
        fun view(of: View): TextureView? = of as? TextureView ?: (of as? ViewGroup)?.let { group -> (group.childCount - 1 downTo 0).firstNotNullOfOrNull { view(group.getChildAt(it)) } }
        val picture = view(stamp)?.getBitmap(16, 16) ?: return -1
        return Color.green(picture.getPixel(8, 8)).also { picture.recycle() }
    }
    private fun isSeen(light: Int) = until("a picture as light as $light") { abs(light() - light) < 40 }

    /** Six pictures of the watch, from the one with this number on. A phone's own encoder does not say, as that of a computer does, that none of them is for later: then a decoder
     * keeps some to itself until others come. */
    private fun takes(watch: Int, of: Encoder, from: Long, light: Int) {
        for (one in from until from + 6) playback.takes(of.picture(one, light), watch)
    }

    @Test fun theyAreSeenOneAfterTheOtherAndEachIsTold() {
        val (watch, pictures) = watch() to encoder(320, 640)
        screen(watch, pictures)
        takes(watch, pictures, 1, 60)
        until("a live picture") { playback.live }
        isSeen(60)
        takes(watch, pictures, 7, 200)
        isSeen(200)
        // Where the first decoder of a phone gives none, the next one is given them all again, and says so again.
        until("each of them is told") { far.saw(watch).distinct() == (1..12).toList() }
        assertEquals("nothing was lost", 0, far.asked("whole") + asked)
    }

    @Test fun oneThatWasOffBeginsAnewAndCountsFromTheBeginning() {
        val (watch, first) = watch() to encoder(320, 640)
        screen(watch, first)
        takes(watch, first, 1, 60)
        until("a live picture") { playback.live }
        told(watch, """{"is":"waits","why":"stopping"}""")
        until("it is told as shutting down") { playback.wait == DeviceWait.Stopping && !playback.live }
        // The same screen as before, by an encoder that has just begun.
        val second = encoder(320, 640)
        screen(watch, second)
        takes(watch, second, 1, 200)
        until("it is live again") { playback.live && playback.wait == null }
        isSeen(200)
        assertEquals("and nobody had to ask for it", 0, far.asked("whole") + asked)
    }

    @Test fun oneThatIsDarkIsOnAgainWithTheNextWordOfItsScreen() {
        val (watch, pictures) = watch() to encoder(320, 640)
        screen(watch, pictures)
        takes(watch, pictures, 1, 60)
        until("a live picture") { playback.live }
        val glass = main { playback.glass }
        told(watch, """{"is":"waits","why":"dark"}""")
        until("it is told as dark") { playback.wait == DeviceWait.Dark }
        // The last picture of a screen that goes off comes after that is said.
        takes(watch, pictures, 7, 16)
        isSeen(16)
        assertEquals(DeviceWait.Dark, main { playback.wait })
        screen(watch, pictures)
        until("it is on") { playback.wait == null }
        takes(watch, pictures, 13, 200)
        isSeen(200)
        assertSame("nothing had to begin anew", glass, main { playback.glass })
    }

    @Test fun aTurnedOneTakesThePlaceWithItsFirstPicture() {
        val (watch, upright) = watch() to encoder(320, 640)
        screen(watch, upright)
        takes(watch, upright, 1, 60)
        until("a live picture") { playback.live }
        val before = main { playback.glass }
        val turned = encoder(640, 320)
        screen(watch, turned)
        Thread.sleep(200)
        assertSame("the one before stays until then", before, main { playback.glass })
        takes(watch, turned, 7, 200)
        until("the turned one") { playback.screen?.width == 640 }
        isSeen(200)
    }

    @Test fun oneThatWasLostIsAskedForAndTheRestIsNotShown() {
        val (watch, pictures) = watch() to encoder(320, 640)
        screen(watch, pictures)
        takes(watch, pictures, 1, 60)
        until("a live picture") { playback.live }
        pictures.picture(7, 100)
        playback.takes(pictures.picture(8, 200), watch)
        until("a whole one is asked for") { far.asked("whole") == 1 }
        until("the one that is passed over is told as well") { 8 in far.saw(watch) }
        val anew = encoder(320, 640)
        takes(watch, anew, 9, 200)
        isSeen(200)
        assertEquals(0, asked)
    }

    @Test fun oneThatNobodyCanMakeWholeIsWatchedAnew() {
        val (watch, pictures) = watch() to encoder(320, 640)
        screen(watch, pictures)
        takes(watch, pictures, 1, 60)
        until("a live picture") { playback.live }
        pictures.picture(7, 60)
        playback.takes(pictures.picture(8, 60), watch)
        until("it is asked for from the beginning") { asked == 1 }
        val next = watch()
        val anew = encoder(320, 640)
        screen(next, anew)
        assertNotNull("nothing goes dark meanwhile", main { playback.glass })
        takes(next, anew, 1, 200)
        isSeen(200)
        until("the one before is left") { far.heard.any { it.getString("do") == "unwatch" && it.getInt("watch") == watch } }
        assertFalse(main { playback.live } && main { playback.wait } != null)
        assertTrue(main { playback.live })
    }
}
