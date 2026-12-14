package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure

/** A current, authenticated picture makes it useful to wait for a missing
 * route. Repeatedly opening a window that never draws needs a human choice. */
internal class VideoRecovery {
    private val retry = Retry()
    private var outage: Long? = null
    private var emptyCaptures = 0
    val recovering get() = outage != null

    fun next(
        failure: Failure, displayed: Long?, hasImage: Boolean, answered: Boolean, alternate: Boolean,
        conserving: Boolean, now: Long,
    ): Long? {
        if (!failure.retryable) return null
        if (displayed != null && displayed >= 300) {
            outage = null
            emptyCaptures = 0
            retry.reset()
        } else if (answered) emptyCaptures++
        if (emptyCaptures >= 3 || !hasImage && (!alternate || recovering)) return null
        val age = now - (outage ?: now)
        if (age >= if (conserving) 30_000 else 120_000) return null
        val first = !recovering
        if (first) outage = now
        return retry.next(if (first) 0 else null, age, conserving)
    }
}

/** Only a negotiated idle stream can be treated as stalled. A static
 * window on a legacy host may legitimately be silent for several minutes. */
internal class VideoBudget(handshakeMillis: Long) {
    val cutoff = (handshakeMillis.coerceIn(0, 2_000) * 2 + 500).coerceIn(1_050, 4_000)
    val probe = maxOf(530, cutoff / 2)
    val grace = cutoff * 3 / 5
}

internal fun Phase.permitsVideo(sameConnection: Boolean) = when (this) {
    Phase.Idle -> sameConnection
    Phase.Online, Phase.Connecting, Phase.Recovering, Phase.Waiting -> true
    Phase.Verifying, Phase.Stopped -> false
}
