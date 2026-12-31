package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.nio.ByteBuffer
import java.security.SecureRandom
import java.util.concurrent.atomic.AtomicInteger

class SSH private constructor(internal val handle: Handle, val endpoint: Endpoint, val pin: String) : Closeable {
    val active get() = handle.active
    private val channels = AtomicInteger()
    val hasSingleChannel get() = active && channels.get() == 1
    /** How many channels it carries now, with those that are being opened. */
    val carries get() = channels.get()

    companion object {
        private fun login(
            endpoint: Endpoint,
            credentials: Credential?,
            proxy: NetworkProxy?,
            jump: SSH?,
        ): JSONObject {
            verify(endpoint.valid && (proxy == null || proxy.valid) && (proxy == null || jump == null))
            return operation(if (credentials == null) "probe" else "ssh")
                .put("host", endpoint.networkHost).put("port", endpoint.port).put("user", endpoint.user)
                .put("pins", JSONArray(endpoint.fingerprints))
                .put("credentials", credentials?.json).put("proxy", proxy?.json()).put("parent", jump?.handle?.id)
        }

        /** A probe stops key exchange without ever providing a login credential. */
        suspend fun fingerprint(endpoint: Endpoint, proxy: NetworkProxy? = null, jump: SSH? = null): String =
            Handle().use { h ->
                val fields = login(endpoint, null, proxy, jump).put("timeout", 8_000)
                h.timed(8_200) { h.call(fields).getString("fingerprint").also { verify(validFingerprint(it)) } }
            }

        suspend fun connect(
            endpoint: Endpoint,
            credentials: Credential,
            proxy: NetworkProxy? = null,
            jump: SSH? = null,
            timeoutMillis: Long = 12_000,
        ): SSH {
            verify(endpoint.fingerprints.isNotEmpty(), Failure.HostKey)
            return openHandle(login(endpoint, credentials, proxy, jump), timeoutMillis) { handle, response ->
                val fingerprint = response.getString("fingerprint")
                verify(fingerprint in endpoint.fingerprints, Failure.Identity)
                SSH(handle, endpoint, fingerprint)
            }
        }

        suspend fun generateKey(): Pair<Credential, String> = Handle().use { h ->
            h.timed(5_000) {
                val reply = h.call(operation("key"))
                Credential.key(reply.getString("key").fromBase64()) to reply.getString("public")
            }
        }

        suspend fun publicKey(key: Credential): String = Handle().use { h ->
            h.timed(5_000) { h.call(operation("public").put("credentials", key.json)).getString("public") }
        }
    }

    private suspend fun open(message: JSONObject, millis: Long = 10_000): Channel {
        verify(active, Failure.Offline)
        // Include an in-flight open so a route change cannot close a
        // healthy login while its first file or tunnel channel is starting.
        channels.incrementAndGet()
        return openHandle(message.put("parent", handle.id), millis, { channels.decrementAndGet() }) { child, _ ->
            Channel(child)
        }
    }

    suspend fun check(millis: Long = 5_000) {
        handle.timed(millis) { handle.call(operation("check")) }
    }

    /** With [told] the last that the command says on its standard error is kept: it is meant for a person. */
    suspend fun exec(command: String, millis: Long = 10_000, told: Boolean = false) =
        open(operation("exec").put("command", command).put("told", told), millis)

    suspend fun shell(columns: Int, rows: Int, command: String = "") =
        open(operation("pty").put("columns", columns).put("rows", rows).put("command", command))

    suspend fun files() = open(operation("sftp"))

    /** Has the computer connect to a name or an address as it knows it: [Failure.NotFound] where it knows no such name, [Failure.Silent] where nothing answers there. */
    suspend fun forward(host: String, port: Int, millis: Long = 10_000) =
        open(operation("forward").put("host", host.removeSurrounding("[", "]")).put("port", port), millis)

    /** No retry. Request data travels on stdin, never in the argument vector. */
    suspend fun run(
        command: String,
        input: ByteArray = byteArrayOf(),
        limit: Int = 1 shl 20,
        millis: Long = 15_000,
    ): ByteArray = withTimeoutOrNull(millis) {
        exec(command, minOf(millis, 10_000)).use { stream ->
            coroutineScope {
                val sending = async {
                    stream.handle.onIO {
                        stream.write(input)
                        stream.finishWriting()
                    }
                }
                val bytes = stream.handle.onIO {
                    val out = ByteArrayOutputStream()
                    val work = ByteArray(minOf(64 shl 10, maxOf(512, limit)))
                    while (true) {
                        val count = stream.read(work)
                        if (count == 0) break
                        verify(count <= limit - out.size(), Failure.Overflow)
                        out.write(work, 0, count)
                    }
                    verify(stream.exitCode() == 0, Failure.Remote)
                    out.toByteArray()
                }
                sending.await()
                bytes
            }
        }
    } ?: throw LinkException(Failure.Timeout)

    override fun close() = handle.close()
}

enum class Capability(val code: Int) {
    Terminal(1), Latency(2), Directory(3), Displays(4), Video(5), Input(6),
    /** One of the servers that [Servers] lists, for a phone that knows no [Reach]. */
    Browser(7),
    Resume(8), Servers(9), Files(11),
    /** Who this phone is, and what it reaches through the computer. */
    Network(12),
    /** The way to another computer that this one is connected with. */
    Through(13),
    /** The way from the computer to a name or an address, for what a page loads. */
    Reach(14),
    /** The computer's simulators and emulators ([DeviceLine]). */
    Devices(17),
}

/** What opens the channels of a computer that knows this phone by its key, so that nobody signs in: the [road] to it, or Moonship Direct at the address [host]. */
class Direct private constructor(
    /** None by the road, which finds the computer wherever it is. */
    val host: String,
    val ticket: Ticket?,
    val road: RoadWay?,
    private val quiet: Boolean = false,
) {
    constructor(host: String, ticket: Ticket) : this(host, ticket, null)
    constructor(road: RoadWay) : this("", null, road)

    /** The same for an app that is out of sight and only listens: over the road the two sides say seldom then that they are there, for each word wakes the phone. */
    fun quietly() = Direct(host, ticket, road, quiet = true)

    /** Which leave lets this phone in: the same at every address. */
    val mark: String get() = road?.id ?: ticket?.fingerprint.orEmpty()
    val valid: Boolean get() = road != null || ticket?.valid == true
    /** The same way to the same computer. */
    fun same(other: Direct) = host == other.host && mark == other.mark

    suspend fun open(
        channel: Capability,
        opening: ByteArray = byteArrayOf(),
        timeoutMillis: Long = 3_000,
        blocks: Boolean = false,
    ): Channel {
        if (road != null) return Road.open(road, channel, opening, timeoutMillis, quiet)
        val ticket = ticket?.takeIf { it.valid } ?: throw LinkException(Failure.Expired)
        val request = operation("direct").put("host", host.removeSurrounding("[", "]"))
            .put("ticket", ticket.json).put("channel", channel.code).put("opening", opening.base64()).put("blocks", blocks)
        return openHandle(request, timeoutMillis) { handle, reply -> Channel(handle, reply.getString("alpn")) }
    }

    suspend fun ping(): Double {
        val challenge = ByteArray(8).apply { SecureRandom().nextBytes(this) }
        return open(Capability.Latency, timeoutMillis = 2_000).use { stream ->
            stream.exchange(2_000) {
                val start = System.nanoTime()
                write(challenge)
                verify(readExactly(8).contentEquals(challenge))
                (System.nanoTime() - start) / 1e6
            }
        }
    }

    companion object {
        private const val HELPER =
            """exec "$(if [ -x /Applications/Moonship.app/Contents/Helpers/moonship-direct ]; then printf '%s' /Applications/Moonship.app/Contents/Helpers/moonship-direct; else printf '%s' "${ '$' }HOME/Applications/Moonship.app/Contents/Helpers/moonship-direct"; fi)" """

        /** Asks the computer of this [card] to let this phone in, by the secret half of the [key] that the phone has for all of them. A person compares the digits that
         * both [show]. */
        suspend fun pair(card: ConnectionCard.Direct, key: String, show: suspend (String) -> Unit): Pair<Ticket, String> {
            val message = operation("pair").put("invitation", card.invitation).put("key", key)
            return openHandle(message, 7_000) { handle, response ->
                handle.use {
                    show(response.getString("code"))
                    val remaining = card.expires * 1_000L - System.currentTimeMillis()
                    verify(remaining > 0, Failure.Expired)
                    val approved = handle.timed(remaining + 4_000) { handle.call(operation("approve")) }
                    val ticket = Ticket.restored(approved.getJSONObject("ticket").toString())
                    ticket to approved.getString("installation")
                }
            }
        }

        /** The key by which the phone is known to every computer that lets it in itself: the secret half in Base64, which only the phone's encrypted vault may hold, and
         * the public one as a computer is told it. */
        suspend fun generateKey(): Pair<String, String> = Handle().use { handle ->
            handle.timed(4_000) { handle.call(operation("directKey")).let { it.getString("key") to it.getString("public") } }
        }

        /** Only call after verifying the SSH identity, installation and account. [secret] and [public] are the halves of the phone's key. */
        suspend fun enroll(ssh: SSH, secret: String, public: String, automatic: Boolean): Ticket = Handle().use { handle ->
            val action = if (automatic) "pair-if-running" else "authorize"
            val raw = ssh.run("$HELPER$action '$public'", limit = 16 shl 10, millis = 8_000)
            val ticket = validated { JSONObject().put("grant", JSONObject(String(raw, Charsets.UTF_8))).put("key", secret) }
            handle.timed(2_000) { handle.call(operation("validate").put("ticket", ticket)) }
            Ticket.restored(ticket.toString())
        }

        suspend fun revoke(ssh: SSH, ticket: Ticket) {
            ssh.run("${HELPER}revoke '${ticket.fingerprint}'", limit = 1024, millis = 8_000)
        }
    }
}

fun BytePipe.writeMessage(bytes: ByteArray) {
    verify(bytes.size in 1..(1 shl 20), Failure.Overflow)
    write(ByteBuffer.allocate(4 + bytes.size).putInt(bytes.size).put(bytes).array())
}

fun BytePipe.readMessage(maximum: Int = 1 shl 20): ByteArray {
    val length = ByteBuffer.wrap(readExactly(4)).int
    verify(length in 1..minOf(maximum, 16 shl 20), Failure.Overflow)
    return readExactly(length)
}

object Desktop {
    private const val SHELL =
        """/bin/sh -c 'for p in /Applications/Moonship.app/Contents/MacOS/moonship "${ '$' }HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "${ '$' }p"; then exec "${ '$' }p" "$@"; fi; done; exec moonship "$@"' moonship """

    private const val PREFIX = "exec $SHELL"

    /** The computer's end of the wire. It does what is a person's alone only for one who says how many of those requests they judge (`bridge::GATES` there): all of them,
     * for no program runs here that could ask in a person's name. A Moonship of before does not know the word. */
    const val BRIDGE = "exec /usr/bin/env MOONSHIP_BRIDGE_GATES=5 ${SHELL}bridge serve"
    const val BROWSER = PREFIX + "browser status"
    const val SKILL = PREFIX + "skill status"
    const val DEVICES = PREFIX + "bridge devices"
    internal fun command(arguments: String) = PREFIX + arguments
}
