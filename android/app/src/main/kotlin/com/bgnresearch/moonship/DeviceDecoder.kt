package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.SurfaceTexture
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup
import com.bgnresearch.moonship.bridge.AvcFormat
import com.bgnresearch.moonship.bridge.DeviceScreen
import com.bgnresearch.moonship.bridge.VideoFrame
import java.io.Closeable

/** Where the pictures of one screen are put, for as long as that screen is as it is. It is there before any view shows it, and stays with its last picture when a view
 * goes, as each turn of this phone makes it go: a device that stands still sends no other. */
internal class DeviceGlass(val screen: DeviceScreen, hand: Handler, first: (DeviceGlass) -> Unit) {
    val texture = SurfaceTexture(false)
    val surface = Surface(texture)
    /** How many pictures were put on it so far. */
    @Volatile var put = 0
    private var held = 0
    private var over = false

    init {
        // The view that shows it hears of the later ones by itself, and takes this away for that.
        texture.setOnFrameAvailableListener({
            it.setOnFrameAvailableListener(null)
            first(this)
        }, hand)
    }

    /** A view shows it. */
    fun holds() { held++ }

    fun lets() {
        held--
        ends()
    }

    /** Nothing is put on it any more, and nobody is to see it again. */
    fun retires() {
        over = true
        ends()
    }

    private fun ends() {
        if (!over || held > 0) return
        surface.release()
        texture.release()
    }
}

/** A view of a [glass], which has its picture still once the view is gone. With [first] it is out of sight until there is something on it: a device that turns stays as it was
 * for so long. */
@SuppressLint("ViewConstructor")
internal class DeviceGlassView(context: Context, val glass: DeviceGlass, private val playback: DevicePlayback, private var first: ((DeviceGlassView) -> Unit)? = null) :
    TextureView(context), TextureView.SurfaceTextureListener {
    private var seen = -1

    init {
        surfaceTextureListener = this
        setSurfaceTexture(glass.texture)
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        if (first != null) alpha = 0f
        glass.holds()
    }

    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {
        first?.let {
            first = null
            alpha = 1f
            it(this)
        }
        val put = glass.put
        if (put != seen) playback.presented(glass)
        seen = put
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture) = false
    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {}
    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}

    fun leaves() {
        (parent as? ViewGroup)?.removeView(this)
        glass.lets()
    }
}

/** What of this phone reads the pictures, that in its hardware first. One that broke before it gave a single picture is passed over from then on: a phone can have one that says it
 * can and cannot. All of it is on the thread that decodes. */
internal class DeviceCodecs(private val all: List<MediaCodecInfo> = known) {
    private val barren = mutableSetOf<String>()

    fun left(): List<MediaCodecInfo> = all.filter { it.name !in barren }

    /** Whether another one is there in its place. */
    fun passes(name: String?): Boolean {
        if (name != null) barren += name
        return left().isNotEmpty()
    }

    /** Each is tried once more: it may have been the moment, as with too many films open at once. */
    fun forgives() = barren.clear()

    companion object {
        private val known by lazy {
            MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder && MediaFormat.MIMETYPE_VIDEO_AVC in it.supportedTypes }
                .sortedByDescending { Build.VERSION.SDK_INT >= 29 && it.isHardwareAccelerated }
        }
    }
}

/** Puts the pictures of a device onto its glass as they come. None of them waits until another was seen: a picture that is held up holds up the finger that made it.
 * All of it happens on one thread, that of [hand]. */
internal class DeviceDecoder(
    private val glass: DeviceGlass, private val hand: Handler, private val codecs: DeviceCodecs,
    /** A picture is through, whether it was put on the glass or left out: the next ones may come. */
    private val through: (Long) -> Unit,
    /** It broke. What comes from now on needs one that needs none before it. */
    private val broke: () -> Unit,
) : Closeable {
    private var codec: MediaCodec? = null
    private var name: String? = null
    private var setup: AvcFormat? = null
    private val slots = ArrayDeque<Int>()
    private val waiting = ArrayDeque<VideoFrame>()
    /** What is inside: the times by which the codec knows them, and their numbers. */
    private val inside = ArrayDeque<Pair<Long, Long>>()
    /** All that this codec was given, until its first picture is there: another one could begin with it. */
    private val given = ArrayList<VideoFrame>()
    private var gave = false
    private var last = -1L
    private var over = false

    fun takes(frame: VideoFrame) {
        if (over) return
        if (frame.format !== setup) {
            leaves()
            if (!makes(frame.format)) return ends()
        }
        // A codec takes its time to begin, and that is not the line's.
        if (!gave) through(frame.number)
        waiting += frame
        feeds()
    }

    private fun feeds() {
        val codec = codec ?: return
        while (slots.isNotEmpty() && waiting.isNotEmpty()) {
            val (slot, frame) = slots.removeFirst() to waiting.removeFirst()
            if (!gave) {
                // It may take them all, say nothing, and give none.
                if (given.isEmpty()) hand.postDelayed({ if (codec === this.codec && !gave) breaks() }, SILENT)
                given += frame
            }
            // It is only a name for the picture, by which it comes back: two of the same moment are two all the same.
            last = maxOf(last + 1, frame.micros)
            try {
                val room = codec.getInputBuffer(slot) ?: throw IllegalStateException()
                room.clear()
                frame.copyTo(room)
                codec.queueInputBuffer(slot, 0, frame.size, last, if (frame.sync) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
            } catch (_: Exception) {
                return breaks()
            }
            val one = last to frame.number
            inside += one
            // Some codecs keep a picture until the next one comes, which waits here for this one to be seen.
            hand.postDelayed({ if (!over && one in inside) says(one.first) }, KEPT)
        }
        if (given.size > MANY) breaks()
    }

    /** Those up to [time] are through: they come back in their order. */
    private fun says(time: Long) {
        while (inside.isNotEmpty() && inside.first().first <= time) through(inside.removeFirst().second)
    }

    /** One that has given a picture before begins anew with the next whole one. Else the next codec is given what this one was. */
    private fun breaks() {
        val format = setup
        if (gave || format == null) return ends()
        val again = given + waiting
        waiting.clear()
        val passed = codecs.passes(name)
        frees()
        if (!passed || !makes(format)) {
            again.lastOrNull()?.let { through(it.number) }
            return ends()
        }
        waiting += again
        feeds()
    }

    private fun ends() {
        if (!gave) codecs.forgives()
        broke()
    }

    private fun makes(format: AvcFormat): Boolean {
        val mime = MediaFormat.MIMETYPE_VIDEO_AVC
        for (one in codecs.left()) {
            var codec: MediaCodec? = null
            try {
                val spec = MediaFormat.createVideoFormat(mime, format.width, format.height).apply {
                    setByteBuffer("csd-0", format.sequenceBuffer())
                    setByteBuffer("csd-1", format.pictureBuffer())
                    setInteger(MediaFormat.KEY_FRAME_RATE, 60)
                    setInteger(MediaFormat.KEY_PRIORITY, 0)
                    setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, VideoFrame.MAXIMUM)
                    if (Build.VERSION.SDK_INT >= 30 && one.getCapabilitiesForType(mime).isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)) {
                        setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
                    }
                }
                codec = MediaCodec.createByCodecName(one.name)
                codec.setCallback(Calls(), hand)
                codec.configure(spec, glass.surface, null, 0)
                codec.start()
                this.codec = codec
                name = one.name
                setup = format
                return true
            } catch (_: Exception) {
                try { codec?.release() } catch (_: Exception) { }
            }
        }
        return false
    }

    /** What a codec of before still has to say is passed over. */
    private inner class Calls : MediaCodec.Callback() {
        override fun onInputBufferAvailable(codec: MediaCodec, index: Int) {
            if (codec !== this@DeviceDecoder.codec) return
            slots += index
            feeds()
        }

        override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            if (codec !== this@DeviceDecoder.codec) return
            val picture = info.size > 0 && info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0
            try {
                // The time by this phone's own clock: it is shown at once, and nothing is planned ahead.
                if (picture) codec.releaseOutputBuffer(index, System.nanoTime()) else codec.releaseOutputBuffer(index, false)
            } catch (_: Exception) {
                return breaks()
            }
            if (!picture) return
            gave = true
            given.clear()
            glass.put++
            says(info.presentationTimeUs)
        }

        override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) {}
        override fun onError(codec: MediaCodec, error: MediaCodec.CodecException) { if (codec === this@DeviceDecoder.codec) breaks() }
    }

    private fun frees() {
        val old = codec
        codec = null
        name = null
        setup = null
        gave = false
        slots.clear()
        given.clear()
        inside.clear()
        try { old?.stop() } catch (_: Exception) { }
        try { old?.release() } catch (_: Exception) { }
    }

    private fun leaves() {
        // Whoever sends waits to hear of each of them.
        says(Long.MAX_VALUE)
        waiting.forEach { through(it.number) }
        waiting.clear()
        frees()
    }

    override fun close() {
        if (over) return
        leaves()
        over = true
    }

    private companion object {
        const val KEPT = 60L
        /** How long the first picture of a codec is waited for, and how many it is given for that: more than any keeps to itself. */
        const val SILENT = 1_500L
        const val MANY = 24
    }
}
