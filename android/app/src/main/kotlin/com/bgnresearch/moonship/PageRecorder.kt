package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.SystemClock
import androidx.compose.runtime.*
import androidx.core.graphics.createBitmap
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors
import kotlinx.coroutines.*
import kotlin.math.ceil

/** The source is selected by the user. Each sample is taken on Main only
 * after the preceding image was consumed on the encoder thread. */
internal interface MovieSource {
    val active: Boolean
    fun next(buffer: Bitmap?): Bitmap?
    fun recycle(buffer: Bitmap?) {}
}

internal class WebFrames(val tab: WebTab) : MovieSource {
    private val web = tab.view
    private val started = tab.revision
    private val address = tab.address
    val valid get() = active && tab.revision == started && tab.address == address && tab.loadedPage
    override val active get() = !tab.browser.privateSession && tab.browser.selected === tab &&
        tab.view === web && web != null && tab.ready && !tab.browser.host.background

    override fun next(buffer: Bitmap?): Bitmap? {
        if (!active || web == null || !web.isShown || !web.isAttachedToWindow || web.width < 2 || web.height < 2) return null
        val size = Dimensions(web.width, web.height).fit(1280L * 1280, 1280)
        val reusable = buffer?.takeIf { it.width == size.width && it.height == size.height }
        if (reusable == null) buffer?.recycle()
        return web.drawViewport(reusable ?: createBitmap(size.width, size.height))
    }

    override fun recycle(buffer: Bitmap?) { buffer?.recycle() }
}

internal class PageClip(
    val file: File,
    val size: Dimensions,
    val durationUs: Long,
    val samples: Int,
    val destination: PreviewTarget,
) : Closeable {
    override fun close() { file.delete() }

    companion object {
        private val session = UUID.randomUUID().toString()
        private fun base(context: Context) = File(context.cacheDir, "recordings")
        fun prune(context: Context) {
            base(context).listFiles()?.filter { it.name != session }?.forEach { it.deleteRecursively() }
        }
        suspend fun fromDesktop(data: ByteArray, destination: PreviewTarget): PageClip {
            val file = create(destination.host.app)
            try {
                return withContext(Dispatchers.IO) {
                    if (data.size !in 1..(32 shl 20)) throw LinkException(Failure.Overflow)
                    file.writeBytes(data)
                    val reader = MediaExtractor()
                    try {
                        reader.setDataSource(file.path)
                        if (reader.trackCount != 1) throw LinkException(Failure.Invalid)
                        val track = reader.getTrackFormat(0)
                        val mime = track.getString(MediaFormat.KEY_MIME)
                        val width = track.getInteger(MediaFormat.KEY_WIDTH)
                        val height = track.getInteger(MediaFormat.KEY_HEIGHT)
                        val duration = track.getLong(MediaFormat.KEY_DURATION)
                        if (mime?.startsWith("video/") != true || width !in 1..8192 || height !in 1..8192 ||
                            duration !in 1L..65_000_000L
                        ) throw LinkException(Failure.Invalid)
                        PageClip(file, Dimensions(width, height), duration, 0, destination)
                    } finally {
                        reader.release()
                    }
                }
            } catch (failure: Throwable) {
                file.delete()
                throw failure
            }
        }

        fun create(context: Context): File {
            val directory = File(base(context), session)
            if (!directory.isDirectory && !directory.mkdirs()) throw LinkException(Failure.CannotWrite)
            return File.createTempFile("page-", ".mp4", directory)
        }
    }
}

internal class PageRecorder(private val scope: CoroutineScope) {
    private var job: Job? = null
    var started by mutableStateOf(false)
        private set
    var finishing by mutableStateOf(false)
        private set
    var seconds by mutableIntStateOf(0)
        private set
    var frames by mutableIntStateOf(0)
        private set
    var failed by mutableStateOf(false)
        private set
    val busy get() = started || finishing

    fun start(source: MovieSource, target: PreviewTarget, ready: (PageClip) -> Unit) {
        if (busy || !source.active) return
        started = true
        seconds = 0
        frames = 0
        failed = false
        job = scope.launch {
            var file: File? = null
            var retained = false
            try {
                file = PageClip.create(target.host.app)
                val encoder = Executors.newSingleThreadExecutor { task -> Thread(task, "Page movie") }
                    .asCoroutineDispatcher()
                val clip = encoder.use {
                    withContext(encoder) { encode(file, source, target) }
                }
                currentCoroutineContext().ensureActive()
                if (clip.file.length() !in 1L..ATTACHMENT_LIMIT) throw LinkException(Failure.Overflow)
                ready(clip)
                retained = true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                failed = true
            } catch (_: OutOfMemoryError) {
                failed = true
            } finally {
                if (!retained) file?.delete()
                finishing = false
                started = false
                job = null
            }
        }
    }

    private suspend fun encode(file: File, source: MovieSource, target: PreviewTarget): PageClip {
        val before = SystemClock.elapsedRealtimeNanos()
        fun now() = (SystemClock.elapsedRealtimeNanos() - before) / 1000L
        var bitmap: Bitmap? = null
        var remaining = 0
        var count = 0
        try {
            MovieWriter(file).use { writer ->
                while (true) {
                    currentCoroutineContext().ensureActive()
                    val tick = now()
                    if (tick >= MovieWriter.LIMIT_US) break
                    val next = withContext(Dispatchers.Main.immediate) {
                        if (!started || !source.active) return@withContext null
                        seconds = (tick / 1_000_000).toInt()
                        frames = count
                        source.next(bitmap)
                    }
                    if (next == null) {
                        // A posture change may detach the view briefly.
                        // Never sample a different view during that gap.
                        val retry = withContext(Dispatchers.Main.immediate) { started && source.active }
                        if (!retry || ++remaining > 12) break
                        delay(32)
                        continue
                    }
                    bitmap = next
                    remaining = 0
                    if (count == 0) writer.start(Dimensions(next.width, next.height))
                    writer.append(next, tick)
                    count++
                    val delayMs = ceil((tick + 83_333L - now()) / 1000.0).toLong()
                    if (delayMs > 0) delay(delayMs)
                }
                currentCoroutineContext().ensureActive()
                withContext(Dispatchers.Main.immediate) { stop() }
                val duration = writer.finish(now())
                return PageClip(file, writer.dimensions, duration, writer.samples, target)
            }
        } finally {
            source.recycle(bitmap)
        }
    }

    fun stop() {
        if (!started) return
        finishing = true
        started = false
    }

    fun discard() { job?.cancel() }
}
