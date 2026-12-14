package com.bgnresearch.moonship

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Build
import android.os.SystemClock
import android.view.Surface
import com.bgnresearch.moonship.bridge.AvcFormat
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.VideoFrame
import com.bgnresearch.moonship.bridge.VideoHeader
import java.io.Closeable

/** One worker and one surface per capture. The Mac encoder disables B
 * frames, so every access unit can be decoded before granting more credit.
 * The surface handles color conversion. No CPU-side bitmap is required. */
internal class LiveDecoder(private val header: VideoHeader, private val target: Surface) : Closeable {
    private var decoder: MediaCodec? = null
    private var setup: AvcFormat? = null
    private val info = MediaCodec.BufferInfo()
    var hardware: Boolean? = null
        private set

    private fun configure(format: AvcFormat): MediaCodec {
        close()
        val mime = MediaFormat.MIMETYPE_VIDEO_AVC
        val candidates = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
            .filter { !it.isEncoder && mime in it.supportedTypes }
            .sortedByDescending { Build.VERSION.SDK_INT >= 29 && it.isHardwareAccelerated }
        for (component in candidates) {
            var codec: MediaCodec? = null
            try {
                val spec = MediaFormat.createVideoFormat(mime, header.width, header.height).apply {
                    setByteBuffer("csd-0", format.sequenceBuffer())
                    setByteBuffer("csd-1", format.pictureBuffer())
                    setInteger(MediaFormat.KEY_FRAME_RATE, header.rate)
                    setInteger(MediaFormat.KEY_PRIORITY, 0)
                    setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, VideoFrame.MAXIMUM)
                    if (Build.VERSION.SDK_INT >= 30 && component.getCapabilitiesForType(mime)
                            .isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)
                    ) setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
                }
                codec = MediaCodec.createByCodecName(component.name)
                codec.configure(spec, target, null, 0)
                codec.start()
                if (Build.VERSION.SDK_INT >= 29) hardware = component.isHardwareAccelerated
                setup = format
                decoder = codec
                return codec
            } catch (_: Exception) {
                try { codec?.release() } catch (_: Exception) { }
            }
        }
        throw LinkException(Failure.Unsupported)
    }

    private fun checkSize(format: MediaFormat) {
        // Crop metadata is also provided on codecs with padded macroblocks
        // on pre-33 devices, where the named constants are unavailable.
        fun size(dimension: String, start: String, end: String) =
            if (format.containsKey(start) && format.containsKey(end)) format.getInteger(end) - format.getInteger(start) + 1
            else format.getInteger(dimension)
        if (size(MediaFormat.KEY_WIDTH, "crop-left", "crop-right") != header.width ||
            size(MediaFormat.KEY_HEIGHT, "crop-top", "crop-bottom") != header.height
        ) throw LinkException(Failure.Invalid)
    }

    fun present(frame: VideoFrame) {
        if (!target.isValid) throw LinkException(Failure.Ended)
        val codec = decoder?.takeIf { frame.format === setup } ?: configure(frame.format)
        val end = SystemClock.elapsedRealtime() + 2_000
        var slot: Int
        do {
            if (SystemClock.elapsedRealtime() >= end) throw LinkException(Failure.Timeout)
            slot = codec.dequeueInputBuffer(25_000L)
        } while (slot < 0)
        val data = codec.getInputBuffer(slot) ?: throw LinkException(Failure.Unsupported)
        data.clear()
        frame.copyTo(data)
        codec.queueInputBuffer(slot, 0, frame.size, frame.micros, if (frame.sync) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
        while (SystemClock.elapsedRealtime() < end) {
            val index = codec.dequeueOutputBuffer(info, 25_000L)
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) checkSize(codec.outputFormat)
            if (index < 0) continue
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) throw LinkException(Failure.Ended)
            if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0 || info.size == 0) {
                codec.releaseOutputBuffer(index, false)
                continue
            }
            // The sender timestamp uses a different monotonic clock. Use
            // local time to present immediately, without scheduling ahead.
            codec.releaseOutputBuffer(index, System.nanoTime())
            return
        }
        throw LinkException(Failure.Timeout)
    }

    override fun close() {
        val old = decoder
        decoder = null
        setup = null
        try { old?.stop() } catch (_: Exception) { }
        try { old?.release() } catch (_: Exception) { }
    }
}
