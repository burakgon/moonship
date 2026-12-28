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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.Closeable
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.BindException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket

/** Why a page got nothing from a place, with what the computer in between [said] where that is all there is to tell. */
data class PageTrouble(val why: Why, val said: String = "") {
    enum class Why {
        /** The computer is not connected now. */
        Away,
        /** Its Moonship, or that of the computer in between, is from before this. */
        Older,
        /** This phone may open no web pages there. */
        Denied,
        /** The computer lets nobody who signs in there connect to anything from it. */
        Closed,
        /** The name leads nowhere there. */
        Unknown,
        /** Nothing answers there. */
        Silent,
        Said,
    }

    /** How SOCKS says it: not allowed, no way there, no such place, or nothing there. */
    internal val word get() = when (why) {
        Why.Denied, Why.Older, Why.Closed -> 2
        Why.Away -> 3
        Why.Unknown -> 4
        Why.Silent, Why.Said -> 5
    }

    internal companion object {
        fun of(error: Throwable): PageTrouble {
            val known = error as? LinkException
            return when (known?.failure) {
                Failure.NotFound, Failure.Invalid -> PageTrouble(Why.Unknown)
                Failure.Silent, Failure.Timeout -> PageTrouble(Why.Silent)
                Failure.Denied -> PageTrouble(Why.Denied)
                Failure.Channel -> PageTrouble(Why.Closed)
                Failure.Unsupported -> PageTrouble(Why.Older)
                Failure.Refused -> known.detail.orEmpty().let { said ->
                    // One that is older than the question says so, or how the command goes instead.
                    if (said.startsWith("Update Moonship on ") || "is how a phone reaches" in said) PageTrouble(Why.Older)
                    else if (said.isEmpty()) PageTrouble(Why.Silent) else PageTrouble(Why.Said, said)
                }
                else -> PageTrouble(Why.Away)
            }
        }
    }
}

/** A port of this phone's own address, behind which a computer is: what comes in goes out from there, by the way that leads to it at that moment.
 *
 * A web view is told of one by which all its pages load ([forPages]); the browser of the phone finds one where a sign-in comes back to the computer ([leadTo]). Which
 * way there is, is asked for each connection, and none is begun anew once a byte of it has gone. */
class PageDoor private constructor(
    private val listeners: List<ServerSocket>,
    /** Where all of them go, or null where each says so itself. */
    private val only: FarPlace?,
    /** What the browser of the phone shows where [only] is not reached. */
    private val sorry: (PageTrouble) -> String,
    /** Whether the connection from one port of this phone to the other may come in. */
    private val may: (Int, Int) -> Boolean,
    /** Waits for the computer to be there, or throws [Failure.Offline]. */
    private val way: suspend () -> PageWay,
) : Closeable {
    val port: Int = listeners.first().localPort
    private val scope = CoroutineScope(SupervisorJob() + workers)
    private val gate = Any()
    private val clients = mutableSetOf<Client>()
    private val troubles = object : LinkedHashMap<String, PageTrouble>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, PageTrouble>) = size > 200
    }
    private val line = Mutex()
    private var opening = 0
    private var closed = false
    private var answered = false
    private var moved = now()

    init { listeners.forEach(::accept) }

    /** It has brought an answer, and nothing moves there for [millis]. */
    fun rests(millis: Long) = synchronized(gate) { answered && opening == 0 && now() - moved >= millis }

    /** Why the last connection to a place did not come to be, where that is known. */
    fun trouble(host: String, port: Int): PageTrouble? = synchronized(gate) { troubles[key(host, port)] }

    override fun close() {
        val left = synchronized(gate) {
            closed = true
            clients.toList()
        }
        listeners.forEach { it.quietly() }
        left.forEach(Client::stop)
        scope.cancel()
    }

    private fun accept(listener: ServerSocket) {
        scope.launch {
            try {
                while (true) {
                    val client = Client(listener.accept())
                    if (synchronized(gate) { !closed && clients.size < CROWD && clients.add(client) }) client.start() else client.stop()
                }
            } catch (_: IOException) {
                // It was closed, which is how this wait ends.
            }
        }
    }

    /** Opens the way to a place by whatever leads to the computer now. A web view waits for thirty seconds, and is told why before that. */
    private suspend fun open(place: FarPlace): PagePipe {
        if (!place.valid) throw LinkException(Failure.NotFound)
        var made: PagePipe? = null
        var away = true
        val opened = try {
            withTimeoutOrNull(28_000) {
                var again = true
                while (made == null) {
                    away = true
                    val way = way()
                    away = false
                    try { inTurn(way) { made = way.open(place) } } catch (error: LinkException) {
                        // Nothing of the page has gone yet: where it was the way that broke, there may be another one now.
                        if (!again || way.active()) throw error
                        again = false
                    }
                }
                made
            }
        } catch (left: CancellationException) {
            made?.quietly()
            throw left
        }
        if (opened == null) made?.quietly()
        return opened ?: throw LinkException(if (away) Failure.Offline else Failure.Timeout)
    }

    /** A web view keeps connections open that it does not use now, so one more is not simply held up by those: the one that has been quiet longest makes room. */
    private suspend fun inTurn(way: PageWay, body: suspend () -> Unit) {
        line.withLock {
            while (!room(way)) delay(25)
        }
        try { body() } finally { synchronized(gate) { opening-- } }
    }

    private fun room(way: PageWay): Boolean = synchronized(gate) {
        if (opening >= if (way.far) 4 else 8) return false
        val standing = clients.filter { it.carries }
        if (standing.size + opening >= if (way.far) 24 else 48) {
            val quiet = standing.minBy { it.moved }
            if (now() - quiet.moved < 2_000) return false
            quiet.stop()
        }
        opening++
        true
    }

    private inner class Client(private val socket: Socket) {
        private var job: Job? = null
        private var pipe: PagePipe? = null
        /** How the first thing that the page says begins. */
        @Volatile private var begins = ""
        @Volatile var moved = now()
            private set
        /** Its way stands. */
        @Volatile var carries = false
            private set

        fun start() {
            job = scope.launch {
                try { serve() } catch (_: IOException) {
                    // It ends as a connection does, and nothing that was asked is asked again.
                }
            }.also { task ->
                task.invokeOnCompletion {
                    stop()
                    synchronized(gate) { clients.remove(this) }
                }
            }
        }

        fun stop() {
            carries = false
            socket.quietly()
            synchronized(gate) { pipe }?.quietly()
            job?.cancel()
        }

        private fun move() {
            moved = now()
            synchronized(gate) { this@PageDoor.moved = moved }
        }

        private suspend fun serve() {
            if (!socket.inetAddress.isLoopbackAddress || !may(socket.port, socket.localPort)) return
            socket.tcpNoDelay = true
            val place = only ?: run {
                socket.soTimeout = 10_000
                asked(socket.getInputStream(), socket.getOutputStream()).also { socket.soTimeout = 0 }
            } ?: return
            coroutineScope {
                val stands = CompletableDeferred<PagePipe>()
                val asks = launch { asks(stands) { this@coroutineScope.cancel() } }
                // Whatever ends this closes both connections: that alone ends the wait for what the page may still say.
                try {
                    val opened = try { open(place) } catch (error: IOException) {
                        val trouble = PageTrouble.of(error)
                        note(place, trouble)
                        if (only == null) socket.getOutputStream().write(reply(trouble.word)) else tells(sorry(trouble))
                        return@coroutineScope
                    }
                    synchronized(gate) { pipe = opened }
                    if (socket.isClosed) return@coroutineScope
                    note(place, null)
                    move()
                    carries = true
                    if (only == null) socket.getOutputStream().write(reply(0))
                    stands.complete(opened)
                    val rest = launch {
                        asks.join()
                        while (now() - moved < 10_000) delay(1_000)
                        stop()
                    }
                    try { hears(place, opened) } finally { rest.cancel() }
                    withTimeoutOrNull(8_000) { asks.join() }
                } finally { stop() }
            }
        }

        /** A browser that asked for a page has [words] in its place, and nothing else has. */
        private suspend fun tells(words: String) {
            withTimeoutOrNull(500) { while (begins.isEmpty()) delay(20) }
            if (listOf("GET ", "HEAD ", "POST ").none(begins::startsWith)) return
            val page = """<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><body style="font:17px system-ui;margin:2em">""" +
                words.replace("&", "&amp;").replace("<", "&lt;")
            val head = "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${page.toByteArray().size}\r\n" +
                "Cache-Control: no-store\r\nConnection: close\r\n\r\n"
            socket.getOutputStream().write((head + page).toByteArray())
        }

        /** What the page says goes there once its way [stands]. One that [leaves] before that wants nothing any more. Where that place takes no more it may still say
         * something: that is heard to its end. */
        private suspend fun asks(stands: CompletableDeferred<PagePipe>, leaves: () -> Unit) {
            try {
                val input = socket.getInputStream()
                val bytes = ByteArray(PIECE)
                while (true) {
                    val size = input.read(bytes)
                    if (size < 0) break
                    if (begins.isEmpty()) begins = String(bytes, 0, minOf(size, 8), Charsets.ISO_8859_1)
                    val there = stands.await()
                    move()
                    there.channel.write(bytes, 0, size)
                }
                if (stands.isCompleted) stands.await().end() else leaves()
            } catch (_: IOException) {
                if (!stands.isCompleted) leaves()
            }
        }

        /** What comes from there goes to the page. */
        private fun hears(place: FarPlace, from: PagePipe) {
            var heard = false
            try {
                val output = socket.getOutputStream()
                val bytes = ByteArray(PIECE)
                while (true) {
                    val size = from.channel.read(bytes)
                    if (size == 0) break
                    heard = true
                    move()
                    output.write(bytes, 0, size)
                }
                // Told before the page hears of the end, as it asks why at once.
                if (!heard && carries) note(place, PageTrouble(PageTrouble.Why.Silent))
                socket.shutdownOutput()
            } catch (error: LinkException) {
                // A command that carries it says only now that it does not.
                if (!heard && carries && error.failure == Failure.Refused) note(place, PageTrouble.of(error))
                throw error
            } finally {
                if (heard) synchronized(gate) { answered = true }
            }
        }
    }

    private fun note(place: FarPlace, trouble: PageTrouble?) = synchronized(gate) {
        val key = key(place.host, place.port)
        if (trouble == null) troubles.remove(key) else troubles[key] = trouble
    }

    companion object {
        private val workers = Dispatchers.IO.limitedParallelism(200)
        private const val PIECE = 32 shl 10
        /** More than a web view has at once, with all that waits. */
        private const val CROWD = 128

        /** The door for the web views of this app: no other app of the phone gets through. */
        suspend fun forPages(may: (Int, Int) -> Boolean = ::ours, way: suspend () -> PageWay): PageDoor =
            withContext(workers) { PageDoor(listOf(listen(LOOPBACK, 0)), null, { "" }, may, way) }

        /** The port of this phone under the number of one of the computer's own, so that a page whose address names it leads there: on both of the addresses that a
         * browser tries for "localhost", or on the one that [place] says. [Failure.Conflict] where another app has it. */
        suspend fun leadTo(place: FarPlace, sorry: (PageTrouble) -> String, way: suspend () -> PageWay): PageDoor = withContext(workers) {
            val open = mutableListOf<ServerSocket>()
            try {
                if (place.host != "::1") open += listens(LOOPBACK, place.port)
                if (place.host != "127.0.0.1") try { open += listens(InetAddress.getByName("::1"), place.port) } catch (error: BindException) {
                    // A phone may be without the newer address.
                    if (open.isEmpty() || "in use" in error.message.orEmpty()) throw error
                }
                PageDoor(open, place, sorry, { _, _ -> true }, way)
            } catch (error: IOException) {
                open.forEach { it.quietly() }
                throw if (error is BindException) LinkException(Failure.Conflict) else error
            }
        }

        private val LOOPBACK = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
        private const val LEAVES = 15

        /** One of ours that was closed just now holds its port until whoever waited there for a browser has left, which is a moment on a busy phone: that is waited for. */
        private suspend fun listens(address: InetAddress, port: Int): ServerSocket {
            repeat(LEAVES) {
                try { return listen(address, port) } catch (error: BindException) { if ("in use" !in error.message.orEmpty()) throw error }
                delay(20)
            }
            return listen(address, port)
        }

        /** What was there a moment ago does not keep the port; whoever listens there now does. */
        private fun listen(address: InetAddress, port: Int): ServerSocket {
            val socket = ServerSocket()
            try {
                socket.reuseAddress = true
                socket.bind(InetSocketAddress(address, port), 64)
                return socket
            } catch (error: IOException) {
                socket.quietly()
                throw error
            }
        }

        private fun key(host: String, port: Int) = host.lowercase().trim('[', ']').removeSuffix(".") + " " + port
        private fun now() = System.nanoTime() / 1_000_000
    }
}

private fun Closeable.quietly() { try { close() } catch (_: IOException) { } }

/** Whether the connection from port [from] of this phone's own address to its port [to] is one of this app itself. */
private fun ours(from: Int, to: Int): Boolean =
    Handle().use { it.call(operation("ours").put("from", from).put("port", to)).optBoolean("ours") }

/** Where whoever comes in wants to go, in the words of SOCKS 5 (RFC 1928): a name is handed on as a name, for the computer to look up. Null for one that speaks in another way
 * or wants anything but a connection. */
internal fun asked(input: InputStream, output: OutputStream): FarPlace? {
    if (!input.exactly(3).contentEquals(byteArrayOf(5, 1, 0))) return null
    output.write(byteArrayOf(5, 0))
    val wants = input.exactly(4)
    if (wants[0].toInt() != 5 || wants[1].toInt() != 1) {
        output.write(reply(7))
        return null
    }
    val host = when (wants[3].toInt()) {
        1 -> InetAddress.getByAddress(input.exactly(4)).hostAddress.orEmpty()
        3 -> input.exactly(input.exactly(1)[0].toInt() and 255).decodeToString().trim('[', ']')
        4 -> InetAddress.getByAddress(input.exactly(16)).hostAddress.orEmpty()
        else -> {
            output.write(reply(8))
            return null
        }
    }
    val port = input.exactly(2)
    return FarPlace(host, (port[0].toInt() and 255 shl 8) or (port[1].toInt() and 255))
}

private fun reply(word: Int) = byteArrayOf(5, word.toByte(), 0, 1, 0, 0, 0, 0, 0, 0)

private fun InputStream.exactly(count: Int): ByteArray {
    val bytes = ByteArray(count)
    var at = 0
    while (at < count) {
        val size = read(bytes, at, count - at)
        if (size < 0) throw EOFException()
        at += size
    }
    return bytes
}
