package com.bgnresearch.moonship

import java.net.CookieHandler
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.HttpsURLConnection
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

internal object ReleaseFeed {
    private const val RELEASES = "https://github.com/burakgon/moonship/releases"
    const val LATEST = "$RELEASES/latest"
    private const val FILE = "/release-notes.md"
    private const val PREFIX = "$RELEASES/download/v"
    // GitHub repository ID for burakgon/moonship.
    private const val ASSETS = "https://release-assets.githubusercontent.com/github-production-release-asset/1489206358/"
    private val assetPath = Regex("[a-zA-Z0-9-]+")
    private const val TIMEOUT = 12_000

    // One deadline for all hops. Cancelling the reader must also stop a blocking socket read.
    suspend fun load(open: (URL) -> HttpURLConnection = { it.openConnection() as HttpsURLConnection }): PublicRelease? =
        withTimeoutOrNull(TIMEOUT.toLong()) {
            suspendCancellableCoroutine { result ->
                val io = Dispatchers.IO.asExecutor()
                val current = AtomicReference<HttpURLConnection>()
                result.invokeOnCancellation {
                    current.getAndSet(null)?.let { io.execute { it.disconnect() } }
                }
                io.execute {
                    val release = try {
                        fetch(open, current) { result.isActive }
                    } catch (_: Exception) {
                        // Errors can include temporary asset URLs. Keep them out of the UI and logs.
                        null
                    }
                    result.resume(release)
                }
            }
        }

    private fun fetch(
        open: (URL) -> HttpURLConnection, current: AtomicReference<HttpURLConnection>, active: () -> Boolean,
    ): PublicRelease? {
        if (CookieHandler.getDefault() != null) return null
        var url = "$LATEST/download$FILE"
        var version: String? = null
        repeat(3) { step ->
            if (!active()) return null
            val request = open(URL(url))
            current.set(request)
            try {
                if (!active()) return null
                request.instanceFollowRedirects = false
                request.useCaches = false
                request.connectTimeout = TIMEOUT
                request.readTimeout = TIMEOUT
                request.setRequestProperty("Cache-Control", "no-store")
                request.setRequestProperty("User-Agent", "Moonship")
                request.setRequestProperty("Accept-Encoding", "identity")
                when (request.responseCode) {
                    200 -> return request.readRelease(version ?: return null)
                    301, 302, 303, 307, 308 -> {
                        val target = request.getHeaderField("Location") ?: return null
                        if (target.length > 8192 || target.any { it !in '!'..'~' || it == '#' }) return null
                        when (step) {
                            0 -> {
                                if (!target.startsWith(PREFIX) || !target.endsWith(FILE)) return null
                                version = target.removePrefix(PREFIX).removeSuffix(FILE)
                                if (!PublicRelease.validVersion(version)) return null
                            }
                            1 -> if (!target.startsWith(ASSETS) ||
                                !assetPath.matches(target.removePrefix(ASSETS).substringBefore('?'))) return null
                            else -> return null
                        }
                        url = target
                    }
                    else -> return null
                }
            } finally {
                current.getAndSet(null)?.disconnect()
            }
        }
        return null
    }

    private fun HttpURLConnection.readRelease(tag: String): PublicRelease? {
        val expected = contentLengthLong
        if (expected == 0L || expected > PublicRelease.LIMIT) return null
        val bytes = ByteArray(PublicRelease.LIMIT + 1)
        var size = 0
        inputStream.use { stream ->
            while (size < bytes.size) {
                val n = stream.read(bytes, size, bytes.size - size)
                if (n <= 0) break
                size += n
            }
        }
        if (size > PublicRelease.LIMIT || expected >= 0 && expected != size.toLong()) return null
        return PublicRelease.parse(tag, bytes.copyOf(size))
    }
}
