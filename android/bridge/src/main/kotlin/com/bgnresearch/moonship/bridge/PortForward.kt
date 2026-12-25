package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.Closeable
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.util.UUID
import java.util.concurrent.Semaphore

private fun Closeable?.endRelay() {
    try { this?.close() } catch (_: IOException) { }
}

/** Each connection has one destination, authenticated before it relays
 * anything. Never infer an address from the HTTP request of a local app. */
class ForwardRoute internal constructor(
    val port: Int,
    val ipv6: Boolean,
    internal val identity: List<String>,
    val server: DevelopmentServer?,
    internal val ready: () -> Boolean,
    internal val connect: suspend () -> ForwardPipe,
) {
    internal fun matches(other: ForwardRoute) =
        port == other.port && ipv6 == other.ipv6 && identity == other.identity && server == other.server

    companion object {
        /** With [computer], the installation that proved itself there, a page that was opened over one way goes on over any other to the same one. */
        private fun whose(computer: String?, way: List<String>) = if (computer != null) listOf("computer", computer) else way

        fun ssh(ssh: SSH, remote: Int, ipv6: Boolean = false, computer: String? = null): ForwardRoute {
            verify(remote in 1..65535)
            val user = ssh.endpoint.user
            return ForwardRoute(remote, ipv6, whose(computer, listOf("ssh", ssh.pin, user)), null, { ssh.active }) {
                val channel = ssh.forward(if (ipv6) "::1" else "127.0.0.1", remote)
                ForwardPipe(channel, channel::finishWriting)
            }
        }

        /** The computer in between has it connected there. */
        fun through(way: Through, remote: Int, ipv6: Boolean = false, computer: String? = null): ForwardRoute {
            verify(remote in 1..65535)
            return ForwardRoute(remote, ipv6, whose(computer, way.identity), null, { way.active }) {
                val passage = way.web(remote)
                ForwardPipe(passage, passage::finishWriting)
            }
        }

        fun direct(direct: Direct, server: DevelopmentServer, computer: String? = null): ForwardRoute {
            verify(server.valid)
            val ticket = direct.ticket
            val serverPin = validated { ticket.json.getJSONObject("grant").text("server") }
            return ForwardRoute(server.port, server.ipv6, whose(computer, listOf("direct", serverPin, ticket.fingerprint)), server,
                { ticket.valid }) {
                val channel = direct.open(Capability.Browser, server.opening(), timeoutMillis = 6_000)
                ForwardPipe(PreviewFrames(channel)) { channel.write(ByteArray(4)) }
            }
        }
    }
}

internal class ForwardPipe(val channel: BytePipe, val end: () -> Unit)

/** Direct's reliable byte stream is framed in both directions.
 * A zero-length frame ends this direction and permits a final reply. */
internal class PreviewFrames(private val channel: BytePipe) : BytePipe {
    private val output = ByteBuffer.allocate(4 + 65536)
    private var remaining = 0
    private var ended = false

    override fun read(target: ByteArray, offset: Int, count: Int): Int {
        if (ended || count == 0) return 0
        if (remaining == 0) {
            remaining = ByteBuffer.wrap(channel.readExactly(4)).int
            verify(remaining in 0..65536, Failure.Overflow)
            if (remaining == 0) {
                ended = true
                return 0
            }
        }
        val n = channel.read(target, offset, minOf(remaining, count))
        verify(n > 0, Failure.Ended)
        remaining -= n
        return n
    }

    override fun write(bytes: ByteArray, offset: Int, count: Int) {
        var consumed = 0
        while (consumed < count) {
            val n = minOf(65536, count - consumed)
            output.clear()
            output.putInt(n).put(bytes, offset + consumed, n)
            channel.write(output.array(), 0, 4 + n)
            consumed += n
        }
    }

    override fun close() = channel.close()
}

/** A temporary, device-only TCP listener. A pause preserves the port but
 * drops every accepted connection. A resumed route can serve new sockets
 * only. Neither requests nor partial writes are stored for retry. */
class PortForward private constructor(
    private val socket: ServerSocket,
    initial: ForwardRoute,
    val recoverable: Boolean,
    private val graceMillis: Long,
    private val privateHttp: Boolean,
) : Closeable {
    private val scope = CoroutineScope(SupervisorJob() + workers)
    private val gate = Any()
    private val clients = mutableSetOf<Client>()
    private var current: ForwardRoute? = initial
    private val identity = initial.identity
    private var expiry: Job? = null
    private var suspendedAt = 0L
    private val finished = CompletableDeferred<Unit>()
    val id: String = UUID.randomUUID().toString()
    val localPort: Int = socket.localPort
    val localHost: String = if (privateHttp) UUID.randomUUID().toString().replace("-", "") + ".localhost" else "127.0.0.1"
    val remotePort = initial.port
    val ipv6 = initial.ipv6
    val server = initial.server
    val active get() = synchronized(gate) { current?.ready() == true && !socket.isClosed }
    val closed get() = socket.isClosed

    companion object {
        private val workers = Dispatchers.IO.limitedParallelism(144)
        private val slots = Semaphore(40)
        private val listeners = Semaphore(40)

        suspend fun start(
            route: ForwardRoute, local: Int = 0, recoverable: Boolean = false, privateHttp: Boolean = false,
        ) = listen(route, local, recoverable, privateHttp, 120_000)

        internal suspend fun listen(
            route: ForwardRoute, local: Int, recoverable: Boolean, privateHttp: Boolean, graceMillis: Long,
        ): PortForward {
            verify(local == 0 || local in 1024..65535)
            verify(route.ready(), Failure.Offline)
            verify(listeners.tryAcquire(), Failure.Overflow)
            var socket: ServerSocket? = null
            try {
                val listener = ServerSocket()
                socket = listener
                withContext(workers) {
                    listener.reuseAddress = false
                    listener.bind(InetSocketAddress(InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1)), local), 24)
                }
                verify(route.ready(), Failure.Offline)
                return PortForward(listener, route, recoverable, graceMillis, privateHttp).also { it.startAccepting() }
            } catch (error: Throwable) {
                socket.endRelay()
                listeners.release()
                if (error is java.net.BindException) throw LinkException(Failure.Conflict)
                throw error
            }
        }
    }

    suspend fun awaitClosed() { finished.await() }

    fun pause() {
        synchronized(gate) {
            if (closed || current == null) return
            if (!recoverable) return close()
            releaseClients()
            suspendedAt = System.nanoTime()
            expiry = scope.launch {
                delay(graceMillis)
                synchronized(gate) { if (current == null && expiry === coroutineContext[Job]) close() }
            }
        }
    }

    fun resume(route: ForwardRoute) {
        synchronized(gate) {
            if (current === route && active) return
            if (!recoverable || closed || current != null || expiry == null || !route.ready() ||
                (System.nanoTime() - suspendedAt) / 1_000_000 >= graceMillis || remotePort != route.port ||
                route.ipv6 != ipv6 || route.identity != identity ||
                // Only Direct tells which program it is. Where both ways did it has to be the same one.
                route.server != null && server != null && route.server != server
            ) {
                close()
                throw LinkException(Failure.Conflict)
            }
            expiry?.cancel()
            expiry = null
            current = route
        }
    }

    /** A verified replacement serves new clients only. In-flight channels
     * stay on the authenticated transport that opened them. */
    fun replace(original: ForwardRoute, route: ForwardRoute): Boolean = synchronized(gate) {
        if (!recoverable || closed || current !== original || !original.matches(route) || !route.ready()) false
        else {
            current = route
            true
        }
    }

    private fun releaseClients() {
        current = null
        for (client in clients.toList()) client.stop()
        clients.clear()
    }

    override fun close() {
        synchronized(gate) {
            if (finished.isCompleted) return
            expiry?.cancel()
            expiry = null
            releaseClients()
            socket.endRelay()
            scope.cancel()
            listeners.release()
            finished.complete(Unit)
        }
    }

    private fun startAccepting() {
        scope.launch {
            try {
                while (!closed) {
                    val client = socket.accept()
                    synchronized(gate) {
                        val route = current
                        if (route == null || !route.ready() || !client.inetAddress.isLoopbackAddress ||
                            clients.size >= 20 || !slots.tryAcquire()
                        ) {
                            client.endRelay()
                        } else {
                            val relay = Client(client)
                            clients.add(relay)
                            relay.start(route)
                        }
                    }
                }
            } catch (_: IOException) {
                // A listener is closed to wake its blocked accept call.
            } finally {
                close()
            }
        }
    }

    private inner class Client(private val socket: Socket) {
        private var job: Job? = null
        private var remote: ForwardPipe? = null

        fun start(route: ForwardRoute) {
            job = scope.launch {
                try {
                    socket.tcpNoDelay = true
                    val header = if (privateHttp) authorizeHttp() else null
                    val opened = route.connect()
                    synchronized(gate) {
                        if (socket.isClosed || this@Client !in clients || !route.ready()) {
                            opened.channel.close()
                            return@launch
                        }
                        remote = opened
                    }
                    if (header != null) opened.channel.write(header)
                    relay(opened)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: IOException) {
                    // Terminate this connection without replaying its body.
                }
            }.also { task ->
                task.invokeOnCompletion {
                    synchronized(gate) {
                        clients.remove(this@Client)
                        closeSockets()
                    }
                    slots.release()
                }
            }
        }

        /** Require an unguessable per-preview localhost origin before
         * opening the remote channel. No equivalent check is possible on
         * opaque TLS or a user-created general TCP forward. */
        private fun authorizeHttp(): ByteArray {
            socket.soTimeout = 4_000
            val input = socket.getInputStream()
            val bytes = ByteArray(32 shl 10)
            var used = 0
            var match = 0
            val end = "\r\n\r\n".toByteArray()
            while (used < bytes.size) {
                val n = input.read(bytes, used, bytes.size - used)
                verify(n > 0, Failure.Ended)
                val start = used
                used += n
                for (i in start until used) {
                    match = when (bytes[i]) {
                        end[match] -> match + 1
                        end[0] -> 1
                        else -> 0
                    }
                    if (match == 4) {
                        val header = String(bytes, 0, i + 1, Charsets.ISO_8859_1)
                        val host = header.split("\r\n").drop(1)
                            .singleOrNull { it.substringBefore(':').equals("Host", ignoreCase = true) }
                        verify(host?.substringAfter(':')?.trim()?.lowercase() == "$localHost:$localPort", Failure.Denied)
                        socket.soTimeout = 0
                        return bytes.copyOf(used)
                    }
                }
            }
            throw LinkException(Failure.Overflow)
        }

        private fun closeSockets() {
            socket.endRelay()
            remote?.channel.endRelay()
        }

        fun stop() {
            closeSockets()
            job?.cancel()
        }

        private suspend fun relay(link: ForwardPipe) = coroutineScope {
            val first = CompletableDeferred<Unit>()
            val ends = listOf(launch {
                try {
                    val input = socket.getInputStream()
                    val bytes = ByteArray(32 shl 10)
                    while (true) {
                        val n = input.read(bytes)
                        if (n < 0) break
                        if (n > 0) link.channel.write(bytes, 0, n)
                    }
                    link.end()
                } catch (error: IOException) {
                    closeSockets()
                    throw error
                } finally {
                    first.complete(Unit)
                }
            }, launch {
                try {
                    val output = socket.getOutputStream()
                    val bytes = ByteArray(32 shl 10)
                    while (true) {
                        val n = link.channel.read(bytes)
                        if (n == 0) break
                        output.write(bytes, 0, n)
                    }
                    socket.shutdownOutput()
                } catch (error: IOException) {
                    closeSockets()
                    throw error
                } finally {
                    first.complete(Unit)
                }
            })
            try {
                first.await()
                withTimeoutOrNull(8_000) { ends.forEach { it.join() } }
            } finally {
                closeSockets()
            }
        }
    }
}
