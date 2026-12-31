package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** A conversation an agent keeps on a computer, closed or not, as `projects conversations` tells it. */
data class Conversation(
    /** The computer's name for its agent: `claude`, `codex` and the others of [talking]. */
    val agent: String,
    /** The agent's own id of it, or that of its chat. */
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
    /** It is known from what Moonship keeps of its chat there alone, and opens again as that chat, never in a Terminal. */
    val journal: Boolean = false,
    /** Where it went on since (0.54). */
    val wentOn: WentOn? = null,
    /** The account that has it, by the profile it goes on through, as `claude@work`; empty for the one its agent has as it is installed. None of one that is known by
     * its name alone, and is no row of a computer's list. */
    val profile: String? = null,
) {
    /** The name of the other account, or of the other computer. */
    data class WentOn(val to: String, val computer: Boolean)

    /** Its agent, where the app has a mark of it. */
    val program get() = AgentProgram.chatting(agent)
    /** What people call its agent. */
    val label get() = AgentProgram.called(agent)

    /** It runs outside the tabs: then it is not started a second time. */
    val elsewhere get() = running && terminal == null

    /** What no other row of its computer goes by: a copy of it that another account has may have the same id. */
    val key get() = if (profile.isNullOrEmpty()) "$agent/$id" else "$agent/$id/$profile"

    /** Whether both are the same one of a computer; where one does not say whose it is, by its name. */
    fun same(other: Conversation) = agent == other.agent && id == other.id && (profile == null || other.profile == null || profile == other.profile)
}

/** The one that [agent] calls [id], where no more than that is known: of two accounts that each have one by it, the one that is open. */
fun List<Conversation>.called(id: String, agent: String): Conversation? {
    val named = filter { it.agent == agent && it.id == id }
    return named.firstOrNull { it.terminal != null } ?: named.firstOrNull()
}

/** What `projects resume` answered: the Terminal that has it, and whether it had it before. */
class Resumed(val terminal: Int, val open: Boolean)

/** The agents a computer tells conversations of, by its own names for them; one this phone does not know is left out. */
private val talking = AgentProgram.entries.map { it.chatName }.toSet() + AgentProgram.CHATS.keys

/** Every row that is whole, in the computer's order (newest first); one it told twice, once. */
internal fun JSONObject.conversations(): List<Conversation> {
    val rows = getJSONArray("conversations")
    return List(rows.length()) { (rows.opt(it) as? JSONObject)?.conversation() }.filterNotNull().distinctBy { it.key }
}

internal fun JSONObject.conversation(): Conversation? {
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
    // So is whose it is: a row that would name another's is left out.
    val profile = if (has("profile")) text("profile")?.takeIf { it.safeLabel(512) } ?: return null else ""
    // A Terminal that cannot be one: the row stays, without it.
    val terminal = (opt("terminal") as? Int)?.takeIf { it > 0 }
    return Conversation(agent, id, title, folder, used, opt("chat") == true, opt("running") == true, terminal, opt("journal") == true,
        (opt("wentOn") as? JSONObject)?.let { went -> went.written("to", 256).takeIf { it.isNotEmpty() && it.none(Char::isISOControl) }?.let { Conversation.WentOn(it, went.opt("of") == "computer") } }, profile)
}
