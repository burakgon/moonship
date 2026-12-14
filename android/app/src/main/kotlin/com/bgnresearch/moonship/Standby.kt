package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal class StandbyRetry {
    private var failures = 0
    private var earliest: Long? = null

    fun failed(reason: Failure, now: Long) {
        earliest = if (!reason.retryable) null else now + minOf(120_000, 4_000 shl failures)
        failures = minOf(5, failures + 1)
    }

    fun due(now: Long) = earliest?.let { it <= now } == true
}

internal enum class StandbyState(val label: Int) {
    Idle(R.string.standby_idle),
    Preparing(R.string.standby_preparing),
    Ready(R.string.standby_ready),
    Unavailable(R.string.standby_unavailable),
}

/** Own at most one idle SSH route for a visible, opted-in workspace. The
 * primary's exact login key, installation and Keeper all have to match.
 * The idle Bridge carries no subscriptions, focus, size offers or input. */
internal class Standby(private val host: Computer) {
    var state by mutableStateOf(StandbyState.Idle)
        private set
    private var idle: Connected? = null
    private var operation: Job? = null
    private var maintenance: Job? = null
    private var checking = false
    private var retry = StandbyRetry()

    private fun eligible(source: Connected): Boolean {
        val ssh = source.login?.ssh ?: return false
        val p = host.profile
        return p.supportsStandby && host.hasLogin && host.link === source &&
            source.bridge?.active == true && host.visible && host.interactive && host.selectedSession != null &&
            p.greeting == source.bridge.greeting && ssh.active && ssh.pin in p.endpoint.fingerprints &&
            ssh.endpoint.user == p.endpoint.user && ssh.endpoint.port == p.endpoint.port && source.host in p.addresses
    }

    private suspend fun prepare(source: Connected): Connected {
        val ssh = source.login?.ssh ?: throw LinkException(Failure.Offline)
        val profile = host.profile
        val preferred = profile.addresses.firstOrNull { it != source.host } ?: source.host
        val next = host.dialer().overSSH(preferred, ssh.pin)
        try {
            val login = next.login?.ssh ?: throw LinkException(Failure.Invalid)
            val bridge = next.bridge ?: throw LinkException(Failure.Invalid)
            if (bridge.greeting != source.bridge?.greeting || login.pin != ssh.pin ||
                login.endpoint.user != ssh.endpoint.user || login.endpoint.port != ssh.endpoint.port ||
                next.host !in profile.addresses
            ) throw LinkException(Failure.Identity)
            bridge.proveRoute(2_000)
            return next
        } catch (error: Throwable) {
            next.close()
            throw error
        }
    }

    fun update() {
        val source = host.link
        if (source == null || !host.profile.usesStandby || !eligible(source)) {
            pause()
            return
        }
        if (state != StandbyState.Idle) return
        state = StandbyState.Preparing
        operation = host.scope.launch {
            try {
                // Prioritize the first interactive frame and quick switches.
                delay(350)
                val value = prepare(source)
                if (!isActive || !eligible(source) || !host.profile.usesStandby) {
                    value.close()
                    return@launch
                }
                idle = value
                operation = null
                state = StandbyState.Ready
                source.bridge?.fastRecovery = true
                keepFresh(value)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (isActive) unavailable(error.failure())
            }
        }
    }

    fun primaryAnswered() {
        if (!host.profile.usesStandby) return
        if (state == StandbyState.Ready && (idle?.bridge?.active != true || idle?.login?.ssh?.active != true)) {
            unavailable(Failure.Ended)
        }
        if (state == StandbyState.Unavailable && retry.due(SystemClock.elapsedRealtime())) state = StandbyState.Idle
        if (state == StandbyState.Idle) update()
    }

    private fun keepFresh(route: Connected) {
        maintenance = host.scope.launch {
            while (isActive) {
                delay(25_000)
                if (idle !== route) break
                checking = true
                try {
                    route.bridge!!.proveRoute(2_000)
                    retry = StandbyRetry()
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    if (isActive) unavailable(error.failure())
                    break
                } finally {
                    if (idle === route) checking = false
                }
            }
        }
    }

    /** Taking ownership precedes the next suspension. The old proof never
     * authorizes a switch, even if it was received only moments ago. */
    suspend fun alternative(source: Connected, selected: Int?): Connected? {
        if (!eligible(source)) return null
        if (!host.profile.usesStandby) return prepare(source)
        operation?.join()
        if (!eligible(source)) return null
        val next = take() ?: return null
        return try {
            next.bridge!!.proveRoute(850, selected)
            next
        } catch (error: Throwable) {
            next.close()
            throw error
        }
    }

    /** A lost primary cannot report a new ping. Its owner may instead
     * refresh this already verified login before falling back to a redial. */
    fun take(): Connected? {
        if (checking || !host.profile.usesStandby) return null
        val next = idle ?: return null
        idle = null
        pause()
        return next
    }

    private fun unavailable(reason: Failure) {
        pause()
        retry.failed(reason, SystemClock.elapsedRealtime())
        state = StandbyState.Unavailable
    }

    private fun pause() {
        operation?.cancel()
        operation = null
        maintenance?.cancel()
        maintenance = null
        checking = false
        idle?.close()
        idle = null
        if (host.link?.login != null) host.bridge?.fastRecovery = false
        if (state != StandbyState.Unavailable) state = StandbyState.Idle
    }

    fun reset() {
        pause()
        retry = StandbyRetry()
        state = StandbyState.Idle
    }
}
