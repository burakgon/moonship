package com.bgnresearch.moonship

import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.DeviceLine
import com.bgnresearch.moonship.bridge.DevicePictures
import com.bgnresearch.moonship.bridge.DeviceScreen
import com.bgnresearch.moonship.bridge.DeviceWait
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.VideoQuality
import java.io.Closeable
import java.nio.ByteBuffer
import kotlin.math.roundToInt
import org.json.JSONObject

/** How much a device's pictures may weigh. */
internal data class DeviceWatching(val edge: Int, val rate: Int, val bits: Int) {
    companion object {
        /** By the [quality] a person chose. [needed]: how many pixels of this phone its longer side fills. */
        fun of(quality: VideoQuality, needed: Float): DeviceWatching {
            // In steps, so that a turn or a line at the foot begins nothing anew.
            val enough = listOf(960, 1280, 1600, 1920).firstOrNull { it >= needed } ?: 2048
            return when (quality) {
                VideoQuality.Adaptive -> DeviceWatching(enough, 60, 8_000_000)
                VideoQuality.Sharp -> DeviceWatching(2048, 60, 16_000_000)
                VideoQuality.LowData -> DeviceWatching(960, 30, 1_800_000)
            }
        }

        /** For one that is only there to be glanced at, over a chat. */
        fun small(constrained: Boolean) = DeviceWatching(480, if (constrained) 5 else 20, if (constrained) 200_000 else 700_000)
    }
}

/** The pictures of the device in front, from the line to this phone's glass.
 *
 * What comes of one watch is taken in its order: a screen, and the pictures of it, each decoded after the one before. A watch that takes the place of another, for a
 * sharper picture or as the device was turned, does so with its first picture, so that nothing goes dark between them.
 *
 * The line's own thread brings what comes ([takes], [hears]), one thread here decodes it, and all else belongs to the main thread. */
@Stable
internal class DevicePlayback(
    /** Asks for the pictures from their beginning: one of them was lost, and what comes is made of it. */
    private val anew: () -> Unit,
) : Closeable {
    /** The picture in sight, or the one that comes in its place. */
    var glass by mutableStateOf<DeviceGlass?>(null)
        private set
    /** Why nothing comes of it now. */
    var wait by mutableStateOf<DeviceWait?>(null)
        private set
    /** Its picture is in sight, and is how the device looks now. */
    var live by mutableStateOf(false)
        private set
    var framesPerSecond by mutableStateOf<Int?>(null)
        private set
    var device: String? = null
        private set
    /** The screen that the picture in sight is of. */
    val screen get() = glass?.screen

    private var current: Watch? = null
    /** Asked for, and without a picture so far. */
    private var next: Watch? = null
    private var count = 0
    /** Those two, for the thread that reads the line. */
    @Volatile private var heard = emptyList<Watch>()
    /** It is made of the same pictures. */
    @Volatile var film: DeviceFilm? = null
    private var counted = 0
    private var since = 0L

    private val main = Handler(Looper.getMainLooper())
    private val worker = HandlerThread("device-pictures").apply { start() }
    private val hand = Handler(worker.looper)
    private val codecs = DeviceCodecs()

    // The watches

    fun watch(device: String, how: DeviceWatching, line: DeviceLine): Int {
        next?.let(::leaves)
        next = null
        if (this.device != device) {
            forgets()
            this.device = device
        }
        val watch = Watch(++count, line)
        next = watch
        heard = listOfNotNull(current, watch)
        line.say("watch", JSONObject().put("watch", watch.number).put("device", device).put("as", "h264").put("edge", how.edge).put("rate", how.rate).put("bits", how.bits))
        return watch.number
    }

    /** The line is gone. The last picture stays, for as long as that takes. */
    fun lost() {
        listOfNotNull(current, next).forEach(Watch::ends)
        current = null
        next = null
        heard = emptyList()
        live = false
        framesPerSecond = null
    }

    /** Nothing is watched any more. */
    fun stop() {
        next?.let(::leaves)
        next = null
        forgets()
        lost()
    }

    private fun forgets() {
        current?.let(::leaves)
        current = null
        heard = listOfNotNull(next)
        turnsTo(null)
        wait = null
        live = false
        device = null
        framesPerSecond = null
    }

    private fun leaves(watch: Watch) {
        watch.ends()
        watch.line.say("unwatch", JSONObject().put("watch", watch.number))
    }

    /** What was in sight goes once its decoder has ended: that is on the other thread by then. */
    private fun turnsTo(fresh: DeviceGlass?) {
        val before = glass
        glass = fresh
        if (before != null && before !== fresh) hand.post { main.post(before::retires) }
    }

    override fun close() {
        stop()
        worker.quitSafely()
    }

    // What comes

    fun takes(packet: ByteArray, number: Int) {
        heard.firstOrNull { it.number == number }?.let { watch -> hand.post { watch.takes(packet) } }
    }

    fun hears(told: JSONObject) {
        val number = told.optInt("watch")
        heard.firstOrNull { it.number == number }?.let { watch -> hand.post { watch.hears(told) } }
    }

    /** The picture of [glass] is on this phone's screen, and is a new one. */
    fun presented(glass: DeviceGlass) {
        if (glass !== this.glass) return
        val now = SystemClock.elapsedRealtime()
        if (!live) {
            if (wait != null && wait != DeviceWait.Dark || current == null) return
            live = true
            counted = 0
            since = now
        }
        counted++
    }

    /** Once a second: how many there were since. */
    fun measures() {
        val now = SystemClock.elapsedRealtime()
        if (!live || now - since < 500) return
        framesPerSecond = (counted * 1000.0 / (now - since)).roundToInt()
        counted = 0
        since = now
    }

    /** The first picture of a screen is there: from now on this is in sight. The one before stays on the glass until this one is on it. */
    private fun begins(watch: Watch, fresh: DeviceGlass) {
        if (watch === next) {
            current?.let(::leaves)
            current = watch
            next = null
            heard = listOf(watch)
        }
        if (watch === current) turnsTo(fresh)
    }

    private fun waits(watch: Watch, why: DeviceWait?) {
        if (watch !== current && watch !== next) return
        wait = why
        if (why != null && why != DeviceWait.Dark) live = false
    }

    /** What comes of one watch. All of it but [ends] is on the thread that decodes. */
    private inner class Watch(val number: Int, val line: DeviceLine) {
        private var pictures = DevicePictures()
        private var decoder: DeviceDecoder? = null
        private var glass: DeviceGlass? = null
        /** What was said last of its screen, so that it is not said again with each picture. */
        private var why: DeviceWait? = null
        /** A picture of it is here: what was said of another watch holds no more. */
        private var here = false
        /** One before was lost: those that are made of it cannot be read. */
        private var blind = false
        private var faults = 0
        private var fault = 0L
        @Volatile private var over = false

        fun hears(told: JSONObject) {
            if (over) return
            when (told.optString("is")) {
                "screen" -> DeviceScreen.of(told)?.let(::begins)
                "waits" -> waits(DeviceWait.of(told))
                "ended" -> waits(DeviceWait.Fault(told.optString("why").ifEmpty { null }))
            }
        }

        private fun waits(what: DeviceWait?) {
            why = what
            main.post { waits(this, what) }
        }

        private fun begins(screen: DeviceScreen) {
            // One that was off begins anew, with other pictures. One that was only dark is on again, as it was before.
            val anew = why != null && why != DeviceWait.Dark
            if (why == DeviceWait.Dark) waits(null)
            if (screen == glass?.screen && decoder != null && !anew) return
            puts()
            pictures = DevicePictures()
            blind = false
            faults = 0
            val fresh = DeviceGlass(screen, hand) { glass -> if (!over) main.post { begins(this, glass) } }
            glass = fresh
            decoder = decodes(fresh)
        }

        private fun decodes(glass: DeviceGlass): DeviceDecoder {
            var own: DeviceDecoder? = null
            return DeviceDecoder(glass, hand, codecs, { line.saw(number, it) }) { if (own === decoder) breaks(glass) }.also { own = it }
        }

        /** The next whole one begins anew. The later ones are made of what is lost, and nobody can read them before that. */
        private fun breaks(glass: DeviceGlass) {
            decoder?.close()
            // A phone that cannot do it at all is not asked for ever.
            val now = SystemClock.elapsedRealtime()
            faults = if (now - fault > 10_000) 1 else faults + 1
            fault = now
            if (faults > 4) {
                decoder = null
                return waits(DeviceWait.Fault(null))
            }
            decoder = decodes(glass)
            astray()
        }

        private fun astray() {
            if (blind) return
            blind = true
            line.whole(number)
            // Not everything there can make a whole one when it is asked to: an emulator that records itself does not.
            hand.postDelayed({ if (blind && !over) main.post { if (this === current || this === next) anew() } }, WHOLE)
        }

        fun takes(packet: ByteArray) {
            if (over) return
            val decoder = decoder ?: return passes(packet)
            val frame = try { pictures.take(packet) } catch (_: LinkException) {
                passes(packet)
                return astray()
            }
            if (blind && !frame.sync) return line.saw(number, frame.number)
            blind = false
            // The last pictures of a screen that goes off come after that is said.
            if (why != DeviceWait.Dark && (why != null || !here)) waits(null)
            here = true
            film?.adds(number, frame)
            decoder.takes(frame)
        }

        /** It is not shown, and the next ones may come all the same. */
        private fun passes(packet: ByteArray) { if (packet.size >= 8) line.saw(number, ByteBuffer.wrap(packet).long) }

        private fun puts() {
            decoder?.close()
            decoder = null
            val before = glass ?: return
            glass = null
            main.post { if (before !== this@DevicePlayback.glass) before.retires() }
        }

        fun ends() {
            over = true
            hand.post(::puts)
        }
    }

    private companion object {
        /** How long a whole picture is waited for, in milliseconds. */
        const val WHOLE = 1_500L
    }
}
