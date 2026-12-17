package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** A conversation an agent keeps on a computer, closed or not, as `projects conversations` tells it. */
data class Conversation(
    /** The computer's name for its agent: `claude`, `codex` or `antigravity`. */
    val agent: String,
    val id: String,
    /** One line, at most 120 characters. */
    val title: String,
    val folder: String,
    /** When it was last used, in milliseconds since 1970 by the computer's clock. */
    val used: Long,
    /** It can go on as a chat there. */
    val chat: Boolean = false,
    /** A program outside Moonship's tabs may have it open. */
    val running: Boolean = false,
    /** The Terminal there it is open in. */
    val terminal: Int? = null,
) {
    val program get() = AgentProgram.entries.first { it.chatName == agent }

    /** It runs outside the tabs: then it is not started a second time. */
    val elsewhere get() = running && terminal == null
}

/** What `projects resume` answered: the Terminal that has it, and whether it had it before. */
class Resumed(val terminal: Int, val open: Boolean)

/** The agents a computer tells conversations of, by its own names for them; one this phone does not know is left out. */
private val talking = setOf("claude", "codex", "antigravity")

/** Every row that is whole, in the computer's order (newest first); one it told twice, once. */
internal fun JSONObject.conversations(): List<Conversation> {
    val rows = getJSONArray("conversations")
    val seen = HashSet<Pair<String, String>>()
    return List(rows.length()) { (rows.opt(it) as? JSONObject)?.conversation() }.filterNotNull().filter { seen.add(it.agent to it.id) }
}

private fun JSONObject.conversation(): Conversation? {
    fun text(name: String) = (opt(name) as? String)?.takeIf { text -> text.none(Char::isISOControl) }
    val agent = text("agent")?.takeIf { it in talking } ?: return null
    // Sent back as it came when it is resumed.
    val id = text("id")?.takeIf { it.safeLabel(512) } ?: return null
    val title = text("title")?.takeIf { it.isNotEmpty() } ?: return null
    val folder = text("folder")?.takeIf { it.startsWith('/') && it.safeLabel(4096) } ?: return null
    val used = when (val n = opt("used")) {
        is Int -> n.toLong()
        is Long -> n
        else -> return null
    }.takeIf { it >= 0 } ?: return null
    // A Terminal that cannot be one: the row stays, without it.
    val terminal = (opt("terminal") as? Int)?.takeIf { it > 0 }
    return Conversation(agent, id, title, folder, used, opt("chat") == true, opt("running") == true, terminal)
}
