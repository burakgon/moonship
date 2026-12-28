package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** Something that is done elsewhere, by a person, before an agent goes on: a sign-in, a button on a page. */
data class ChatWait(val id: String, val says: String, val url: String, val since: Long) {
    internal companion object {
        fun of(json: JSONObject): ChatWait? {
            val id = json.written("id").ifEmpty { return null }
            return ChatWait(id, json.written("says").ifEmpty { return null }, json.written("url", 8_192), json.tally("since") ?: 0)
        }
    }
}

/** An agent that the one of a chat began, and what it asks while it does. */
data class ChatHelper(val id: String,
    /** How its own chat is reached; null where that is no number. */
    val terminal: Int?,
    val agent: String, val name: String,
    /** The first line of what it was asked first. */
    val about: String,
    /** "works", "asks", "done", "failed" or "stopped". */
    val at: String,
    val says: String,
    /** By this its question is answered from the chat that began it; none while it asks nothing. */
    val ask: String?) {
    internal companion object {
        fun of(json: JSONObject): ChatHelper? {
            val id = json.written("id").ifEmpty { return null }
            val agent = json.written("agent")
            return ChatHelper(id, json.opt("terminal")?.toString()?.toIntOrNull()?.takeIf { it > 0 }, agent, json.written("name").ifEmpty { agent }, json.written("about"), json.written("at"),
                json.written("says"), json.written("ask").ifEmpty { null })
        }
    }
}

/** A conversation on its way elsewhere, all of it: [to] an account of the same agent or, where it is of a [computer], to that. */
data class ChatCarry(val to: String, val computer: Boolean,
    /** "packs" or "opens"; to a computer also "waits" for its turn's end, "sends", and "asked", where its agent only asks for it. */
    val at: String,
    val part: Double?,
    /** Why it did not get there, and whether it can be tried once more as it is. */
    val failed: String?, val again: Boolean,
    /** Why its agent asks for it. */
    val why: String) {
    internal companion object {
        fun of(json: JSONObject): ChatCarry? = json.written("to").ifEmpty { null }?.let { to ->
            ChatCarry(to, json.opt("of") == "computer", json.written("at"), (json.opt("part") as? Number)?.toDouble()?.takeIf { it in 0.0..1.0 }, json.written("failed").ifEmpty { null },
                json.opt("again") == true, json.written("why"))
        }
    }
}

/** Where a conversation went on, [at] that time by its computer's clock, in milliseconds. */
data class ChatCarried(val to: String, val computer: Boolean, val session: String, val at: Long,
    /** What is not there as it was here. */
    val said: String) {
    internal companion object {
        fun of(json: JSONObject): ChatCarried? {
            val to = json.written("to").ifEmpty { return null }
            return ChatCarried(to, json.opt("of") == "computer", json.written("session").ifEmpty { return null }, json.tally("at") ?: 0, json.written("said"))
        }
    }
}

/** What would go along to another computer, and where to. */
data class CarryLook(val size: Long, val behind: List<String>, val code: Code?, val folder: String,
    /** That folder is made for it; else the project is there. */
    val made: Boolean,
    /** Why it cannot go. */
    val why: String?) {
    /** The repository it works in, with the files that may hold a key. */
    data class Code(val name: String, val branch: String, val commits: Int, val changed: Int, val keys: List<String>)

    companion object {
        fun of(json: JSONObject): CarryLook {
            val place = json.optJSONObject("place")
            return CarryLook(json.tally("size") ?: 0, json.optJSONArray("behind").strings(), json.optJSONObject("code")?.let { code ->
                Code(code.written("name"), code.written("branch"), (code.tally("commits") ?: 0).coerceAtMost(9999).toInt(), (code.tally("changed") ?: 0).coerceAtMost(99_999).toInt(),
                    code.optJSONArray("private").objects().map { it.written("path", 4096) }.filter { it.isNotEmpty() })
            }, place?.written("folder", 4096).orEmpty(), place?.opt("how") == "made", json.written("why").ifEmpty { null })
        }
    }
}

/** What a computer is asked to have go on: the chat of [terminal] on [from], on the computer [to]. Each is called as the one that is asked knows it, "" that one itself. [go] has it told to go
 * on there at once, [along] are the files that may hold a key and go all the same. */
fun carryOrder(from: String, terminal: Int, to: String, profile: String?, along: List<String> = emptyList(), go: Boolean = false): String =
    JSONObject().put("from", JSONObject().put("on", from).put("terminal", terminal)).put("to", JSONObject().put("on", to).putOpt("profile", profile)).apply {
        if (along.isNotEmpty()) put("private", JSONArray(along))
        if (go) put("go", true)
    }.toString()

/** What an extension in the agent says of itself, in one line; [id] stays while that changes. */
data class ChatSays(val id: String, val text: String) {
    internal companion object {
        fun of(json: JSONObject): ChatSays? = json.written("text").trim().ifEmpty { null }?.let { ChatSays(json.written("id"), it) }
    }
}

/** How much memory an agent takes with all it started, where its computer is short of that. */
data class ChatWeight(val bytes: Long, val text: String) {
    internal companion object {
        fun of(json: JSONObject): ChatWeight? = json.written("text").ifEmpty { null }?.let { ChatWeight(json.tally("bytes") ?: 0, it) }
    }
}
