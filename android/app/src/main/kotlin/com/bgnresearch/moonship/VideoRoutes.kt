package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.VideoChannel
import com.bgnresearch.moonship.bridge.VideoRequest
import com.bgnresearch.moonship.bridge.VideoStream
import com.bgnresearch.moonship.bridge.videoChannel
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive

internal class VideoRoutes(private val host: Computer, private val initial: Direct, private val origin: Long) :
    Closeable {
    private var standby: VideoChannel? = null
    val available get() = host.phase.permitsVideo(host.connectionId == origin) && host.allows(initial)
    private val paths get() = listOf(initial) + host.pairedPaths.filter {
        it.host != initial.host && it.ticket === initial.ticket
    }
    val hasAlternate get() = paths.size > 1
    val conserving get() = host.constrained

    private suspend fun prepare(timeout: Long): VideoChannel {
        val choices = paths
        return firstRoute(choices.map { it.host }, stopOnRejection = true) { address ->
            if (!available) throw LinkException(Failure.Conflict)
            choices.first { it.host == address }.videoChannel(timeout = timeout)
        }
    }

    fun authorized(path: Direct) = available && path.ticket === initial.ticket && host.allows(path)

    suspend fun open(request: VideoRequest, recovering: Boolean): VideoChannel {
        if (!available) throw LinkException(Failure.Conflict)
        standby?.let { ready ->
            standby = null
            if (ready.active && authorized(ready.path)) return ready
            ready.close()
        }
        if (recovering && hasAlternate) return prepare(2_000)
        return initial.videoChannel(request, if (recovering) 2_000 else 4_000)
    }

    /** Preflight only the authenticated capability, even if the current
     * route appears dead. Receipt of a fragment cancels the handover. */
    suspend fun preflight(stream: VideoStream, budget: VideoBudget) {
        if (!stream.header.idleSignals) return
        var wait = budget.probe
        while (stream.active && authorized(stream.path)) {
            delay(wait)
            wait = budget.probe
            val mark = stream.progress ?: continue
            val age = elapsed(mark)
            if (age < budget.probe) {
                wait = budget.probe - age
                continue
            }
            val remaining = budget.cutoff - age
            if (remaining <= 15 || !stream.active) continue
            val candidate = try {
                prepare(remaining)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                continue
            }
            try {
                delay(budget.grace - elapsed(mark))
                currentCoroutineContext().ensureActive()
                if (stream.active && candidate.active && stream.progress == mark && authorized(candidate.path)) {
                    standby = candidate
                    stream.close()
                    break
                }
            } finally {
                if (standby !== candidate) candidate.close()
            }
        }
    }

    suspend fun monitor(stream: VideoStream, budget: VideoBudget) {
        if (!stream.header.idleSignals) return
        var wait = budget.cutoff
        while (stream.active) {
            delay(wait)
            val mark = stream.progress ?: continue
            wait = budget.cutoff - elapsed(mark)
            if (wait <= 0 && stream.progress == mark) {
                stream.close()
                break
            }
        }
    }

    private fun elapsed(mark: Long) = (System.nanoTime() - mark) / 1_000_000

    override fun close() {
        standby?.close()
        standby = null
    }
}
