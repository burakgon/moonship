package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import java.io.Closeable

/** The way to a computer that another one is connected with. That one opens it and hands the bytes on as they are: it reads none of them. [name] is what it calls
 * the computer behind it. */
class Through private constructor(
    val name: String,
    /** What tells one such way from another: the account that is signed in to in between, and the name there. */
    internal val identity: List<String>,
    private val usable: () -> Boolean,
    private val open: suspend (Purpose, Long) -> Passage,
    private val end: () -> Unit,
) : Closeable {
    /** What is wanted of the computer behind. */
    internal sealed interface Purpose {
        val what: String
        /** Its Moonship, as if this phone had reached it by itself: first come the bytes that say which installation it is. */
        data object Terminal : Purpose { override val what get() = "terminal" }
        /** Its files, by SFTP. */
        data object Files : Purpose { override val what get() = "files" }
        /** What one of its programs serves on this port. */
        data class Web(val port: Int) : Purpose { override val what get() = "web" }
        /** What that computer reaches there. */
        data class Reach(val place: FarPlace) : Purpose { override val what get() = "reach" }
        /** Which programs serve something: one message, and the end. */
        data object Servers : Purpose { override val what get() = "servers" }
        /** Its simulators and emulators. */
        data object Devices : Purpose { override val what get() = "devices" }
    }

    val active get() = usable()

    suspend fun terminal(millis: Long = LONGEST): Passage = open(Purpose.Terminal, millis)
    suspend fun files(): Passage = open(Purpose.Files, LONGEST)
    suspend fun devices(): Passage = open(Purpose.Devices, LONGEST)
    suspend fun web(port: Int): Passage {
        verify(port in 1..65535)
        return open(Purpose.Web(port), LONGEST)
    }

    suspend fun reach(place: FarPlace): Passage {
        verify(place.valid)
        return open(Purpose.Reach(place), LONGEST)
    }

    suspend fun servers(): List<DevelopmentServer> = open(Purpose.Servers, LONGEST).use { way ->
        way.exchange(LONGEST) { DevelopmentServer.decode(readMessage(65_536)) }
    }

    /** What was signed in for this way ends with it. A way that stands is closed by whoever has it. */
    override fun close() = end()

    companion object {
        /** As long as the computer in between tries to reach the other one, and what it takes to say so. */
        const val LONGEST = 20_000L

        /** Whether a computer can be kept under this name: up to 48 letters, digits, dots, dashes and underscores of ASCII, the first a letter or a digit. It is a word of
         * its own in every shell, and never a switch. */
        fun names(text: String) = text.length in 1..48 && plain(text[0]) && text.all { plain(it) || it in "._-" }
        private fun plain(c: Char) = c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9'

        /** Over Direct or by the road: the computer in between has verified this phone by its key. */
        fun direct(direct: Direct, name: String): Through {
            verify(names(name))
            return Through(name, listOf("through", direct.mark, name), { direct.valid }, { purpose, millis ->
                Passage(direct.open(Capability.Through, opening(name, purpose), millis, blocks = purpose == Purpose.Terminal))
            }, {})
        }

        /** Over SSH, where signing in tells nobody which phone it is: [phone] says it. [login] signs in, once for all that goes this way at a time. */
        fun ssh(name: String, phone: String, account: String, login: suspend () -> SSH, usable: () -> Boolean, end: () -> Unit): Through {
            verify(names(name) && isDeviceId(phone))
            return Through(name, listOf("through", account, name), usable, { purpose, millis ->
                Passage(login().exec(Desktop.command(command(name, purpose, phone)), millis, told = true), asked = true)
            }, end)
        }

        internal fun opening(name: String, purpose: Purpose): ByteArray {
            val message = JSONObject().put("computer", name).put("what", purpose.what)
            if (purpose is Purpose.Web) message.put("port", purpose.port)
            if (purpose is Purpose.Reach) message.put("host", purpose.place.host).put("port", purpose.place.port)
            return linkMessage(message.toString())
        }

        /** Every word of it stands for itself in any shell. */
        internal fun command(name: String, purpose: Purpose, phone: String): String {
            val more = when (purpose) {
                Purpose.Terminal -> emptyList()
                Purpose.Files, Purpose.Servers, Purpose.Devices -> listOf(purpose.what)
                is Purpose.Web -> listOf(purpose.what, purpose.port)
                is Purpose.Reach -> listOf(purpose.what, purpose.place.host, purpose.place.port)
            }
            return (listOf("bridge through", name) + more + listOf("--phone", phone)).joinToString(" ")
        }

        /** Why no way was opened, of what the computer in between said: the last line, as an account's shell may have said something before it, and without the name
         * that a command begins with. */
        internal fun sentence(words: String): String =
            oneLine(words.lines().map(String::trim).lastOrNull(String::isNotEmpty).orEmpty().removePrefix("moonship: "))
    }
}

/** A way that stands. Over SSH that shows only as the first byte comes: where the command ends before it said anything, it said for a person why. */
class Passage internal constructor(private val channel: Channel, private val asked: Boolean = false) : BytePipe {
    private var heard = false

    override fun read(target: ByteArray, offset: Int, count: Int): Int {
        val size = channel.read(target, offset, count)
        if (size > 0) heard = true
        else if (count > 0 && asked && !heard) {
            val end = channel.ended()
            if (end.status != 0) throw LinkException(Failure.Refused, Through.sentence(end.why))
        }
        return size
    }

    override fun write(bytes: ByteArray, offset: Int, count: Int) = channel.write(bytes, offset, count)
    fun finishWriting() = channel.finishWriting()
    suspend fun <T : Any> exchange(millis: Long, body: Passage.() -> T): T = channel.exchange(millis) { this@Passage.body() }
    override fun close() = channel.close()
}
