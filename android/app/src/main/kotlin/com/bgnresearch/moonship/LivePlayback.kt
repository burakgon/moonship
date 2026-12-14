package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.*
import java.io.Closeable
import java.util.UUID
import kotlin.math.roundToInt
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first

internal enum class InputNotice { Stopped, Window, Unconfirmed }

/** Hold this object for a single gesture. A release that belongs to an
 * old stream must never resolve the current input channel at send time. */
internal class LiveControl(private val channel: LiveInput, private val current: () -> Boolean) : Closeable {
    val pending get() = channel.awaiting
    fun send(packet: ControlPacket) = current() && channel.send(packet)
    override fun close() = channel.close()
}

internal class LivePlayback(
    val source: SharedScreen, private val routes: VideoRoutes, private val allowInput: Boolean,
) : Closeable {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val viewer = UUID.randomUUID()
    private var operation: Job? = null
    private var requestInput: Job? = null
    private var channel: VideoChannel? = null
    private var stream: VideoStream? = null
    private var generation = 0L
    private var inputId = 0L
    private var firstAt: Long? = null
    private var attemptAt = 0L
    var picture by mutableStateOf<LiveLayer?>(null)
        private set
    var pending by mutableStateOf<LiveLayer?>(null)
        private set
    var live by mutableStateOf(false)
        private set
    var problem by mutableStateOf<Failure?>(null)
        private set
    var firstPicture by mutableStateOf<Long?>(null)
        private set
    var framesPerSecond by mutableStateOf<Int?>(null)
        private set
    var latency by mutableStateOf<Long?>(null)
        private set
    var quality by mutableStateOf(VideoQuality.Adaptive)
        private set
    var input by mutableStateOf<LiveControl?>(null)
        private set
    var requesting by mutableStateOf(false)
        private set
    var notice by mutableStateOf<InputNotice?>(null)
    val available get() = routes.available
    val mayControl get() = allowInput && picture?.header?.allowsInput == true
    val header get() = picture?.header ?: pending?.header

    fun play(next: VideoQuality = quality) {
        if (!scope.isActive || !available) return
        stop(keepPicture = true)
        quality = next
        problem = null
        val id = generation
        val request = VideoRequest(source, quality, viewer)
        operation = scope.launch {
            val recovery = VideoRecovery()
            try {
                while (isActive && generation == id && available) {
                    attemptAt = now()
                    var answered = false
                    val failure = try {
                        routes.open(request, recovery.recovering).use { route ->
                            if (!routes.authorized(route.path)) throw LinkException(Failure.Conflict)
                            channel = route
                            answered = true
                            val budget = VideoBudget(now() - attemptAt)
                            val video = route.start(request)
                            if (!routes.authorized(video.path)) throw LinkException(Failure.Conflict)
                            stream = video
                            receive(video, budget)
                        }
                        Failure.Ended
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        error.failure()
                    }
                    if (generation != id || !isActive) return@launch
                    val wait = recovery.next(
                        failure, firstAt?.let { now() - it }, picture != null, answered,
                        routes.hasAlternate, routes.conserving, now(),
                    )
                    pause()
                    if (wait == null) {
                        picture = null
                        problem = failure
                        return@launch
                    }
                    delay(wait)
                }
            } finally {
                if (generation == id) {
                    routes.close()
                    pause()
                    if (problem == null) problem = Failure.Conflict
                    picture = null
                }
            }
        }
    }

    private suspend fun receive(video: VideoStream, budget: VideoBudget) = coroutineScope {
        val layer = LiveLayer(video.header, ::presented, ::lost)
        pending = layer
        val guard = launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                snapshotFlow { routes.authorized(video.path) }.first { !it }
            } finally {
                video.close()
            }
        }
        val deadline = launch {
            delay(6_000)
            if (pending === layer) video.close()
        }
        val stall = launch { routes.monitor(video, budget) }
        val standby = launch { routes.preflight(video, budget) }
        val meter = launch {
            snapshotFlow { picture === layer && live }.first { it }
            layer.sample()
            var start = now()
            while (isActive) {
                delay(1_000)
                val time = now()
                val count = layer.sample()
                if (picture === layer && live && time > start) {
                    framesPerSecond = (count * 1000.0 / (time - start)).roundToInt()
                }
                start = time
            }
        }
        try {
            val surface = withTimeoutOrNull(6_000) { layer.output() } ?: throw LinkException(Failure.Timeout)
            withContext(Dispatchers.IO) {
                try {
                    LiveDecoder(video.header, surface).use { decoder ->
                        try {
                            while (isActive && video.active) {
                                val frame = video.next()
                                if (!isActive || !video.active) break
                                decoder.present(frame)
                                layer.hardware = decoder.hardware
                                if (!isActive || !video.active) break
                                video.acknowledge(frame)
                            }
                        } finally {
                            // Revoke admission immediately. Releasing a hardware
                            // codec may itself wait on a vendor worker thread.
                            video.close()
                        }
                    }
                } finally {
                    video.close()
                }
            }
        } finally {
            guard.cancel()
            deadline.cancel()
            stall.cancel()
            standby.cancel()
            meter.cancel()
            layer.finish()
        }
    }

    private fun presented(layer: LiveLayer) {
        if (pending !== layer) return
        val video = stream ?: return
        if (!video.active || video.progress == null || !routes.authorized(video.path)) return
        picture = layer
        pending = null
        live = true
        val time = now()
        firstAt = time
        firstPicture = time - attemptAt
    }

    private fun lost(layer: LiveLayer) {
        if (layer !== pending && layer !== picture) return
        stopControl(interrupted = true)
        live = false
        stream?.close()
    }

    fun takeControl() {
        val video = stream ?: return
        if (!mayControl || requesting || input != null || !live || !video.active || !routes.authorized(video.path)) return
        val token = ++inputId
        fun current() = inputId == token && live && stream === video && video.active && routes.authorized(video.path)
        requesting = true
        notice = null
        requestInput = scope.launch {
            try {
                val control = video.control()
                if (!current()) {
                    control.close()
                    return@launch
                }
                control.onLatency = { if (current()) latency = it }
                control.onStopped = { unanswered ->
                    if (inputId == token) {
                        notice = when {
                            unanswered -> InputNotice.Unconfirmed
                            !video.active -> InputNotice.Stopped
                            else -> InputNotice.Window
                        }
                        stopControl()
                    }
                }
                input = LiveControl(control, ::current)
                control.start()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (inputId == token) notice = InputNotice.Window
            } finally {
                if (inputId == token) requesting = false
            }
        }
    }

    fun stopControl(interrupted: Boolean = false) {
        when {
            input?.pending == true -> notice = InputNotice.Unconfirmed
            interrupted && (input != null || requesting || notice == InputNotice.Window) -> notice = InputNotice.Stopped
        }
        inputId++
        requestInput?.cancel()
        requestInput = null
        requesting = false
        input?.close()
        input = null
        latency = null
    }

    private fun pause() {
        stopControl(interrupted = true)
        stream?.close()
        stream = null
        channel?.close()
        channel = null
        pending = null
        live = false
        firstAt = null
        firstPicture = null
        framesPerSecond = null
    }

    private fun stop(keepPicture: Boolean) {
        generation++
        pause()
        routes.close()
        operation?.cancel()
        operation = null
        if (!keepPicture) picture = null
    }

    override fun close() {
        stop(keepPicture = false)
        scope.cancel()
    }

    private fun now() = SystemClock.elapsedRealtime()
}
