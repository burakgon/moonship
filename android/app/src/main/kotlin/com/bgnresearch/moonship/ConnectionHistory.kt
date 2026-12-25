package com.bgnresearch.moonship

import androidx.annotation.StringRes
import kotlin.math.ceil
import kotlin.math.roundToLong

/** Measurements deliberately use a closed vocabulary. No profile, address,
 * terminal identifier, error message, key or wall-clock timestamp belongs here. */
internal enum class LinkTransport { Direct, SSH, Through }

internal enum class LinkEvent(@param:StringRes val title: Int) {
    Verifying(R.string.events_verifying),
    Verified(R.string.events_verified),
    VerificationFailed(R.string.events_verify_failed),
    LinkClosed(R.string.events_closed),
    LinkTimeout(R.string.events_timeout),
    GridReady(R.string.events_ready),
    ViewerClosed(R.string.events_screen_closed),
    ViewerStalled(R.string.events_screen_timeout),
    ViewerError(R.string.events_screen_failed),
    ViewerRepaired(R.string.events_screen_repaired),
    ManualRefresh(R.string.events_screen_refresh),
    ListRetry(R.string.events_list_retry),
    ScrollTimeout(R.string.events_scroll_timeout),
    InputTimeout(R.string.events_input_timeout),
    Unsent(R.string.events_input_unsent),
    Uncertain(R.string.events_input_uncertain),
    Resumed(R.string.events_input_resumed),
    Switched(R.string.events_path),
}

internal data class ConnectionEvent(
    val kind: LinkEvent,
    val transport: LinkTransport,
    val elapsed: Long,
    val duration: Long?,
) {
    fun secondsAgo(now: Long) = (now - elapsed).coerceAtLeast(0L) / 1_000L

    fun summary(now: Long): String {
        val timed = duration?.let { " · $it ms" }.orEmpty()
        return "-${secondsAgo(now)}s · $transport · ${kind.name.replaceFirstChar(Char::lowercaseChar)}$timed"
    }
}

internal data class Health(
    val authenticated: Long? = null, val listed: Long? = null, val firstGrid: Long? = null,
    val latency: Double? = null, val interruptions: Int = 0, val recovered: Long? = null,
    val restoredViews: Int = 0, val restoredLists: Int = 0, val handovers: Int = 0,
    val stalledInput: Int = 0, val stalledScroll: Int = 0,
    val lastSilence: Long? = null,
    val events: List<ConnectionEvent> = emptyList(),
    val samples: List<Double> = emptyList(),
) {
    fun record(kind: LinkEvent, transport: LinkTransport, now: Long, duration: Long? = null): Health {
        // One interruption can close every visible pane in a single frame.
        val last = events.lastOrNull()
        if (last != null && last.kind == kind && last.transport == transport &&
            now - last.elapsed in 0L..249L
        ) return this
        val next = ConnectionEvent(kind, transport, now, duration?.coerceAtLeast(0))
        return copy(events = events.takeLast(15) + next)
    }

    fun measured(ms: Double) = if (ms.isFinite() && ms >= 0)
        copy(latency = ms, samples = samples.takeLast(59) + ms) else this

    fun percentile(value: Int): Long {
        if (samples.isEmpty()) return 0
        val index = ceil(samples.size * value.coerceIn(1, 100) / 100.0).toInt() - 1
        return samples.sorted()[index].roundToLong()
    }

    fun summary(now: Long, route: LinkTransport?, ready: Int, pendingWrites: Int): String = buildString {
        appendLine("Moonship Android ${BuildConfig.VERSION_NAME}")
        appendLine("transport=${route ?: "offline"} · ready=$ready · pending writes=$pendingWrites")
        appendLine("interruptions=$interruptions · handovers=$handovers · list retries=$restoredLists · restored views=$restoredViews")
        appendLine("receipt timeouts · scroll=$stalledScroll · input=$stalledInput")
        authenticated?.let { appendLine("login $it ms") }
        listed?.let { appendLine("list $it ms") }
        firstGrid?.let { appendLine("first grid $it ms") }
        if (samples.isNotEmpty()) {
            appendLine("RTT p50 ${percentile(50)} ms · p95 ${percentile(95)} ms · n=${samples.size}")
        }
        recovered?.let { appendLine("loss to fresh grid $it ms") }
        lastSilence?.let { appendLine("quiet before last loss $it ms") }
        events.forEach { appendLine(it.summary(now)) }
    }.trimEnd()
}
