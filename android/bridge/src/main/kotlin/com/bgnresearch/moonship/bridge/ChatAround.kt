package com.bgnresearch.moonship.bridge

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
