package com.bgnresearch.moonship.bridge

/** Times in monotonic milliseconds. Only a foreground workspace with a
 * verified alternative can use a shorter heartbeat. Reduced power or a
 * metered path keeps the idle cadence even while output is streaming. */
internal object PathChecks {
    fun heartbeat(fast: Boolean, recent: Boolean, roundTrip: Long?): Long = when {
        !fast -> 1_000
        !recent -> 500
        else -> (roundTrip ?: 160).coerceIn(160, 500)
    }

    fun quietDelay(roundTrip: Long?, returning: Boolean, fast: Boolean, recent: Boolean): Long? {
        if (roundTrip == null) return 750L.takeIf { fast }
        if (roundTrip >= 400) return null
        if (fast && returning) return maxOf(180, roundTrip * 2)
        if (fast && recent) return maxOf(145, roundTrip * 2 + minOf(roundTrip, 90))
        if (roundTrip >= 240) return maxOf(720, roundTrip * 3).takeIf { fast }
        return maxOf(if (returning || fast) 180 else 500, roundTrip * if (fast) 4 else 8)
    }
}
