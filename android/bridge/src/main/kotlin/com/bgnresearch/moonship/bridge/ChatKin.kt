package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** Another conversation of the same computer that this one began from, or that began from this one (0.52). */
data class ChatKin(
    val chat: String,
    val way: Way,
    /** The computer's name for its agent. */
    val agent: String,
    /** What it is called; "" where it has no name. */
    val name: String = "",
    val branch: String = "",
    /** The one here that has it open now. */
    val terminal: Int? = null,
    /** What its agent knows it by: it goes on from there where it is closed. */
    val session: String = "",
    val ended: Boolean = false,
    /** Its agent has no record of it any more. */
    val gone: Boolean = false,
) {
    enum class Way(internal val word: String) { Fork("fork"), Own("own"), Side("side"), Continue("continue") }

    companion object {
        /** One of a way that only a later version knows is passed over. */
        fun of(json: JSONObject): ChatKin? {
            val way = Way.entries.firstOrNull { it.word == json.optString("as") } ?: return null
            val chat = json.optString("chat").ifEmpty { return null }
            return ChatKin(chat, way, json.optString("agent"), json.optString("name").trim().take(200), json.optString("branch").take(200), (json.opt("terminal") as? Int)?.takeIf { it > 0 },
                json.optString("session"), json.opt("ended") == true, json.opt("gone") == true)
        }
    }
}

/** The conversation that one began from, and those that began from it, the newest first. */
class ChatKins(val from: ChatKin?, val came: List<ChatKin>)
