package com.bgnresearch.moonship

import java.net.IDN
import java.net.InetAddress
import java.net.URI
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/** One canonical form for typed URLs, terminal links, WebView decisions
 * and saved pages. Numeric IPv4 literals follow browser interpretation. */
internal class WebAddress private constructor(
    val scheme: String, val host: String, val port: Int, val local: Boolean, val ipv6: Boolean,
    private val suffix: String,
) {
    val authority = host + if (port == if (scheme == "https") 443 else 80) "" else ":$port"
    val url = "$scheme://$authority$suffix"
    val tls get() = scheme == "https"
    val parameters get() = '?' in suffix || '#' in suffix
    fun saved(include: Boolean) = if (include) url else url.substringBefore('#').substringBefore('?')

    fun via(name: String, onDevice: Int): String {
        require(local && onDevice in 1024..65535 && (name == "127.0.0.1" || alias.matches(name)))
        return "$scheme://$name:$onDevice$suffix"
    }

    fun display(original: WebAddress): WebAddress {
        require(local && original.local && scheme == original.scheme)
        return WebAddress(original.scheme, original.host, original.port, true, original.ipv6, suffix)
    }

    override fun toString() = "WebAddress(local=$local)"

    companion object {
        private val alias = Regex("[a-f0-9]{32}\\.localhost")
        private val protocol = Regex("^[a-zA-Z][a-zA-Z0-9.+-]*://")
        private val ipv6Literal = Regex("[A-Fa-f0-9:.]+")
        private val numericEnd = Regex("[0-9]+|0x[0-9a-f]*")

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
            val v6: Boolean
            if (authority.startsWith('[')) {
                val stop = authority.indexOf(']')
                require(stop > 1)
                val literal = authority.substring(1, stop)
                require(':' in literal && ipv6Literal.matches(literal))
                val ip = InetAddress.getByName(literal)
                host = if (ip.address.size == 16) "[${literal.lowercase()}]" else requireNotNull(ip.hostAddress)
                local = ip.isAnyLocalAddress || ip.isLoopbackAddress
                v6 = local && ip.address.size == 16
                portText = authority.drop(stop + 1)
            } else {
                val rawHost = authority.substringBefore(':')
                val ascii = IDN.toASCII(rawHost, IDN.USE_STD3_ASCII_RULES).lowercase().removeSuffix(".")
                require(ascii.isNotEmpty() && ascii.length <= 253 && !ascii.endsWith('.'))
                host = if (numericEnd.matches(ascii.substringAfterLast('.'))) ipv4(ascii) else ascii
                local = host == "localhost" || host.endsWith(".localhost") ||
                    host == "0.0.0.0" || host.startsWith("127.") && host.all { it == '.' || it in '0'..'9' }
                v6 = false
                portText = authority.drop(rawHost.length)
            }
            val scheme = explicit ?: if (local) "http" else "https"
            val port = if (portText.isNotEmpty()) {
                require(portText.startsWith(':') && portText.length in 2..6 && portText.drop(1).all { it in '0'..'9' })
                portText.drop(1).toInt()
            } else if (scheme == "https") 443 else 80
            require(port in 1..65535)
            val tail = value.drop(end).replace(" ", "%20")
            val encoded = URI("$scheme://$host:$port$tail").toASCIIString().substringAfter("$host:$port")
            return WebAddress(scheme, host, port, local, v6, encoded).also { require(it.url.length < 8192) }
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
) {
    internal fun checked(): WebAddress {
        require(zoom in 0.5f..3.0f && (viewport == 0 || viewport in 240..2048))
        return requireNotNull(WebAddress.parse(url, typed = false))
    }
    internal fun storage(): JSONObject = JSONObject().put("url", url).put("zoom", zoom.toDouble())
        .put("width", viewport).put("desktop", desktop)
    override fun toString() = "SavedPage"
}

data class SavedTabs(
    val owner: String, val title: String, val pages: List<SavedPage>, val selected: Int,
    val bookmark: Boolean = false, val id: String = UUID.randomUUID().toString(),
) {
    internal fun checked(): List<WebAddress> {
        require(owner.isNotBlank() && title.isNotBlank() && title.length <= 64 && title.none(Char::isISOControl))
        require(pages.size in 1..24 && selected in pages.indices && (!bookmark || pages.size == 1))
        return pages.map { it.checked() }
    }

    internal fun storage() = JSONObject().put("owner", owner).put("title", title).put("pages", JSONArray(pages.map { it.storage() }))
        .put("active", selected).put("bookmark", bookmark).put("id", id)
    override fun toString() = "SavedTabs(count=${pages.size})"

    companion object {
        internal fun restored(list: JSONArray?): List<SavedTabs> {
            if (list == null) return emptyList()
            return (0 until minOf(124, list.length())).mapNotNull { index ->
                try {
                    val item = list.getJSONObject(index)
                    val entries = item.getJSONArray("pages")
                    require(entries.length() in 1..24)
                    val pages = List(entries.length()) { i ->
                        val page = entries.getJSONObject(i)
                        SavedPage(page.getString("url"), page.getDouble("zoom").toFloat(), page.getInt("width"), page.getBoolean("desktop"))
                    }
                    val id = UUID.fromString(item.getString("id")).toString()
                    SavedTabs(item.getString("owner"), item.getString("title"), pages, item.getInt("active"),
                        item.getBoolean("bookmark"), id).also { it.checked() }
                } catch (_: Exception) { null }
            }.distinctBy { it.id }
        }
    }
}
