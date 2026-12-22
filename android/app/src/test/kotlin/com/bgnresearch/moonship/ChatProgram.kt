package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** The program of a chat as a phone hears it, in a test's own hands: it keeps the queue and the draft, tells what a request changed before
 * it answers, and gives the same key the same answer. It can be [slow], refuse, and lose its line. */
internal class ChatProgram(private val scope: CoroutineScope, vararg can: String) {
    val can = can.toMutableList()
    /** What it did, each key once, in its order. */
    val did = ArrayList<JSONObject>()
    fun did(what: String) = did.filter { it.getString("do") == what }
    /** What it refuses and with which words, by what is asked. */
    val refuses = HashMap<String, String>()
    var phase = "working"
    /** When the turn that runs began. */
    var began = 1L
    var held: String? = null
    var draft: JSONObject? = null
    /** What else it tells of itself: its options, how full the conversation is. */
    var tells = JSONObject()
    val queue = ArrayList<String>()
    val items = LinkedHashMap<String, JSONObject>()
    /** Those that came too long ago to be told to whoever connects. */
    val longAgo = HashSet<String>()
    private val answers = HashMap<String, String>()
    private val waits = ArrayDeque<JSONObject>()
    private var tell: ((JSONObject) -> Unit)? = null
    private var end: ((LinkException) -> Unit)? = null
    private var n = 0
    private var last = 0

    /** While it is, what is asked waits. */
    var slow = false
        set(value) {
            field = value
            while (!value && waits.isNotEmpty()) take(waits.removeFirst())
        }
    fun answerNext() = take(waits.removeFirst())

    fun connect(line: ChatLine) {
        var opening = ByteArray(0)
        line.connect { first, receive, ended ->
            opening = first
            // Each connection has its own way back: what is told into one that was lost is not heard.
            tell = { receive((it.toString() + "\n").toByteArray()) }
            end = ended
            object : ChatPipe {
                override fun write(bytes: ByteArray): Boolean { hear(bytes); return true }
                override fun close() { tell = null }
            }
        }
        say(JSONObject().put("hello", 1).put("version", "0.29.0").put("chat", "9f").put("epoch", "k").put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit"))
        val told = items.filterKeys { it !in longAgo }.values.toList()
        if (told.isNotEmpty()) say(numbered().put("set", JSONArray(told)))
        draft?.let { say(numbered().put("draft", it)) }
        tellState()
        say(numbered().put("ready", true))
        hear(opening)
    }

    /** The line is lost: nothing that was asked on it is answered on it. */
    fun lose() {
        waits.clear()
        tell = null
        end?.invoke(LinkException(Failure.Offline))
    }

    private fun hear(bytes: ByteArray) {
        for (text in bytes.decodeToString().lines()) if (text.isNotBlank()) JSONObject(text).takeIf { it.has("do") }?.let { request ->
            // As over a line: never before whoever asked has gone on.
            scope.launch { if (tell != null) { if (slow) waits.addLast(request) else take(request) } }
        }
    }

    private fun say(json: JSONObject) { tell?.invoke(json) }
    private fun numbered() = JSONObject().put("n", ++n)
    fun tellState() = say(numbered().put("state", JSONObject(tells.toString()).put("phase", phase).put("can", JSONArray(can)).put("queue", JSONArray(queue)).putOpt("held", held)
        .put("asks", JSONArray(items.values.filter { it.optString("kind") == "ask" && it.optString("state") == "open" }.map { it.getString("id") }))
        .put("turn", JSONObject().put("began", began))))

    fun set(item: JSONObject) {
        items[item.getString("id")] = item
        say(numbered().put("set", JSONArray(listOf(item))))
        tellState()
    }

    /** Another client wrote [text] into the field. */
    fun drafted(text: String, by: String = "Ada's Mac", quotes: List<JSONObject> = emptyList(), files: List<JSONObject> = emptyList()) {
        val now = JSONObject().put("text", text).put("by", by).put("at", 1)
        if (quotes.isNotEmpty()) now.put("quotes", JSONArray(quotes))
        if (files.isNotEmpty()) now.put("files", JSONArray(files))
        draft = now
        say(numbered().put("draft", now))
    }

    /** A message that waits, as another phone or window sent it; [by] where it was no person. */
    fun waiting(text: String, files: List<JSONObject> = emptyList(), by: String? = null): String {
        val id = "m${++last}"
        items[id] = JSONObject().put("id", id).put("kind", "user").put("at", last).put("text", text).put("files", JSONArray(files)).put("state", "waiting").putOpt("by", by)
        queue += id
        set(items.getValue(id))
        return id
    }

    /** It goes, as at the turn's end. */
    fun goes(id: String) {
        queue -= id
        set(JSONObject(items.getValue(id).toString()).put("state", "sent"))
    }

    private fun take(request: JSONObject) {
        val key = request.getString("key")
        val told = answers[key]
        if (told != null) return say(JSONObject(told))
        did += request
        val answer = JSONObject().put("re", key)
        try {
            refuses[request.getString("do")]?.let { throw Refused(it) }
            act(request, answer.put("ok", true))
        } catch (refused: Refused) {
            answer.remove("ok")
            answer.put("error", refused.words)
        }
        answers[key] = answer.toString()
        say(answer)
    }

    private class Refused(val words: String) : Exception()

    private fun waitingItem(request: JSONObject): JSONObject =
        items[request.getString("id")]?.takeIf { it.optString("state") == "waiting" } ?: throw Refused("It is not waiting any more.")

    private fun act(request: JSONObject, answer: JSONObject) {
        when (request.getString("do")) {
            "draft" -> drafted(request.optString("text"), "Ada's phone", request.optJSONArray("quotes").list(), request.optJSONArray("files").list())
            "file" -> answer.put("file", "u${++last}")
            "send" -> {
                val id = "m${++last}"
                val waits = phase == "working" && request.optString("when") == "after"
                val files = request.getJSONArray("files")
                items[id] = JSONObject().put("id", id).put("kind", "user").put("at", last).put("text", request.optString("text")).put("files", files)
                    .put("state", if (waits) "waiting" else "sent")
                if (waits) queue.add(request.optInt("place", queue.size).coerceAtMost(queue.size), id)
                set(items.getValue(id))
                if (draft?.optString("text") == request.optString("text") && draft?.has("quotes") == false && draft?.has("files") == false) drafted("", "Ada's phone")
            }
            "edit" -> {
                val item = JSONObject(waitingItem(request).toString()).put("text", request.getString("text"))
                request.optJSONArray("files")?.let { item.put("files", it) }
                set(item)
            }
            "drop" -> {
                val id = waitingItem(request).getString("id")
                items.remove(id)
                queue -= id
                say(numbered().put("gone", JSONArray(listOf(id))))
                tellState()
            }
            "answer" -> set(JSONObject(items.getValue(request.getString("ask")).toString()).put("state", "answered"))
            "commands" -> answer.put("commands", JSONArray(listOf(JSONObject().put("name", "/review").put("about", "Reviews"))))
            "item" -> answer.put("item", items[request.getString("id")] ?: throw Refused("There is no such item."))
            "stop" -> {
                phase = "quiet"
                tellState()
            }
        }
    }

    private fun JSONArray?.list(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).map { getJSONObject(it) }
}
