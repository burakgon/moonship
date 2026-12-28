package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** What Claude Code works on until it holds (0.53). */
data class ChatGoal(
    val text: String,
    /** Why it did not hold as it was looked at last; "" where it was not yet. */
    val why: String = "",
    /** It holds: told until the next turn begins. */
    val met: Boolean = false,
) {
    companion object {
        internal fun of(json: JSONObject): ChatGoal? =
            json.optString("text").trim().take(4_000).ifEmpty { null }?.let { ChatGoal(it, json.optString("why").trim().take(2_000), json.opt("met") == true) }
    }
}

/** A long conversation of which nothing is kept at hand any more (0.53): the next message has all of it read again, or, with [first], goes once it is compacted. */
data class ChatCold(val tokens: Long, val first: Boolean) {
    companion object {
        internal fun of(json: JSONObject): ChatCold? = json.tally("tokens")?.takeIf { it > 0 }?.let { ChatCold(it, json.opt("first") == true) }
    }
}

/** A server that a conversation started and that listens now (0.53). [left]: its command is over, and it goes on by itself. */
data class ChatServer(val port: Int, val url: String, val name: String, val left: Boolean, val step: String) {
    companion object {
        internal fun of(json: JSONObject): ChatServer? {
            val port = (json.opt("port") as? Int)?.takeIf { it in 1..65_535 } ?: return null
            return ChatServer(port, json.optString("url").take(2_048).ifEmpty { "http://localhost:$port" }, json.optString("name").trim().take(200), json.optString("by") == "left", json.optString("step"))
        }
    }
}
