package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** A message that has the words looked for, as one line. */
data class SaidMessage(
    /** The person's, or the agent's. */
    val you: Boolean,
    val line: String,
    /** Where the words are in it. */
    val spots: List<IntRange> = emptyList(),
)

/** A conversation in which the words were said, and the messages that have them. */
data class SaidConversation(val conversation: Conversation, val lines: List<SaidMessage>)

/** Whose conversations a computer looks through for what was said, by the names people call the agents. */
data class SearchedAgents(
    /** Whose are read there. */
    val whole: List<String> = emptyList(),
    /** Of whom only the chats that were had there are. */
    val chats: List<String> = emptyList(),
    /** Whose cannot be without a program that is not there. */
    val needs: List<Need> = emptyList(),
) {
    data class Need(val agent: String, val program: String)
}

/** What a computer found, as far as it read: [read] of its [of] conversations, the newest first. */
data class SaidAnswer(
    val found: List<SaidConversation>,
    val read: Int,
    val of: Int,
    /** None of a computer whose Moonship does not say it yet, and reads neither what was said to Pi nor to OpenCode. */
    val agents: SearchedAgents?,
)

/** The computer's Moonship is an earlier one, and does not know what was asked of it. */
val LinkException.unknownThere get() = failure == Failure.Remote && detail == Removal.UNKNOWN

internal fun JSONObject.saidAnswer(): SaidAnswer {
    fun count(name: String) = (opt(name) as? Int ?: 0).coerceAtLeast(0)
    val seen = HashSet<Pair<String, String>>()
    // What is not whole is left out, and the others stay; one it told twice is one.
    val found = getJSONArray("conversations").objects().mapNotNull { row ->
        val lines = (row.opt("hits") as? JSONArray).objects().mapNotNull { it.saidMessage() }
        row.conversation()?.takeIf { lines.isNotEmpty() && seen.add(it.agent to it.id) }?.let { SaidConversation(it, lines) }
    }
    return SaidAnswer(found, count("read"), count("of"), (opt("agents") as? JSONArray)?.searched())
}

private fun JSONObject.saidMessage(): SaidMessage? {
    val line = (opt("line") as? String)?.takeIf { it.isNotEmpty() && it.none(Char::isISOControl) } ?: return null
    val places by lazy { line.places() }
    // They are told in the bytes of the line; one that would begin or end within a letter marks nothing.
    fun place(byte: Any?) = (byte as? Int)?.let(places::getOrNull)?.takeIf { it >= 0 }
    val told = opt("spots") as? JSONArray
    val spots = List(told?.length() ?: 0) { told?.opt(it) as? JSONArray }.mapNotNull { spot ->
        if (spot == null || spot.length() != 2) return@mapNotNull null
        val from = place(spot.opt(0)) ?: return@mapNotNull null
        val to = place(spot.opt(1)) ?: return@mapNotNull null
        if (from < to) from until to else null
    }
    return SaidMessage(opt("you") == true, line, spots)
}

/** For each byte of these words in UTF-8 which letter begins there, and for the one after the last where they end; -1 within a letter. */
private fun String.places(): IntArray {
    val places = IntArray(length * 3 + 1) { -1 }
    var byte = 0
    var at = 0
    while (at < length) {
        places[byte] = at
        val letter = codePointAt(at)
        byte += if (letter < 0x80) 1 else if (letter < 0x800) 2 else if (letter < 0x10000) 3 else 4
        at += Character.charCount(letter)
    }
    places[byte] = length
    return places
}

private fun JSONArray.searched(): SearchedAgents {
    val whole = mutableListOf<String>()
    val chats = mutableListOf<String>()
    val needs = mutableListOf<SearchedAgents.Need>()
    for (agent in objects()) {
        fun text(name: String) = (agent.opt(name) as? String)?.takeIf { it.safeLabel(64) }
        val title = text("title") ?: continue
        val program = text("needs")
        if (program != null) needs += SearchedAgents.Need(title, program) else if (agent.opt("chats") == true) chats += title else whole += title
    }
    return SearchedAgents(whole, chats, needs)
}
