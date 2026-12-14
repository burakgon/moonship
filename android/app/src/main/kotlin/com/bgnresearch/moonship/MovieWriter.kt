package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.os.Build
import android.os.SystemClock
import android.view.Surface
import java.io.Closeable
import java.io.File
import java.nio.ByteBuffer

/** H.264-only MP4. Drain before the next swap to bound encoder latency.
 * The output format is authoritative for codec configuration data. */
internal class MovieWriter(private val output: File) : Closeable {
    private val buffer = MediaCodec.BufferInfo()
    private var muxer: MediaMuxer? = null
    private var codec: MediaCodec? = null
    private var input: Surface? = null
    private var renderer: MovieSurface? = null
    private var track = -1
    private var firstTime = -1L
    private var lastTime = -1L
    private var submitted = -1L
    private var done = false
    var samples = 0
        private set
    lateinit var dimensions: Dimensions
        private set

    fun start(size: Dimensions) {
        check(codec == null)
        val fitted = size.fit(1280L * 1280, 1280)
        for (alignment in listOf(2, 16)) {
            val width = maxOf(16, fitted.width / alignment * alignment)
            val height = maxOf(16, fitted.height / alignment * alignment)
            try {
                setup(Dimensions(width, height))
                return
            } catch (failure: Exception) {
                close()
                if (alignment == 16) throw failure
            }
        }
    }

    private fun setup(size: Dimensions) {
        dimensions = size
        val type = MediaFormat.MIMETYPE_VIDEO_AVC
        val format = MediaFormat.createVideoFormat(type, size.width, size.height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_FRAME_RATE, 12)
            setInteger(MediaFormat.KEY_BIT_RATE, 2_400_000)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            if (Build.VERSION.SDK_INT >= 29) setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
        }
        val encoder = MediaCodec.createEncoderByType(type)
        codec = encoder
        encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        val surface = encoder.createInputSurface()
        input = surface
        val window = MovieSurface(size)
        renderer = window
        window.bind(surface)
        encoder.start()
        muxer = MediaMuxer(output.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
    }

    fun append(image: Bitmap, timeUs: Long) {
        check(!done && timeUs in 0L until LIMIT_US)
        val moment = if (submitted < 0) 0 else timeUs
        if (moment <= submitted) return
        drain(false)
        checkNotNull(renderer).frame(image, moment)
        submitted = moment
    }

    fun finish(elapsedUs: Long): Long {
        check(submitted >= 0 && !done)
        checkNotNull(codec).signalEndOfInputStream()
        drain(true)
        check(samples > 0 && lastTime < LIMIT_US)
        // A final empty EOS sample supplies the duration even for a
        // single-frame tap or a long delay before the user pressed Stop.
        val duration = maxOf(lastTime + 16_667L, elapsedUs).coerceAtMost(LIMIT_US)
        buffer.set(0, 0, duration, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
        val active = checkNotNull(muxer)
        active.writeSampleData(track, ByteBuffer.allocateDirect(1), buffer)
        active.stop()
        done = true
        return duration
    }

    private fun drain(finishing: Boolean) {
        val encoder = checkNotNull(codec)
        val media = checkNotNull(muxer)
        val deadline = SystemClock.elapsedRealtime() + 5000
        while (true) {
            check(SystemClock.elapsedRealtime() < deadline)
            val index = encoder.dequeueOutputBuffer(buffer, if (finishing) 15_000L else 0L)
            when {
                index == MediaCodec.INFO_TRY_AGAIN_LATER -> if (!finishing) return
                index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    check(track == -1)
                    track = media.addTrack(encoder.outputFormat)
                    media.start()
                }
                index >= 0 -> {
                    val last = buffer.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0
                    try {
                        if (buffer.size > 0 && buffer.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0) {
                            check(track >= 0)
                            val data = checkNotNull(encoder.getOutputBuffer(index))
                            if (samples == 0) firstTime = buffer.presentationTimeUs
                            buffer.presentationTimeUs -= firstTime
                            check(buffer.presentationTimeUs > lastTime)
                            media.writeSampleData(track, data, buffer)
                            lastTime = buffer.presentationTimeUs
                            samples++
                        }
                    } finally {
                        encoder.releaseOutputBuffer(index, false)
                    }
                    if (last) {
                        check(finishing)
                        return
                    }
                }
            }
        }
    }

    override fun close() {
        // Cleanup can run after a partially configured codec. Continue
        // releasing the remaining native objects if one is already gone.
        fun release(action: () -> Unit) { try { action() } catch (_: IllegalStateException) { } }
        release { renderer?.close() }
        renderer = null
        release { codec?.release() }
        codec = null
        release { input?.release() }
        input = null
        release { muxer?.release() }
        muxer = null
        if (!done) output.delete()
    }

    companion object {
        const val LIMIT_US = 60_000_000L
    }
}
