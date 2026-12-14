package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer

/** Metadata for an explicit preview. The server cannot supply a hostname. */
data class DevelopmentServer(val port: Int, val runtime: String, val ipv6: Boolean = false) {
    val valid get() = port in 1024..65535 && runtime in runtimes.values
    val address get() = (if (ipv6) "[::1]" else "localhost") + ":$port"

    internal fun opening(): ByteArray {
        verify(valid)
        val data = JSONObject().put("port", port).put("runtime", runtime).put("ipv6", ipv6).toString()
        return linkMessage(data)
    }

    companion object {
        private val runtimes = mapOf(
            "node" to "Node.js", "nodejs" to "Node.js", "npm" to "Node.js", "vite" to "Vite", "next-serv" to "Next.js",
            "bun" to "Bun", "deno" to "Deno", "python" to "Python", "ruby" to "Ruby", "puma" to "Ruby", "php" to "PHP",
            "java" to "Java", "dotnet" to ".NET", "nginx" to "nginx", "uvicorn" to "Uvicorn", "gunicorn" to "Gunicorn",
            "caddy" to "Caddy", "flask" to "Flask", "hugo" to "Hugo", "jekyll" to "Jekyll", "parcel" to "Parcel",
            "swift" to "Swift", "vapor" to "Vapor", "rails" to "Rails", "webpack" to "webpack", "http-serv" to "http-server",
            "httpd" to "Apache", "rackup" to "Rack", "mix" to "Elixir", "elixir" to "Elixir", "beam.smp" to "Elixir",
        )
        private val versioned = Regex("""(python|php|ruby)[0-9.]*""")
        private val loopback = setOf("*", "0.0.0.0", "127.0.0.1", "[::]", "[::1]")

        /** lsof selected this account's TCP listeners. Retain no PID,
         * command line, filesystem path, foreign address or unknown program. */
        fun parse(bytes: ByteArray): List<DevelopmentServer> {
            verify(bytes.size <= 256 shl 10, Failure.Overflow)
            var runtime: String? = null
            var ipv6 = false
            val result = mutableMapOf<Int, DevelopmentServer>()
            for (row in bytes.decodeToString().lineSequence()) {
                if (row.length !in 2..128) {
                    when (row.firstOrNull()) {
                        'p', 'c' -> runtime = null
                        't' -> ipv6 = false
                    }
                    continue
                }
                val value = row.drop(1)
                when (row.first()) {
                    'p' -> { runtime = null; ipv6 = false }
                    'c' -> {
                        val name = value.lowercase()
                        runtime = runtimes[name] ?: versioned.matchEntire(name)?.groupValues?.get(1)?.let(runtimes::get)
                    }
                    't' -> ipv6 = value == "IPv6"
                    'n' -> {
                        val host = value.substringBeforeLast(':')
                        val raw = value.substringAfterLast(':')
                        if (raw.any { it !in '0'..'9' }) continue
                        val port = raw.toIntOrNull() ?: continue
                        if (runtime == null || host !in loopback || port !in 1024..65535) continue
                        val v6 = host.startsWith('[') || (host == "*" && ipv6)
                        if (!v6 || port !in result) result[port] = DevelopmentServer(port, runtime, v6)
                    }
                }
            }
            return result.values.sortedBy { it.port }.take(128)
        }

        internal fun decode(bytes: ByteArray): List<DevelopmentServer> = validated {
            verify(bytes.size <= 65536, Failure.Overflow)
            val items = JSONArray(bytes.decodeToString(throwOnInvalidSequence = true))
            verify(items.length() <= 128)
            val ports = mutableSetOf<Int>()
            List(items.length()) { index ->
                val item = items.getJSONObject(index)
                val port = item.number("port")
                val family = item.get("ipv6") as? Boolean ?: throw LinkException(Failure.Invalid)
                verify(port in 1024..65535 && ports.add(port.toInt()))
                DevelopmentServer(port.toInt(), item.text("runtime"), family).also { verify(it.valid) }
            }.sortedBy { it.port }
        }
    }
}

/** Length-prefixed JSON opening defined by MoonshipLink. */
internal fun linkMessage(text: String): ByteArray {
    val bytes = text.toByteArray()
    verify(bytes.size in 1..(1 shl 20), Failure.Overflow)
    return ByteBuffer.allocate(4 + bytes.size).putInt(bytes.size).put(bytes).array()
}

private const val inventory = """for tool in /usr/sbin/lsof /usr/bin/lsof /sbin/lsof; do
  if test -x "${'$'}tool"; then
    "${'$'}tool" -nP -a -u "${'$'}(id -u)" -iTCP -sTCP:LISTEN -Fpcnt
    status=${'$'}?
    test "${'$'}status" = 1 && exit 0
    exit "${'$'}status"
  fi
done
exit 127"""

suspend fun SSH.developmentServers(): List<DevelopmentServer> =
    DevelopmentServer.parse(run(inventory, limit = 256 shl 10, millis = 6_000))

suspend fun Direct.developmentServers(): List<DevelopmentServer> = open(Capability.Servers).use { stream ->
    stream.exchange(6_000) { DevelopmentServer.decode(readMessage(65536)) }
}
