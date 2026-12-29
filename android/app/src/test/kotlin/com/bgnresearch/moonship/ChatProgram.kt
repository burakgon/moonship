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
    /** What helps where it refuses, by what is asked. */
    val offers = HashMap<String, String>()
    /** What it answers beside its yes, by what is asked. */
    val knows = HashMap<String, JSONObject>()
    /** What it finds, by what is asked. */
    var finds: (JSONObject) -> JSONObject = { JSONObject() }
    /** The conversation its Terminal shows once it was had to show another. */
    var session: String? = null
    var phase = "working"
    /** What it does once it was stopped: "stopping" where its turn takes a while to end. */
    var stopped = "quiet"
    /** When the turn that runs began. */
    var began = 1L
    var held: String? = null
    var draft: JSONObject? = null
    /** The folder its agent works in, as it tells it with each state; nothing of it where it only said so with its first line. */
    var works: String? = null
    /** What else it tells of itself: its options, how full the conversation is. */
    var tells = JSONObject()
    /** It tells which files an answer names in plain words. */
    var paths = false
    /** Its run of numbering: another one once it was started anew. */
    var epoch = "k"
    /** Which part of the conversation its first line says it tells, to whoever folds finished turns. */
    var part: JSONObject? = null
    val queue = ArrayList<String>()
    val items = LinkedHashMap<String, JSONObject>()
    /** Those that came too long ago to be told to whoever connects. */
    val longAgo = HashSet<String>()
    /** What it tells whole only to whoever asks for it: an item too long for a line comes cut. */
    val wholes = HashMap<String, JSONObject>()
    /** What it hears and does not answer until it is to ([reply]), by what is asked. */
    val holds = HashSet<String>()
    private val unanswered = ArrayDeque<JSONObject>()
    /** Cards that are told as open still, though it asks them no more. */
    private val passed = HashSet<String>()
    private val answers = HashMap<String, String>()
    private val waits = ArrayDeque<JSONObject>()
    private var tell: ((JSONObject) -> Unit)? = null
    private var end: ((LinkException) -> Unit)? = null
    private var n = 0
    private var last = 0

    /** What left the conversation while nobody heard of it. */
    private val missed = ArrayList<String>()
    /** It hears still, but nothing of what it says from here on is heard: the line is about to be lost. */
    fun unheard() { tell = { json -> missed += json.optJSONArray("gone").names() } }

    /** These leave the conversation. Whoever is not there hears of it with the next hello. */
    fun leaves(ids: List<String>) {
        items -= ids.toSet()
        if (tell == null) missed += ids else say(numbered().put("gone", JSONArray(ids)))
        tellState()
    }

    /** While it is, what is asked waits. */
    var slow = false
        set(value) {
            field = value
            while (!value && waits.isNotEmpty()) take(waits.removeFirst())
        }
    fun answerNext() = take(waits.removeFirst())
    /** How much it was asked meanwhile. */
    val asked get() = waits.size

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
        say(JSONObject().put("hello", 1).put("version", "0.29.0").put("chat", "9f").put("epoch", epoch).put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit")
            .put("paths", paths).putOpt("part", part))
        if (missed.isNotEmpty()) say(numbered().put("gone", JSONArray(missed)))
        missed.clear()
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
        unanswered.clear()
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
    fun tellState() = say(numbered().put("state", state()))
    /** The program in its Terminal is had to show another conversation now: "back", "undo" or "new"; none once it does. */
    fun going(what: String?) {
        if (what == null) tells.remove("going") else tells.put("going", what)
        tellState()
    }
    private fun state() = JSONObject(tells.toString()).put("phase", phase).put("can", JSONArray(can)).put("queue", JSONArray(queue)).putOpt("held", held).putOpt("folder", works)
        .put("asks", JSONArray(items.values.filter { it.optString("kind") == "ask" && it.optString("state") == "open" }.map { it.getString("id") }.filter { it !in passed }))
        .put("turn", JSONObject().put("began", began))

    fun set(item: JSONObject) {
        items[item.getString("id")] = item
        say(numbered().put("set", JSONArray(listOf(item))))
        tellState()
    }

    /** It asks [id] no more: withdrawn, or answered elsewhere, with [answer] where that is known. */
    fun over(id: String, state: String = "gone", answer: JSONObject? = null) =
        set(JSONObject(items.getValue(id).toString()).put("state", state).putOpt("answer", answer))

    /** It asks [next] in the place of [over], which it tells as [now] in the same line. Still "open", only its state no longer names that one. */
    fun asks(next: JSONObject, over: String, now: String) {
        val was = JSONObject(items.getValue(over).toString()).put("state", now)
        if (now == "open") passed += over
        items[over] = was
        items[next.getString("id")] = next
        say(numbered().put("set", JSONArray(listOf(was, next))).put("state", state()))
    }

    /** Another client wrote [text] into the field. */
    fun drafted(text: String, by: String = "Ada's Mac", quotes: List<JSONObject> = emptyList(), files: List<JSONObject> = emptyList(), anew: Boolean = false) {
        val now = JSONObject().put("text", text).put("by", by).put("at", 1)
        if (anew) now.put("anew", true)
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
        if (request.getString("do") in holds) return unanswered.addLast(request)
        val answer = JSONObject().put("re", key)
        try {
            refuses[request.getString("do")]?.let { throw Refused(it) }
            act(request, answer.put("ok", true))
        } catch (refused: Refused) {
            answer.remove("ok")
            answer.put("error", refused.words).putOpt("offer", offers[request.getString("do")])
        }
        answers[key] = answer.toString()
        say(answer)
    }

    /** It answers the oldest of what it held back: done, or not and why. */
    fun reply(refusing: String? = null) = say(JSONObject().put("re", unanswered.removeFirst().getString("key")).apply { if (refusing == null) put("ok", true) else put("error", refusing) })

    private class Refused(val words: String) : Exception()

    private fun waitingItem(request: JSONObject): JSONObject =
        items[request.getString("id")]?.takeIf { it.optString("state") == "waiting" } ?: throw Refused("It is not waiting any more.")

    private fun act(request: JSONObject, answer: JSONObject) {
        knows[request.getString("do")]?.let { told -> for (name in told.keys()) answer.put(name, told.get(name)) }
        when (request.getString("do")) {
            "draft" -> drafted(request.optString("text"), "Ada's phone", request.optJSONArray("quotes").list(), request.optJSONArray("files").list(), request.optBoolean("anew"))
            "file" -> answer.put("file", "u${++last}")
            "send" -> {
                val instead = request.opt("instead") as? String
                if (instead != null) when (items[instead]?.optString("state")) {
                    "failed", "unsure" -> Unit
                    "sent" -> throw Refused("It arrived after all, and was not sent again.")
                    null -> throw Refused("It was sent again already, or dismissed.")
                    else -> throw Refused("It is on its way already.")
                }
                // The line of a new conversation, and its first message under it.
                if (request.optBoolean("anew")) {
                    set(JSONObject().put("id", "n${++last}").put("kind", "note").put("at", last).put("of", "new").put("text", "A new conversation begins here."))
                    answer.putOpt("session", session)
                }
                val id = "m${++last}"
                if (request.optBoolean("hold")) held = held ?: "Paused since you stopped it."
                val waits = (phase == "working" || request.optBoolean("hold")) && request.optString("when") == "after" || phase == "stopping"
                answer.put("id", id)
                val files = request.getJSONArray("files")
                items[id] = JSONObject().put("id", id).put("kind", "user").put("at", last).put("text", request.optString("text")).put("files", files)
                    .put("state", if (waits) "waiting" else "sent")
                if (waits) queue.add(request.optInt("place", queue.size).coerceAtMost(queue.size), id)
                set(items.getValue(id))
                if (instead != null) leaves(listOf(instead))
                if (draft?.optString("text") == request.optString("text") && draft?.has("quotes") == false && draft?.has("files") == false) drafted("", "Ada's phone")
            }
            "edit" -> {
                val item = JSONObject(waitingItem(request).toString()).put("text", request.getString("text"))
                request.optJSONArray("files")?.let { item.put("files", it) }
                if (item.remove("changing") != null) held = null
                set(item)
            }
            "change" -> {
                val item = JSONObject(waitingItem(request).toString())
                if (request.optBoolean("end")) {
                    item.remove("changing")
                    held = null
                } else {
                    item.optJSONObject("changing")?.getString("by")?.takeIf { it != request.getString("by") }?.let { throw Refused("It is being changed on $it.") }
                    item.put("changing", JSONObject().put("by", request.getString("by")))
                    held = "edit"
                }
                set(item)
            }
            // The agent lets go of one that it has not read (0.55): what it was comes with the answer.
            "drop" -> if (items[request.getString("id")]?.optBoolean("unread") == true) takesBack(listOf(request.getString("id")), answer) else {
                val id = request.getString("id").takeIf { items[it]?.optString("state") in setOf("failed", "unsure") } ?: waitingItem(request).getString("id")
                if (items.remove(id)?.has("changing") == true) held = null
                queue -= id
                // Nothing is held where nothing waits.
                if (queue.isEmpty()) held = null
                say(numbered().put("gone", JSONArray(listOf(id))))
                tellState()
            }
            // What an agent asks that the chat's own began is none of the chat's items.
            "answer" -> if ((tells?.optJSONArray("helpers")?.toString().orEmpty()).contains("\"" + request.getString("ask") + "\"")) Unit else {
                val ask = items.getValue(request.getString("ask"))
                when (ask.getString("state")) {
                    "open" -> Unit
                    "answered" -> throw Refused("${ask.optJSONObject("answer")?.optString("by") ?: "someone"} answered it already.")
                    else -> throw Refused("It was withdrawn.")
                }
                val given = JSONObject().put("by", "Ada's phone")
                for (name in listOf("choice", "answers", "words")) given.putOpt(name, request.opt(name))
                over(ask.getString("id"), "answered", given)
            }
            "rewind" -> {
                val id = request.getString("id")
                val message = items[id] ?: throw Refused("There is no such message.")
                leaves(items.keys.dropWhile { it != id })
                answer.put("text", message.getString("text")).put("files", message.optJSONArray("files") ?: JSONArray()).putOpt("session", session)
            }
            "undo", "clear" -> answer.putOpt("session", session)
            "find" -> finds(request).let { told -> for (name in told.keys()) answer.put(name, told.get(name)) }
            "commands" -> answer.put("commands", JSONArray(listOf(JSONObject().put("name", "/review").put("about", "Reviews"))))
            "item" -> answer.put("item", request.getString("id").let { wholes[it] ?: items[it] } ?: throw Refused("There is no such item."))
            "stop" -> {
                phase = stopped
                tellState()
                // What the agent has not read comes with the answer, and for an empty field the last message as well where it did nothing about that yet (0.55).
                val own = items.values.filter { it.optString("kind") == "user" && it.optString("state") != "waiting" }
                val last = own.lastOrNull()?.takeIf { one -> request.optString("take") == "all" && items.values.dropWhile { it !== one }.drop(1).all { it.optString("kind") in setOf("turn", "thought") } }
                if (request.has("take")) takesBack(own.filter { it.optBoolean("unread") || it === last }.map { it.getString("id") }, answer)
            }
            "now" -> {
                val id = waitingItem(request).getString("id")
                queue -= id
                queue.add(0, id)
                tellState()
            }
        }
    }

    /** These leave the conversation, and the [answer] has what they said and the files they came with. */
    private fun takesBack(ids: List<String>, answer: JSONObject) {
        if (ids.isEmpty()) return
        val back = ids.map(items::getValue)
        leaves(ids)
        answer.put("text", back.joinToString("\n\n") { it.optString("text") }).put("files", JSONArray(back.flatMap { it.optJSONArray("files").list() }))
    }

    private fun JSONArray?.list(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).map { getJSONObject(it) }
    private fun JSONArray?.names(): List<String> = if (this == null) emptyList() else (0 until length()).map { getString(it) }
}
