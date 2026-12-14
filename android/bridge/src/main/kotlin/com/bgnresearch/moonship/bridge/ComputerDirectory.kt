package com.bgnresearch.moonship.bridge

import java.net.InetAddress
import java.net.UnknownHostException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** The only fields that can leave the directory parser. A directory entry
 * is an address hint, never an account, host key or grant. */
class TailComputer internal constructor(
    val name: String, val address: String, val dns: String?, val system: String,
    val publishedSSH: Boolean, val source: Boolean,
) {
    private val key = tailKey(address)
    fun matches(host: String): Boolean {
        val value = host.removeSurrounding("[", "]").removeSuffix(".")
        return dns?.equals(value, ignoreCase = true) == true || key != null && key == tailKey(value)
    }

    override fun toString() = "TailComputer(source=$source)"
}

private fun tailKey(ip: String): String? {
    if (ip.isEmpty() || ip.length > 45) return null
    if (':' in ip) {
        if (ip.any { it !in "0123456789abcdefABCDEF:." }) return null
        val bytes = try { InetAddress.getByName(ip).address } catch (_: UnknownHostException) { return null }
        val prefix = intArrayOf(0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0)
        if (bytes.size != 16 || prefix.indices.any { bytes[it].toInt() and 255 != prefix[it] }) return null
        return bytes.base64()
    }
    val parts = ip.split('.')
    if (parts.size != 4 || parts[0] != "100" || parts[1].toIntOrNull() !in 64..127 ||
        parts.any { it.toIntOrNull() !in 0..255 || it.toInt().toString() != it }) return null
    return ip
}

private fun label(value: String?, limit: Int): String? =
    value?.takeIf { it.safeLabel(limit) && it.none { c ->
        c.code in 0x200b..0x200d || c.code == 0x2060 || c.code == 0xfeff || c.code == 0x00ad
    } }?.trim()?.takeIf(String::isNotEmpty)

private fun domain(value: String?): String? {
    val name = label(value, 254)?.removeSuffix(".") ?: return null
    return name.takeIf {
        it.length <= 253 && '.' in it && it.any(Char::isLetter) && it.split('.').all { part ->
            part.length in 1..63 && !part.startsWith('-') && !part.endsWith('-') &&
                part.all { c -> c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9' || c == '-' }
        }
    }
}

private val mobileSystems = setOf("ios", "tvos", "ipados", "watchos", "android")
private fun JSONObject.flag(field: String): Boolean? = if (isNull(field)) null
    else opt(field) as? Boolean ?: throw LinkException(Failure.Invalid)

private fun JSONObject.optional(field: String) = if (isNull(field)) null else text(field)

/** The SSH response and offline file are raw Tailscale reports. Direct uses
 * the smaller MoonshipLink array and must already have sanitized every row. */
object ComputerDirectory {
    const val MAXIMUM = 4 shl 20
    private const val MAX_PEERS = 2048
    private const val READ_STATUS = """for tool in "${'$'}HOME/.local/bin/tailscale" /opt/homebrew/bin/tailscale /usr/local/bin/tailscale /usr/bin/tailscale /Applications/Tailscale.app/Contents/MacOS/Tailscale; do
    if test -x "${'$'}tool"; then exec "${'$'}tool" status --json; fi
done
exit 127"""

    suspend fun through(ssh: SSH): List<TailComputer> {
        val raw = ssh.run(READ_STATUS, limit = MAXIMUM, millis = 7_000)
        return try { withContext(Dispatchers.Default) { parse(raw) } } finally { raw.fill(0) }
    }

    suspend fun through(direct: Direct): List<TailComputer> =
        direct.open(Capability.Directory).use { stream ->
            stream.exchange(6_000) { decode(readMessage()) }
        }

    private fun row(node: JSONObject, source: Boolean): TailComputer? {
        if (node.flag("Online") != true || node.flag("Expired") == true || node.flag("ShareeNode") == true ||
            node.flag("ExitNodeOption") == true && !node.isNull("Location")) return null
        val dns = domain(node.optional("DNSName"))
        if (dns?.endsWith(".mullvad.ts.net", ignoreCase = true) == true) return null
        val os = label(node.optional("OS"), 64).orEmpty()
        if (os.lowercase() in mobileSystems) return null
        val list = node.optJSONArray("TailscaleIPs") ?: return null
        if (list.length() !in 1..32) return null
        val addresses = List(list.length()) { list.opt(it) as? String ?: return null }
            .filter { tailKey(it) != null }
        val address = addresses.firstOrNull { ':' !in it } ?: addresses.firstOrNull() ?: return null
        val name = label(node.optional("HostName"), 255) ?: dns ?: address
        val keys = node.optJSONArray("sshHostKeys")
        val ssh = keys != null && keys.length() > 0 && (0 until keys.length()).any { keys.opt(it) is String }
        return TailComputer(name, address, dns, os, ssh, source)
    }

    fun parse(bytes: ByteArray): List<TailComputer> = validated {
        val root = boundedJson(bytes, MAXIMUM) as? JSONObject ?: throw LinkException(Failure.Invalid)
        verify(root.optional("BackendState")?.let { it == "Running" } != false, Failure.Offline)
        val own = root.optJSONObject("Self")
        val peers = root.optJSONObject("Peer")
        verify(own != null || peers != null)
        val seen = mutableSetOf<String>()
        val result = mutableListOf<TailComputer>()
        fun add(node: JSONObject, source: Boolean) {
            val item = try { row(node, source) } catch (_: LinkException) { null } ?: return
            if (seen.add(checkNotNull(tailKey(item.address)))) result += item
            verify(result.size <= MAX_PEERS, Failure.Overflow)
        }
        if (own != null) add(own, true)
        if (peers != null) for (key in peers.keys().asSequence().sorted()) peers.optJSONObject(key)?.let { add(it, false) }
        result.sortedWith(compareBy<TailComputer>({ !it.source }, { it.name.lowercase() }, { it.address }))
    }

    internal fun decode(bytes: ByteArray): List<TailComputer> = validated {
        val rows = boundedJson(bytes, 1 shl 20) as? JSONArray ?: throw LinkException(Failure.Invalid)
        verify(rows.length() <= MAX_PEERS, Failure.Overflow)
        val seen = mutableSetOf<String>()
        var source = false
        List(rows.length()) { i ->
            val node = rows.getJSONObject(i)
            val address = node.text("address")
            val key = tailKey(address) ?: throw LinkException(Failure.Invalid)
            val name = node.text("name")
            val system = node.text("system")
            val dns = node.optional("dns")
            verify(seen.add(key) && label(name, 255) == name &&
                (system.isEmpty() || label(system, 64) == system) && domain(dns) == dns)
            val own = node.flag("source") ?: throw LinkException(Failure.Invalid)
            verify(!own || !source)
            source = source || own
            TailComputer(name, address, dns, system,
                node.flag("publishedSSH") ?: throw LinkException(Failure.Invalid), own)
        }
    }
}
