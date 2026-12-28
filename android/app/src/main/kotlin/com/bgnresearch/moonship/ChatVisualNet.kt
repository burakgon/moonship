package com.bgnresearch.moonship

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.json.JSONObject

/** What the pages of answers are built with, such as the code that draws a chart, from the few places that keep that for everybody. A page's web view loads nothing by itself: it asks here, and here
 * nothing is had but from these places, by their usual way, with nothing said of this phone or of who asks. What came once stays for a while, so that a page stands there at once, and with
 * the net away. All of it is called by the threads of web views. */
internal class PageNet(private val root: File, private val now: () -> Long = System::currentTimeMillis, private val open: (URL) -> HttpURLConnection = { it.openConnection() as HttpURLConnection }) {
    /** A file of one of the places. */
    class Came(val type: String, val charset: String?, val bytes: ByteArray)

    private class Coming(val done: CountDownLatch = CountDownLatch(1)) { @Volatile var came: Came? = null }

    private val coming = ConcurrentHashMap<String, Coming>()

    /** What stands at [address]; nothing where that is none of the places', or it can't be had. It is asked for once, however many ask. */
    fun get(address: String): Came? {
        val place = placeOf(address) ?: return null
        val own = Coming()
        val before = coming.putIfAbsent(place, own)
        if (before != null) {
            before.done.await(WAITS, TimeUnit.SECONDS)
            return before.came
        }
        try {
            val kept = kept(place)
            if (kept != null && now() - kept.second < FRESH) own.came = kept.first
            else own.came = try { fetch(place)?.also { keep(place, it) } } catch (_: IOException) { null } ?: kept?.first
            return own.came
        } finally {
            coming.remove(place)
            own.done.countDown()
        }
    }

    private fun fetch(place: String): Came? {
        var at = place
        repeat(HOPS) {
            val asks = open(URL(at))
            try {
                asks.instanceFollowRedirects = false
                asks.connectTimeout = 10_000
                asks.readTimeout = 15_000
                asks.useCaches = false
                // Fonts are given in the form that a browser of today reads.
                asks.setRequestProperty("User-Agent", BROWSER)
                asks.setRequestProperty("Accept", "*/*")
                val code = asks.responseCode
                if (code in 300..399) {
                    at = asks.getHeaderField("Location")?.let { placeOf(URI(at).resolve(it).toString()) } ?: return null
                    return@repeat
                }
                if (code != 200 || asks.contentLengthLong > LARGEST) return null
                val bytes = asks.inputStream.use(::whole) ?: return null
                val said = asks.contentType.orEmpty().split(';').map(String::trim)
                return Came(said[0].lowercase().ifEmpty { "application/octet-stream" }, said.firstOrNull { it.startsWith("charset=", true) }?.substring(8)?.trim('"', '\''), bytes)
            } catch (_: IllegalArgumentException) {
                return null
            } finally { asks.disconnect() }
        }
        return null
    }

    private fun whole(from: InputStream): ByteArray? {
        val all = ByteArrayOutputStream()
        val part = ByteArray(16 shl 10)
        while (true) {
            val read = from.read(part)
            if (read < 0) return all.toByteArray()
            all.write(part, 0, read)
            if (all.size() > LARGEST) return null
        }
    }

    // What came: a line that says what it is, and it.

    private fun file(place: String) = File(root, MessageDigest.getInstance("SHA-256").digest(place.encodeToByteArray()).joinToString("") { "%02x".format(it) })

    private fun kept(place: String): Pair<Came, Long>? = try {
        val file = file(place)
        if (!file.isFile) null else {
            val all = file.readBytes()
            val end = all.indexOf('\n'.code.toByte())
            val says = JSONObject(String(all, 0, end))
            require(says.getString("of") == place)
            Came(says.getString("type"), says.optString("charset").ifEmpty { null }, all.copyOfRange(end + 1, all.size)) to file.lastModified()
        }
    } catch (_: Exception) { null }

    private fun keep(place: String, came: Came) {
        val file = file(place)
        val part = File(file.path + ".new")
        try {
            root.mkdirs()
            part.outputStream().use {
                it.write((JSONObject().put("of", place).put("type", came.type).putOpt("charset", came.charset).toString() + "\n").encodeToByteArray())
                it.write(came.bytes)
            }
            if (!part.renameTo(file)) part.delete()
            var room = KEPT
            for (one in root.listFiles().orEmpty().sortedByDescending { it.lastModified() }) {
                room -= one.length()
                if (room < 0) one.delete()
            }
        } catch (_: IOException) { part.delete() }
    }

    companion object {
        /** The places, by the names of their hosts: those that the program names in the policy of each page (`chat/visuals/document.rs`), and no other. */
        val PLACES = listOf("cdn.jsdelivr.net", "unpkg.com", "cdnjs.cloudflare.com", "esm.sh", "fonts.googleapis.com", "fonts.gstatic.com")
        private const val HOPS = 5
        private const val WAITS = 40L
        /** So large a file at most, and so much of all that is kept. */
        private const val LARGEST = 12L shl 20
        private const val KEPT = 48L shl 20
        /** So long nothing is asked again of what came: these places keep a file as it is under a name that says which version it is. */
        private const val FRESH = 7 * 24 * 60 * 60_000L
        const val BROWSER = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36"

        /** Signs that a page may have in an address as they are, and that are written out for whoever is asked. */
        private const val WRITTEN = "|{}^`\"<> []\\"

        /** [address] as it is asked for, without what stands behind a `#`, where it is one of the places' and leads there by the usual way: no other port, and nobody's name in it. */
        fun placeOf(address: String): String? {
            val written = address.substringBefore('#').let { said -> if (said.none { it in WRITTEN }) said else said.map { if (it in WRITTEN) "%%%02X".format(it.code) else it.toString() }.joinToString("") }
            val at = try { URI(written) } catch (_: Exception) { return null }
            return if (at.scheme?.lowercase() == "https" && at.host?.lowercase() in PLACES && at.port in listOf(-1, 443) && at.rawUserInfo == null) at.toString() else null
        }
    }
}
