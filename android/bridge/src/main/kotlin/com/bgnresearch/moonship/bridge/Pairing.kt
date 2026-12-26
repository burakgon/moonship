package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import org.json.JSONTokener
import java.io.IOException
import java.net.Inet6Address
import java.net.InetAddress
import java.security.MessageDigest
import java.util.Base64

/** Stable error categories cross JNI. Never put a password or a command in an error. */
enum class Failure {
    Invalid, Incompatible, Offline, Ended, Timeout, Overflow, Denied, Identity,
    Expired, Authentication, HostKey, Keeper, Installation, BadKey, Proxy, Channel,
    Unsupported, Remote, Conflict, FileChanged, CannotRead, CannotWrite, NotFound,
    /** Nothing answers at the place that the computer was to connect to. */
    Silent,
    /** The computer in between opened no way to the one behind it: [LinkException.detail] is its sentence for a person. */
    Refused,
    /** The computer no longer knows this phone: it was removed there. */
    Forgotten,
}

class LinkException(
    val failure: Failure,
    val detail: String? = null,
    val fingerprint: String? = null,
) : IOException(failure.name)

internal fun verify(test: Boolean, failure: Failure = Failure.Invalid) {
    if (!test) throw LinkException(failure)
}

internal inline fun <T> validated(block: () -> T): T = try {
    block()
} catch (_: JSONException) {
    throw LinkException(Failure.Invalid)
} catch (_: IllegalArgumentException) {
    throw LinkException(Failure.Invalid)
} catch (_: java.nio.charset.CharacterCodingException) {
    throw LinkException(Failure.Invalid)
}

fun ByteArray.base64(): String = Base64.getEncoder().encodeToString(this)
fun String.fromBase64(): ByteArray = validated { Base64.getDecoder().decode(this) }
fun ByteArray.sha256(): ByteArray = MessageDigest.getInstance("SHA-256").digest(this)

internal fun JSONObject.text(name: String) = get(name) as? String ?: throw LinkException(Failure.Invalid)
internal fun JSONObject.number(name: String): Long = when (val n = get(name)) {
    is Int -> n.toLong()
    is Long -> n
    else -> throw LinkException(Failure.Invalid)
}

// Android's JSONTokener recurses through containers and accepts comments and
// single quotes. Bound nesting and reject those extensions on external files
// and QR cards before handing them to either the Android or JVM decoder.
internal fun boundedJson(bytes: ByteArray, maximum: Int): Any {
    verify(bytes.size <= maximum, Failure.Overflow)
    val text = bytes.decodeToString(throwOnInvalidSequence = true)
    var depth = 0
    var separators = 0
    var quote = false
    var escape = false
    for (c in text) {
        if (quote) {
            if (escape) escape = false
            else if (c == '\\') escape = true
            else if (c == '"') quote = false
            else verify(c.code >= 32)
        } else when (c) {
            '"' -> quote = true
            '[', '{' -> verify(++depth <= 48, Failure.Overflow)
            ']', '}' -> verify(--depth >= 0)
            ',', ':' -> verify(++separators <= 320_000, Failure.Overflow)
            '/', '#', '\'', '\u0000', '\\' -> throw LinkException(Failure.Invalid)
            else -> Unit
        }
    }
    verify(depth == 0 && !quote)
    val input = JSONTokener(text)
    val result = input.nextValue()
    verify(input.nextClean() == '\u0000')
    return result
}

internal fun String.safeLabel(maximum: Int = 128): Boolean =
    isNotBlank() && toByteArray().size <= maximum && none {
        it.isISOControl() || it.code == 0x061c || it.code in 0x200e..0x200f ||
            it.code in 0x2028..0x202e || it.code in 0x2066..0x2069 || it == '\ufffd'
    }

private fun ipv6(host: String): Boolean {
    // Restrict the input to a numerical literal before using the parser.
    // Reading a pairing card must not perform a DNS lookup.
    if (':' !in host || host.any { it !in "0123456789abcdefABCDEF:." }) return false
    return try {
        InetAddress.getByName(host) is Inet6Address
    } catch (_: java.net.UnknownHostException) {
        false
    }
}

private fun unicast(host: String): Boolean {
    if (ipv6(host)) {
        val address = InetAddress.getByName(host)
        return !address.isMulticastAddress && !address.isAnyLocalAddress
    }
    val parts = host.split('.')
    return parts.size == 4 && parts.all { it.toIntOrNull() in 0..255 && it.toInt().toString() == it } &&
        parts.first().toInt() in 1..223
}

fun validAddress(host: String): Boolean {
    if (!host.safeLabel(255) || host.any { it.isWhitespace() || it in "/@?#%\\" }) return false
    if (host.any { it in "[]:" }) return ipv6(host.removeSurrounding("[", "]"))
    return true
}

fun validFingerprint(pin: String): Boolean {
    if (!pin.startsWith("SHA256:") || pin.length != 50) return false
    val raw = pin.drop(7)
    return try {
        val bytes = Base64.getDecoder().decode(raw)
        bytes.size == 32 && bytes.base64().trimEnd('=') == raw
    } catch (_: IllegalArgumentException) {
        false
    }
}

data class Endpoint(
    val host: String,
    val user: String,
    val port: Int = 22,
    val fingerprints: List<String> = emptyList(),
) {
    val networkHost get() = host.removeSurrounding("[", "]")
    val authority get() = (if (':' in networkHost) "[$networkHost]" else networkHost) +
        if (port == 22) "" else ":$port"
    val account get() = "$user@$authority"
    val valid get() = validAddress(host) && port in 1..65535 && user.safeLabel() &&
        user.none { it.isWhitespace() || it in "/@" } && fingerprints.size <= 12 &&
        fingerprints.distinct().size == fingerprints.size && fingerprints.all(::validFingerprint)

    val directLabelValid get() = validAddress(host) && port == 22 && fingerprints.isEmpty() && user.safeLabel()

    fun toJson(): JSONObject = JSONObject().put("host", host).put("user", user).put("port", port)
        .put("fingerprints", JSONArray(fingerprints))

    companion object {
        fun parse(json: JSONObject, directLabel: Boolean = false): Endpoint = validated {
            val pins = json.getJSONArray("fingerprints")
            verify(pins.length() <= 12)
            val port = json.number("port")
            verify(port in 1..65535L)
            Endpoint(
                json.text("host"), json.text("user"), port.toInt(),
                List(pins.length()) { pins.get(it) as? String ?: throw LinkException(Failure.Invalid) },
            ).also { verify(it.valid || (directLabel && it.directLabelValid)) }
        }
    }
}

sealed interface ConnectionCard {
    val name: String
    val endpoint: Endpoint
    val alternate: String

    data class SSH(
        override val name: String,
        override val endpoint: Endpoint,
        override val alternate: String,
    ) : ConnectionCard

    class Direct internal constructor(
        override val name: String,
        override val endpoint: Endpoint,
        override val alternate: String,
        val expires: Long,
        val port: Int,
        internal val invitation: JSONObject,
    ) : ConnectionCard

    companion object {
        const val LIMIT = 8192
        fun parse(bytes: ByteArray, now: Long = System.currentTimeMillis() / 1000): ConnectionCard = validated {
            verify(bytes.size in 1 until LIMIT)
            val json = boundedJson(bytes, LIMIT) as? JSONObject ?: throw LinkException(Failure.Invalid)
            val name = json.text("name")
            verify(name.safeLabel())
            val alternate = if (json.isNull("alternate")) "" else json.text("alternate")
            when (json.number("version")) {
                1L -> {
                    val endpoint = Endpoint.parse(json.getJSONObject("endpoint"))
                    verify(endpoint.fingerprints.isNotEmpty())
                    verify(alternate.isEmpty() || endpoint.copy(host = alternate).valid)
                    SSH(name, endpoint, alternate)
                }
                2L -> {
                    val host = json.text("host")
                    val user = json.text("user")
                    val port = json.number("port")
                    val expires = json.number("expires")
                    verify(unicast(host) && user.safeLabel() && port in 1..65535L)
                    verify(json.isNull("alternate") || (unicast(alternate) && alternate != host))
                    verify(json.text("server").fromBase64().size == 32)
                    verify(json.text("nonce").fromBase64().size == 32)
                    verify(expires > now && expires <= now + 180, Failure.Expired)
                    // Reconstruct from displayed values. Ignore unrelated fields and
                    // alternate case spellings before crossing the JSON boundary.
                    val offer = JSONObject().put("version", 2).put("name", name).put("user", user)
                        .put("host", host).put("port", port).put("expires", expires)
                        .put("server", json.text("server")).put("nonce", json.text("nonce"))
                    if (alternate.isNotEmpty()) offer.put("alternate", alternate)
                    Direct(name, Endpoint(host, user), alternate, expires, port.toInt(), offer)
                }
                else -> throw LinkException(Failure.Invalid)
            }
        }
    }
}

/** Only pass storage() to the phone's device-bound encrypted vault. */
class Credential private constructor(internal val json: JSONObject) {
    val isKey get() = json.has("key")
    fun storage(): String = json.toString()

    companion object {
        fun password(value: String) = Credential(JSONObject().put("password", value))
        fun key(pem: ByteArray, passphrase: String = ""): Credential {
            verify(pem.size in 1..(128 shl 10), Failure.BadKey)
            return Credential(JSONObject().put("key", pem.base64()).put("passphrase", passphrase))
        }
        fun restored(text: String) = validated { Credential(JSONObject(text)) }
    }
}

class Ticket private constructor(internal val json: JSONObject) {
    private val grant = json.getJSONObject("grant")
    val expires = grant.number("expires")
    val port = grant.number("port").toInt()
    val fingerprint = grant.text("certificate").fromBase64().sha256().base64()
    val valid get() = expires > System.currentTimeMillis() / 1000
    fun storage(): String = json.toString()

    companion object {
        fun restored(text: String) = validated { Ticket(JSONObject(text)) }
    }
}

enum class ProxyKind { SOCKS5, HTTP, HTTPS }

class NetworkProxy(
    val kind: ProxyKind,
    val host: String,
    val port: Int,
    val username: String = "",
    val password: String = "",
) {
    val valid get() = validAddress(host) && port in 1..65535 &&
        (password.isEmpty() || username.isNotEmpty()) &&
        (username + password).none(Char::isISOControl) &&
        username.toByteArray().size <= 255 && password.toByteArray().size <= 255

    internal fun json() = JSONObject().put("kind", kind.name)
        .put("host", host.removeSurrounding("[", "]")).put("port", port)
        .put("username", username).put("password", password)
}
