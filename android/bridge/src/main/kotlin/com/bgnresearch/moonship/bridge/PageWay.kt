package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import java.io.Closeable
import java.nio.ByteBuffer

/** Where a computer is to connect to for what a page loads: a name, which that computer looks up, or an address, and the port there. An IPv6 address goes without its
 * brackets. */
data class FarPlace(val host: String, val port: Int) {
    /** A page says it, and it becomes a word of a command where the computer is reached through another one: nothing else is a name or an address. */
    val valid get() = port in 1..65535 && host.length in 1..253 && !host.startsWith('-') &&
        host.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in ".-_:" }

    /** It is the computer itself. */
    val own get() = isOwn(host)

    /** As the computer is told it. Under this one name it tries all of its own addresses, and not every system knows a name such as "app.localhost". */
    internal val told get() = if (own && host != "::1") copy(host = "localhost") else this

    internal fun json(): JSONObject = JSONObject().put("host", host).put("port", port)

    companion object {
        private val loopback = Regex("127(\\.[0-9]{1,3}){3}")

        /** Whether [host] names the computer that it is read on, whichever that is. */
        fun isOwn(host: String): Boolean {
            val plain = host.lowercase().removeSuffix(".")
            return plain == "localhost" || plain.endsWith(".localhost") || plain in setOf("0.0.0.0", "::1", "::") || loopback.matches(plain)
        }
    }
}

/** A connection that a computer has to a place. [end] says that the page asks for no more: what is still to come from there comes. */
class PagePipe(val channel: BytePipe, val end: () -> Unit) : Closeable {
    override fun close() = channel.close()
}

/** What leads to a computer at this moment, for what its pages load: all of it goes out from that computer, and nothing over this phone's own network. */
class PageWay(
    /** Another computer is in between: there each connection is a sign-in of its own, and fewer of them are made at a time. */
    val far: Boolean = false,
    /** It still leads there. */
    val active: () -> Boolean = { true },
    internal val open: suspend (FarPlace) -> PagePipe,
) {
    companion object {
        /** [broke] is told where the connection turns out to be over. A line that is only slow is not: that one runs out of time. */
        fun ssh(ssh: SSH, broke: () -> Unit = {}, active: () -> Boolean) = PageWay(active = active) { place ->
            val channel = try { ssh.forward(place.told.host, place.port) } catch (error: LinkException) {
                if (error.failure == Failure.Offline) broke()
                throw error
            }
            PagePipe(channel, channel::finishWriting)
        }

        /** The computer in between has it connected there. A port of the computer itself is asked for as every version of that one's Moonship knows it. */
        fun through(way: Through, active: () -> Boolean) = PageWay(far = true, active = active) { place ->
            val passage = if (place.told.host == "localhost") way.web(place.port) else way.reach(place)
            PagePipe(passage, passage::finishWriting)
        }

        fun direct(direct: Direct, active: () -> Boolean): PageWay {
            val listed = ListedServers(direct)
            return PageWay(active = active) { place ->
                // Of a Mac whose Moonship does not know the question, the pages of its own servers can be had all the same.
                if (place.own && listed.older) listed.open(place) else try {
                    // It has twelve seconds there to say that nothing answers.
                    val channel = direct.open(Capability.Reach, linkMessage(place.told.json().toString()), timeoutMillis = 15_000)
                    PagePipe(channel, channel::finishWriting)
                } catch (error: LinkException) {
                    if (error.failure != Failure.Ended) throw error
                    if (!place.own) throw LinkException(Failure.Unsupported)
                    listed.older = true
                    listed.open(place)
                }
            }
        }
    }
}

/** The development servers of a Mac with an older Moonship, which leads to those alone that it lists. */
private class ListedServers(private val direct: Direct) {
    @Volatile var older = false
    @Volatile private var known = emptyList<DevelopmentServer>()

    private fun at(place: FarPlace) = known.firstOrNull { it.port == place.port && (it.ipv6 || place.told.host == "localhost") }

    suspend fun open(place: FarPlace): PagePipe {
        // It is another program's by now where the Mac says no.
        at(place)?.let { try { return pipe(it) } catch (error: LinkException) { if (error.failure != Failure.Denied) throw error } }
        known = direct.developmentServers()
        return pipe(at(place) ?: throw LinkException(Failure.Silent))
    }

    private suspend fun pipe(server: DevelopmentServer): PagePipe {
        val channel = direct.open(Capability.Browser, server.opening(), timeoutMillis = 6_000)
        return PagePipe(PreviewFrames(channel)) { channel.write(ByteArray(4)) }
    }
}

/** Both directions of such a server come in pieces, each behind its length. One without a length ends its direction, and what is still to come from the other one comes. */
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
