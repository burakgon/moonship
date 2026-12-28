package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** A file chosen for a message, kept in the app until the message has gone. [said] is what there is to say of it as it comes; one that is a long text somebody [pasted] has so many
 * lines. */
internal class ChatFile(
    val name: String, val type: String, val size: Long, val file: File, val image: Bitmap? = null, val said: String? = null, val pasted: Int? = null) {
    fun json(): JSONObject = JSONObject().put("name", name).put("type", type).put("size", size).put("path", file.path).putOpt("pasted", pasted)

    companion object {
        fun of(json: JSONObject) = ChatFile(json.getString("name"), json.optString("type", "application/octet-stream"),
            json.getLong("size"), File(json.getString("path")), pasted = json.optInt("pasted").takeIf { it > 0 })
    }
}

/** A message said and not yet taken by the chat: it waits in the app, through
 * a lost connection and a restart of the app, and goes once, with its key. */
internal class Outgoing(val key: String, val text: String, val files: List<ChatFile>, val now: Boolean,
    /** Files already on the chat's computer (0.29): a message taken back, or a draft of the window's. */
    val kept: List<JSONObject> = emptyList(),
    /** The waiting message it was changed from, */
    val takes: String? = null,
    /** which left the queue for it, from this place; none: it is changed where it waits. */
    val place: Int? = null,
    /** What it is said once for: a message of the conversation that may not have arrived, a plan's stop to go on from. */
    val once: String? = null,
    /** What the chat has to do before it hears this: to plan first, for words after "/plan". */
    val first: JSONObject? = null,
    /** Why it was refused, in the chat's words: then it waits for the person to say it again. */
    val why: String? = null,
    /** It was taken out of a queue that was held, and goes back as it was: it lets nothing go (0.48). */
    val hold: Boolean = false,
    /** The message that was not sent, in whose place it goes (0.48). */
    val instead: String? = null,
    /** The folder the conversation worked in as it was written (0.50): by the time it arrives that may be another. */
    val within: String? = null,
    /** It begins a new conversation with the agent, and is its first message (0.51). */
    val anew: Boolean = false,
    /** The turn that is to end before it goes, by when that began: that one alone, for by then another may run, which nobody stopped. An app that is ended meanwhile knows of none any more. */
    val ends: Long? = null) {
    /** What it says where it can only be told of: its words, or by their names the files it was without any. */
    val told get() = text.trim().ifEmpty { (files.map { it.name } + kept.map { it.optString("name") }).joinToString("\n") }

    fun with(key: String = this.key, takes: String? = this.takes, place: Int? = this.place, why: String? = null, within: String? = this.within) =
        Outgoing(key, text, files, now, kept, takes, place, once, first, why, hold, instead, within, anew, ends)

    fun json(): JSONObject = JSONObject().put("key", key).put("text", text).put("now", now).put("files", JSONArray(files.map { it.json() }))
        .put("kept", JSONArray(kept)).putOpt("takes", takes).putOpt("place", place).putOpt("once", once).putOpt("first", first).putOpt("why", why)
        .apply { if (hold) put("hold", true) }.putOpt("instead", instead).putOpt("in", within).apply { if (anew) put("anew", true) }

    companion object {
        fun of(json: JSONObject) = Outgoing(json.getString("key"), json.optString("text"), json.list("files").map(ChatFile::of),
            json.optBoolean("now", true), json.list("kept"), json.opt("takes") as? String, (json.opt("place") as? Number)?.toInt(),
            json.opt("once") as? String, json.optJSONObject("first"), json.opt("why") as? String, json.optBoolean("hold"), json.opt("instead") as? String, json.opt("in") as? String,
            json.optBoolean("anew"))
    }
}

/** What stands in a chat's field: the words, the files chosen on this phone, and the quotes and files a window put beside them. */
internal data class ChatWritten(val text: String, val files: List<ChatFile> = emptyList(), val quotes: List<JSONObject> = emptyList(),
    val kept: List<JSONObject> = emptyList(),
    /** The card the words were begun under ([ChatAsk.takes]). */
    val card: String? = null,
    /** They are to begin a new conversation. */
    val anew: Boolean = false) {
    val empty get() = text.isBlank() && files.isEmpty() && quotes.isEmpty() && kept.isEmpty()

    fun json(): JSONObject = JSONObject().put("text", text).put("files", JSONArray(files.map { it.json() })).put("quotes", JSONArray(quotes))
        .put("kept", JSONArray(kept)).putOpt("card", card).apply { if (anew) put("anew", true) }

    companion object {
        fun of(json: JSONObject) = ChatWritten(json.optString("text"), json.list("files").map(ChatFile::of).filter { it.file.isFile },
            json.list("quotes"), json.list("kept"), json.opt("card") as? String, json.optBoolean("anew"))
    }
}

/** The same as the chat's computer holds it for every client: without the files that are only on this phone. */
internal class ChatField(val text: String, val quotes: List<JSONObject> = emptyList(), val files: List<JSONObject> = emptyList(),
    /** What stands there is to begin a new conversation (0.51). */
    val anew: Boolean = false) {
    private val beside = quotes.joinToString("\n") + "\n\n" + files.joinToString("\n") + "\n\n" + anew
    val blank get() = text.isBlank() && quotes.isEmpty() && files.isEmpty() && !anew
    override fun equals(other: Any?) = other is ChatField && text == other.text && beside == other.beside
    override fun hashCode() = text.hashCode() * 31 + beside.hashCode()
    override fun toString() = json().toString()

    fun json(): JSONObject = JSONObject().put("text", text).put("quotes", JSONArray(quotes)).put("files", JSONArray(files)).apply { if (anew) put("anew", true) }

    companion object {
        fun of(json: JSONObject) = ChatField(json.optString("text"), json.list("quotes"), json.list("files"), json.optBoolean("anew"))
    }
}

/** A waiting message taken into the field to be changed: where it waited and what it was, to put it back as it was, and what stood in
 * the field [before], which is there again afterwards. */
internal class ChatEditing(
    /** What it goes with once it is put back. */
    val key: String,
    val item: String, val place: Int, val text: String, val files: List<JSONObject>,
    /** It left the queue meanwhile, so that its old words cannot go; else it is changed where it waits. */
    val out: Boolean, val before: ChatWritten) {
    fun with(before: ChatWritten) = ChatEditing(key, item, place, text, files, out, before)

    fun json(): JSONObject = JSONObject().put("key", key).put("item", item).put("place", place).put("text", text).put("files", JSONArray(files))
        .put("out", out).put("before", before.json())

    companion object {
        fun of(json: JSONObject) = ChatEditing(json.getString("key"), json.getString("item"), json.optInt("place"), json.optString("text"),
            json.list("files"), json.optBoolean("out"), ChatWritten.of(json.getJSONObject("before")))
    }
}

/** Words that went with something else than a message: the no to a card, what a compaction is to keep. They are kept until the chat has
 * answered, and are in the field again where it refused them. */
internal class ChatAway(val key: String, val words: String, val request: JSONObject, val card: String? = null) {
    fun json(): JSONObject = JSONObject().put("key", key).put("words", words).put("request", request).putOpt("card", card)

    companion object {
        fun of(json: JSONObject) = ChatAway(json.getString("key"), json.optString("words"), json.getJSONObject("request"), json.opt("card") as? String)
    }
}

private fun JSONObject.list(key: String): List<JSONObject> =
    optJSONArray(key)?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()

/** Where what is written in chats lies on this phone, by name; what is empty is not kept. */
internal interface ChatStore {
    operator fun get(name: String): String?
    operator fun set(name: String, value: String?)
    /** All that begin with [prefix]. */
    fun names(prefix: String): List<String>
}

/** The app's own preferences: the phone has written them out by the time the app is away from the screen. */
internal class ChatPreferences(context: Context) : ChatStore {
    private val file = context.getSharedPreferences("chats", Context.MODE_PRIVATE)
    override fun get(name: String): String? = file.getString(name, null)
    override fun set(name: String, value: String?) = file.edit { if (value.isNullOrEmpty()) remove(name) else putString(name, value) }
    override fun names(prefix: String) = file.all.keys.filter { it.startsWith(prefix) }
}

/** What is written in one chat, kept on this phone by computer and chat until the chat has it. */
internal class ChatKeep(private val store: ChatStore, computer: String, chat: String,
    /** Files of messages under way, in the app's own folder. */
    val folder: File,
    /** The run of the computer's Terminals this chat is in: once they were started anew, a chat without one may only not be back yet. */
    private val run: String? = null) {
    private val prefix = "$computer."
    private var id = prefix + chat

    /** What is kept here is kept as [chat] from here on: the same conversation, which has another name now. Not where something is kept by that name
     * already. */
    fun goesOn(chat: String): Boolean {
        val next = prefix + chat
        if (next == id) return true
        if (WORDS.any { store["$it.$next"] != null }) return false
        for (name in WORDS + BESIDE) {
            store["$name.$next"] = store["$name.$id"]
            store["$name.$id"] = null
        }
        id = next
        return true
    }

    var draft: String
        get() = store["draft.$id"].orEmpty()
        set(value) { store["draft.$id"] = value }
    /** What this phone and the chat last agreed the field holds: what differs from it was written here since. */
    var agreed: ChatField
        // By its older name it is the words alone.
        get() = one("agreed", ChatField::of) ?: ChatField(store["synced.$id"].orEmpty())
        set(value) {
            put("agreed", value.takeUnless { it == ChatField("") }?.json())
            store["synced.$id"] = null
        }
    /** What the computer was told of the field and has not answered for, the oldest first: it may hold any of it all the same. */
    var told: List<ChatField>
        get() = many("told", ChatField::of)
        set(value) = put("told", value.map { it.json() })
    /** What stands beside the words, and the card they were begun under. */
    var beside: ChatWritten
        get() = one("beside", ChatWritten::of) ?: ChatWritten("")
        set(value) = put("beside", value.copy(text = "").takeUnless { it.empty && it.card == null && !it.anew }?.json())
    var editing: ChatEditing?
        get() = one("editing", ChatEditing::of)
        set(value) = put("editing", value?.json())
    var away: List<ChatAway>
        get() = many("away", ChatAway::of)
        set(value) = put("away", value.map { it.json() })
    var outbox: List<Outgoing>
        get() = many("outbox", Outgoing::of)
        set(value) {
            put("outbox", value.map { it.json() })
            store["run.$id"] = run.takeIf { value.isNotEmpty() }
        }
    /** What was chosen and written for the questions of this chat ([QuestionKeeper]). */
    var questions: JSONObject?
        get() = one("questions") { it }
        set(value) = put("questions", value)
    /** How far the form of a server's that is asked now is filled in ([FormFill.json]). */
    var form: JSONObject?
        get() = one("form") { it }
        set(value) = put("form", value)
    /** The card whose page was opened from here: Done answers it, and not a second time to that page. */
    var page: String?
        get() = store["page.$id"]
        set(value) { store["page.$id"] = value }
    /** What was noted on the plans of this chat. */
    var plans: PlanBook
        get() = one("plans", PlanBook::of) ?: PlanBook()
        set(value) = put("plans", value.takeUnless { it == PlanBook() }?.json())
    /** The file a picture is being taken into, until it is here: the camera may end the app, or turn the phone, meanwhile. */
    var shot: File?
        get() = store["shot.$id"]?.let(::File)
        set(value) { store["shot.$id"] = value?.path }
    /** Something said here goes as soon as the chat is there. */
    val sends get() = store["away.$id"] != null || outbox.any { it.why == null }

    /** What was said here and is on its way goes by itself no more, but once the person says so: its words, to be told of. */
    fun stopped(why: String): String? {
        val all = outbox
        outbox = all.map { if (it.why == null) it.with(why = why) else it }
        return all.filter { it.why == null }.joinToString("\n\n") { it.told }.ifEmpty { null }
    }

    private fun put(name: String, value: JSONObject?) { store["$name.$id"] = value?.toString() }
    private fun put(name: String, all: List<JSONObject>) { store["$name.$id"] = if (all.isEmpty()) null else JSONArray(all).toString() }
    private fun <T> one(name: String, read: (JSONObject) -> T): T? =
        try { store["$name.$id"]?.let { read(JSONObject(it)) } } catch (_: Exception) { null }
    private fun <T> many(name: String, read: (JSONObject) -> T): List<T> =
        try { store["$name.$id"]?.let { JSONObject().put("all", JSONArray(it)).list("all").map(read) }.orEmpty() } catch (_: Exception) { emptyList() }

    companion object {
        /** By which names what a person wrote is kept, */
        private val WORDS = listOf("draft", "beside", "editing", "away", "outbox", "questions", "form", "plans")
        /** and what is known of it. */
        private val BESIDE = listOf("agreed", "synced", "told", "run", "shot", "page")

        /** The chats in which something was said in this [run] of [computer] that has not gone. */
        fun said(store: ChatStore, computer: String, run: String): List<String> =
            "run.$computer.".let { prefix -> store.names(prefix).filter { store[it] == run }.map { it.removePrefix(prefix) } }

        /** The [computer] was removed: what is kept of its chats goes with it. */
        fun forget(store: ChatStore, computer: String) {
            for (name in WORDS + BESIDE) for (kept in store.names("$name.$computer.")) store[kept] = null
        }

        fun of(context: Context, computer: String, chat: String, run: String?) = ChatKeep(ChatPreferences(context), computer, chat,
            File(context.filesDir, "chat-outbox/" + chat.map { if (it.isLetterOrDigit() || it == '-') it else '_' }.joinToString("")), run)
    }
}
