package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BrowserProfiles
import java.net.IDN
import java.net.InetAddress
import java.net.URI
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/** One canonical form for typed URLs, terminal links, WebView decisions
 * and saved pages. Numeric IPv4 literals follow browser interpretation. */
internal class WebAddress private constructor(
    val scheme: String, val host: String, val port: Int,
    /** It is a page of the computer itself. */
    val local: Boolean,
    private val suffix: String,
) {
    val authority = host + if (port == if (scheme == "https") 443 else 80) "" else ":$port"
    val url = "$scheme://$authority$suffix"
    val tls get() = scheme == "https"
    fun saved(include: Boolean) = if (include) url else url.substringBefore('#').substringBefore('?')

    override fun toString() = "WebAddress(local=$local)"

    companion object {
        private val protocol = Regex("^[a-zA-Z][a-zA-Z0-9.+-]*://")
        private val ipv6Literal = Regex("[A-Fa-f0-9:.]+")
        private val numericEnd = Regex("[0-9]+|0x[0-9a-f]*")
        /** A name in a network of one's own may have an underscore, which one on the internet has not. */
        private val plainName = Regex("[A-Za-z0-9_-]+(\\.[A-Za-z0-9_-]+)*\\.?")

        private fun invalid(c: Char) = c.isISOControl() || c == '\\' || c == '\ufffd' || c.code == 0x061c ||
            c.code in 0x200b..0x200f || c.code in 0x2028..0x202e || c.code in 0x2066..0x2069

        private fun ipv4(name: String): String {
            val parts = name.split('.')
            require(parts.size in 1..4)
            var result = 0L
            for ((i, part) in parts.withIndex()) {
                require(part.isNotEmpty())
                val number = when {
                    part.startsWith("0x") -> part.drop(2).ifEmpty { "0" }.toLong(16)
                    part.length > 1 && part.first() == '0' -> part.toLong(8)
                    else -> part.toLong()
                }
                val rest = if (i == parts.lastIndex) 8 * (4 - i) else 8
                require(number in 0 until (1L shl rest))
                result = (result shl rest) or number
            }
            return (3 downTo 0).joinToString(".") { ((result ushr (8 * it)) and 255).toString() }
        }

        fun parse(raw: String, typed: Boolean = true): WebAddress? = try {
            checked(raw, typed)
        } catch (_: IllegalArgumentException) { null }
          catch (_: java.net.URISyntaxException) { null }
          catch (_: java.net.UnknownHostException) { null }

        private fun checked(raw: String, typed: Boolean): WebAddress {
            val text = if (typed) raw.trim() else raw
            require(text.isNotEmpty() && text.length < 8192 && raw.none(::invalid))
            require(text.toByteArray().let { it.size < 8192 && it.decodeToString() == text })
            val prefix = protocol.find(text)?.value
            require(prefix != null || typed)
            val explicit = prefix?.dropLast(3)?.lowercase()
            require(explicit == null || explicit == "https" || explicit == "http")
            val value = when {
                prefix != null -> text.drop(prefix.length)
                text.all { it in '0'..'9' } -> "localhost:$text"
                else -> text
            }
            val end = value.indexOfAny(charArrayOf('/', '?', '#')).let { if (it < 0) value.length else it }
            val authority = value.take(end)
            require(authority.isNotEmpty() && authority.none { it.isWhitespace() || it == '@' || it == '%' })
            val host: String
            val portText: String
            val local: Boolean
            var number = false
            if (authority.startsWith('[')) {
                val stop = authority.indexOf(']')
                require(stop > 1)
                val literal = authority.substring(1, stop)
                require(':' in literal && ipv6Literal.matches(literal))
                val ip = InetAddress.getByName(literal)
                host = if (ip.address.size == 16) "[${literal.lowercase()}]" else requireNotNull(ip.hostAddress)
                local = ip.isAnyLocalAddress || ip.isLoopbackAddress
                number = true
                portText = authority.drop(stop + 1)
            } else {
                val rawHost = authority.substringBefore(':')
                val ascii = (if ('_' in rawHost && plainName.matches(rawHost)) rawHost else IDN.toASCII(rawHost, IDN.USE_STD3_ASCII_RULES)).lowercase().removeSuffix(".")
                require(ascii.isNotEmpty() && ascii.length <= 253 && !ascii.endsWith('.'))
                number = numericEnd.matches(ascii.substringAfterLast('.'))
                host = if (number) ipv4(ascii) else ascii
                local = host == "localhost" || host.endsWith(".localhost") ||
                    host == "0.0.0.0" || host.startsWith("127.") && host.all { it == '.' || it in '0'..'9' }
                portText = authority.drop(rawHost.length)
            }
            // Hardly anything has a certificate that is reached by its number, by a name of one word or by one that ends in ".local": that is a thing in a network of one's own.
            val scheme = explicit ?: if (local || number || '.' !in host || host.endsWith(".local")) "http" else "https"
            val port = if (portText.isNotEmpty()) {
                require(portText.startsWith(':') && portText.length in 2..6 && portText.drop(1).all { it in '0'..'9' })
                portText.drop(1).toInt()
            } else if (scheme == "https") 443 else 80
            require(port in 1..65535)
            val tail = value.drop(end).replace(" ", "%20")
            val encoded = URI("$scheme://$host:$port$tail").toASCIIString().substringAfter("$host:$port")
            return WebAddress(scheme, host, port, local, encoded).also { require(it.url.length < 8192) }
        }

        private val web = Regex("""https?://[^\s<>"\u0000-\u001f]+""", RegexOption.IGNORE_CASE)

        fun links(text: String): List<WebAddress> = web.findAll(text.takeLast(120_000)).mapNotNull { match ->
            var link = match.value.trimEnd('.', ',', ';', ':', '!', '\'', '`')
            if (link.length > 8192) return@mapNotNull null
            for ((left, right) in listOf('(' to ')', '[' to ']', '{' to '}')) {
                val extra = link.count { it == right } - link.count { it == left }
                if (extra > 0) link = link.dropLast(minOf(extra, link.takeLastWhile { it == right }.length))
            }
            parse(link, typed = false)
        }.toList().asReversed().distinctBy { it.url }.take(20)
    }
}

data class SavedPage(
    val url: String, val zoom: Float = 1f, val viewport: Int = 0, val desktop: Boolean = false,
    /** The profile of its computer's browser that it is in. */
    val profile: String = BrowserProfiles.STANDARD,
) {
    internal fun checked(): WebAddress {
        require(zoom in 0.5f..3.0f && (viewport == 0 || viewport in 240..2048))
        return requireNotNull(WebAddress.parse(url, typed = false))
    }
    internal fun storage(): JSONObject = JSONObject().put("url", url).put("zoom", zoom.toDouble())
        .put("width", viewport).put("desktop", desktop)
    override fun toString() = "SavedPage"
}
