package com.bgnresearch.moonship

import java.net.InetAddress

/** An optional return to Direct must never loop at the expense of a
 * healthy SSH session. All times are monotonic milliseconds. */
internal class DirectRetry {
    private var failures = 0
    private var last: Long? = null
    private var earliest = 0L
    private var shortLived = false
    private var alternate: Pair<String, Long>? = null
    private var identityHold = 0L

    fun lost(address: String, duration: Long, now: Long, conserving: Boolean) {
        failures = 0
        alternate = null
        if (duration >= 10_000) {
            last = null
            earliest = 0
            shortLived = false
            return
        }
        if (shortLived && !conserving) alternate = address to now + 3_000
        earliest = now + if (shortLived || conserving) 15_000 else 3_000
        shortLived = true
    }

    fun pathChanged(now: Long) {
        if (last?.let { now - it < 3_000 } == true) return
        failures = 0
        earliest = now
        shortLived = false
        alternate = null
    }

    fun deferIdentity(now: Long) {
        identityHold = now + 120_000
        alternate = null
    }

    fun begin(addresses: List<String>, now: Long, conserving: Boolean): List<String> {
        if (addresses.isEmpty() || now < identityHold) return emptyList()
        if (now < earliest) {
            val other = alternate ?: return emptyList()
            if (conserving || now < other.second || earliest - now < 3_000) return emptyList()
            val address = addresses.firstOrNull { !sameAddress(it, other.first) } ?: return emptyList()
            alternate = null
            last = now
            return listOf(address)
        }
        last = now
        alternate = null
        earliest = now + minOf(120_000, (if (conserving) 12_000 else 4_000) shl failures)
        failures = minOf(5, failures + 1)
        return addresses
    }

    private fun sameAddress(first: String, second: String): Boolean {
        val a = first.removeSurrounding("[", "]")
        val b = second.removeSurrounding("[", "]")
        if (a.equals(b, ignoreCase = true)) return true
        // Parse only numeric literals here. No hostname lookup on the UI thread.
        fun literal(s: String) = ':' in s && s.all { it in "0123456789abcdefABCDEF:." }
        if (!literal(a) || !literal(b)) return false
        return try { InetAddress.getByName(a) == InetAddress.getByName(b) }
        catch (_: java.net.UnknownHostException) { false }
    }
}
