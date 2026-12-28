package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.Greeting
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.LinkedBlockingQueue
import kotlinx.coroutines.runBlocking
import org.json.JSONObject

/** The wire to a computer that is made up. What is asked of it in words, by the number of that request and those, [answers] says at once, or refuses with a [No]; a new name for a tab it
 * hears as "tab", its number and that, a pin as "pin" or "unpin" and its number, and that it is to close as "close" and that; of anything else it knows nothing.
 * What is asked in the chat of a Terminal [chats] answers, nothing where that says nothing yet; a [No] ends the line with its words. */
internal class ToldWire(private val chats: (terminal: Int, request: JSONObject) -> JSONObject? = { _, _ -> throw No("There is no chat here.") }, private val answers: (request: Int, words: List<String>) -> String) : BytePipe {
    /** What a computer refuses, in its own words. */
    class No(words: String) : Exception(words)

    private val out = LinkedBlockingQueue<ByteArray>()
    private var rest = ByteArray(0)
    private var asked = ByteArray(0)
    /** The chats that are open, by their streams, each with its Terminal and what came of a line so far. */
    private val open = java.util.concurrent.ConcurrentHashMap<Int, Pair<Int, ByteArrayOutputStream>>()
    /** The Terminals whose chats are open now. */
    val talks get() = open.values.map { it.first }

    /** Each of these lines is lost. */
    fun hangsUp() = open.keys.toList().forEach(::ends)

    /** The app's end of it, which is there from now on. It is started on the main thread. */
    fun bridge(): Bridge {
        out += Greeting("AAECAwQFBgcICQoLDA0ODw==", "AAECAwQFBgcICQoL").encoded()
        return runBlocking { Bridge.prepare(this@ToldWire) }
    }

    override fun read(target: ByteArray, offset: Int, count: Int): Int {
        if (rest.isEmpty()) rest = out.take()
        val some = minOf(count, rest.size)
        rest.copyInto(target, offset, 0, some)
        rest = rest.copyOfRange(some, rest.size)
        return some
    }

    override fun write(bytes: ByteArray, offset: Int, count: Int) {
        asked += bytes.copyOfRange(offset, offset + count)
        while (asked.size >= 9) {
            val head = ByteBuffer.wrap(asked).order(ByteOrder.LITTLE_ENDIAN)
            val (kind, id, size) = Triple(head.get().toInt(), head.getInt(), head.getInt())
            if (asked.size < 9 + size) return
            val body = asked.copyOfRange(9, 9 + size)
            asked = asked.copyOfRange(9 + size, asked.size)
            if (kind == 5) out += packet(6, id, ByteArray(0))
            if (kind == 3) open.remove(id)
            val chat = open[id]
            if (chat != null) {
                if (kind == 2) hears(id, chat.first, chat.second, body)
            } else if (kind == 2 && body.size > 8 && body[4].toInt() == CHAT) open[id] = ByteBuffer.wrap(body, 5, 4).order(ByteOrder.LITTLE_ENDIAN).getInt() to ByteArrayOutputStream()
            else if (kind == 2) out += packet(2, id, answer(ByteBuffer.wrap(body, 4, size - 4).order(ByteOrder.LITTLE_ENDIAN)).let { number(it.size) + it })
        }
    }

    private fun ends(id: Int) { if (open.remove(id) != null) out += packet(3, id, ByteArray(0)) }
    private fun says(id: Int, json: JSONObject) { for (part in "$json\n".toByteArray().asList().chunked(16 shl 10)) out += packet(2, id, part.toByteArray()) }

    private fun hears(id: Int, terminal: Int, line: ByteArrayOutputStream, bytes: ByteArray) {
        out += packet(4, id, number(bytes.size))
        for (byte in bytes) {
            if (byte != '\n'.code.toByte()) { line.write(byte.toInt()); continue }
            val request = JSONObject(line.toString("UTF-8"))
            line.reset()
            try {
                val told = chats(terminal, request) ?: continue
                says(id, if (request.has("do") && !told.has("error")) told.put("re", request.getString("key")).put("ok", true) else if (request.has("do")) told.put("re", request.getString("key")) else told)
            } catch (no: No) {
                says(id, JSONObject().put("error", no.message))
                return ends(id)
            }
        }
    }

    override fun close() { out += ByteArray(0) }

    private fun number(value: Int) = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(value).array()
    private fun packet(kind: Int, id: Int, body: ByteArray) = ByteArrayOutputStream().apply { write(kind); write(number(id)); write(number(body.size)); write(body) }.toByteArray()
    private fun words(tag: Int, words: String) = byteArrayOf(tag.toByte()) + number(words.toByteArray().size) + words.toByteArray()

    private fun answer(request: ByteBuffer): ByteArray {
        val number = request.get().toInt() and 255
        if (number in TABS) {
            val tab = "${request.getInt()}"
            val _ = answers(number, when (number) {
                PIN -> listOf(if (request.get().toInt() == 1) "pin" else "unpin", tab)
                CLOSE -> listOf("close", tab)
                else -> listOf("tab", tab, ByteArray(request.getInt()).also(request::get).decodeToString())
            })
            return byteArrayOf(3)
        }
        if (number !in WORDS) return words(4, "Unknown request.")
        val said = List(request.getInt()) { ByteArray(request.getInt()).also(request::get).decodeToString() }
        return try { words(18, answers(number, said)) } catch (no: No) { words(4, no.message.orEmpty()) }
    }

    companion object {
        /** The numbers of the requests that are words: what `moonship projects`, `moonship list` and `moonship mcp` take. */
        const val PROJECTS = 56
        const val LIST = 130
        const val AGENTS = 62
        private const val CHAT = 59
        private const val PIN = 16
        private const val RENAME = 29
        private const val CLOSE = 35
        private val WORDS = setOf(PROJECTS, LIST, AGENTS)
        private val TABS = setOf(PIN, RENAME, CLOSE)
    }
}
