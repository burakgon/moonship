package com.bgnresearch.moonship

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.media.MediaCodec
import android.media.MediaFormat
import android.media.MediaMuxer
import android.os.SystemClock
import com.bgnresearch.moonship.bridge.AvcFormat
import com.bgnresearch.moonship.bridge.VideoFrame
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext

/** A film of a device's screen, made on this phone of the pictures as they come: none of them is encoded a second time. A film of this kind has one shape, so a device
 * that is turned meanwhile goes on in a part of its own. [name]: of the file, without its ending. */
internal class DeviceFilm(private val context: Context, private val name: String) {
    /** By [SystemClock.elapsedRealtime]. */
    val began = SystemClock.elapsedRealtime()
    private val work = Executors.newSingleThreadExecutor { Thread(it, "device-film") }
    private val parts = mutableListOf<SharedDocument>()
    private var reel: Reel? = null
    private var fault: Exception? = null
    /** The watch whose pictures it is made of now. */
    private var watch = 0
    private val clock = FilmClock()

    fun adds(watch: Int, frame: VideoFrame) {
        val came = System.nanoTime() / 1000
        try { work.execute { takes(watch, frame, came) } } catch (_: RejectedExecutionException) { }
    }

    private fun takes(number: Int, frame: VideoFrame, came: Long) {
        if (fault != null || number < watch) return
        val other = number > watch
        // What takes the place of another begins with a picture that needs none before it.
        if ((other || reel == null) && !frame.sync) return
        watch = number
        val time = clock.time(frame.micros, came, other)
        try {
            if (reel?.fits(frame.format) != true) {
                reel?.ends(time)
                reel = null
                val file = SharedDocument.create(context, name + (if (parts.isEmpty()) "" else " ${parts.size + 1}") + ".mp4")
                parts += file
                reel = Reel(file, frame.format, time)
            }
            reel?.puts(frame, time)
        } catch (error: Exception) {
            fault = error
        }
    }

    /** Its parts, once the last is written to its end; none where nothing came. A screen that stood still at the end is seen for as long as it did. */
    suspend fun ends(): List<SharedDocument> = withContext(work.asCoroutineDispatcher()) {
        try {
            reel?.ends(clock.now(System.nanoTime() / 1000))
        } catch (error: Exception) {
            if (fault == null) fault = error
        }
        reel = null
        val broken = fault
        if (broken != null) {
            parts.forEach(SharedDocument::close)
            throw broken
        }
        parts.toList()
    }.also { work.shutdown() }

    /** Writes the pictures of one shape into a file. */
    private class Reel(file: SharedDocument, private val format: AvcFormat, private val from: Long) {
        private val muxer = MediaMuxer(file.file.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        private val track = muxer.addTrack(MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, format.width, format.height).apply {
            setByteBuffer("csd-0", format.sequenceBuffer())
            setByteBuffer("csd-1", format.pictureBuffer())
        }).also { muxer.start() }
        private val info = MediaCodec.BufferInfo()
        private var room = ByteBuffer.allocateDirect(256 shl 10)

        fun fits(other: AvcFormat) = other === format || other.sequenceBuffer() == format.sequenceBuffer() && other.pictureBuffer() == format.pictureBuffer()

        fun puts(frame: VideoFrame, time: Long) {
            if (room.capacity() < frame.size) room = ByteBuffer.allocateDirect(frame.size * 2)
            room.clear()
            frame.copyTo(room)
            room.flip()
            info.set(0, frame.size, time - from, if (frame.sync) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
            muxer.writeSampleData(track, room, info)
        }

        fun ends(time: Long) {
            // An empty one says how long the last one is seen.
            info.set(0, 0, time - from, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
            muxer.writeSampleData(track, room, info)
            muxer.stop()
            muxer.release()
        }
    }
}

/** When each picture of a film is seen, in millionths of a second: as far apart as they were on the computer, always one after the other, and going on where another
 * watch, whose clock may be another, takes the place of the one before. */
internal class FilmClock {
    private var shift = 0L
    private var last = 0L
    private var came = 0L
    private var begun = false

    /** [micros]: by the computer. [now]: by this phone, as it came here. */
    fun time(micros: Long, now: Long, other: Boolean): Long {
        if (!begun || other) shift = (if (begun) now(now) else 0) - micros
        last = if (begun) maxOf(last + 1, micros + shift) else micros + shift
        begun = true
        came = now
        return last
    }

    /** How far it is by now, where nothing came since. */
    fun now(now: Long) = last + maxOf(1, now - came)
}

/** Offers all parts of a film at once. */
internal fun List<SharedDocument>.presentAll(context: Context) {
    if (size < 2) {
        firstOrNull()?.present(context, share = true)
        return
    }
    val uris = ArrayList(map { it.shared(context) })
    val intent = Intent(Intent.ACTION_SEND_MULTIPLE).setType(first().mime).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    intent.clipData = ClipData.newRawUri(first().name, uris[0]).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
    context.startActivity(Intent.createChooser(intent, null))
}
