package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/** The computer's words where it refused, else this phone's for what went wrong. */
internal fun Computer.wordsOf(error: Exception): String =
    (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
        // A request of a later Moonship that this computer's does not know (0.31) says what to do, never its bare refusal.
        ?.let { if (it == "Unknown Projects command.") app.getString(R.string.git_update_there) else it }
        ?: app.getString(error.failure().message())

/** The agents that work in a workspace, one for each of their tabs; none for one that is not known by its name. */
internal fun Computer.agentsIn(ws: WorkspaceInfo): List<AgentProgram?> =
    ws.terminals.mapNotNull(sessions::get).filter { !it.closing && !it.ended }.map { it.id to AgentProgram.told(it.facts.app, it.facts.program) }
        .filter { (id, agent) -> agent != null || id in sidebar.chats || id in sidebar.talks }.map { it.second }

/** "Hand to Claude Code": who gets the words, where one agent works there; "an Agent" where several do, or none. Each name has a sentence of its own, as Turkish
 * bends it. */
internal fun handsTo(agents: List<AgentProgram?>): Int = when (agents.singleOrNull()) {
    AgentProgram.Claude -> R.string.hand_claude
    AgentProgram.Codex -> R.string.hand_codex
    AgentProgram.OpenCode -> R.string.hand_opencode
    AgentProgram.Pi -> R.string.hand_pi
    AgentProgram.Antigravity -> R.string.hand_antigravity
    null -> R.string.hand_agent
}

/** Those that words can go to: what comes to one that asks something could be taken for the answer. */
internal fun List<Facts>.free() = filter { it.status != "blocked" && it.openAsyncQuestions == 0 }

/** What a press hands an agent goes into the field of the workspace's agent, to be read before it is sent: a chat's field
 * (after what is written there), or its prompt in a Terminal without Return. Where that takes nothing now, or would run each line
 * as it comes, it waits in the field over its keys. Where each agent there asks something, that is answered first. Where no agent is, it is copied. */
internal fun handToAgent(fleet: Fleet, host: Computer, ws: WorkspaceInfo, text: String) {
    if (text.isBlank()) return
    val agents = ws.terminals.mapNotNull(host.sessions::get).filter { !it.closing && !it.ended }.map { it.facts }
        .filter { it.id in host.sidebar.chats || it.id in host.sidebar.talks || AgentProgram.told(it.app, it.program) != null }
    val ids = agents.free().map { it.id }
    if (ids.isEmpty() && agents.isNotEmpty()) {
        fleet.notice = R.string.hand_answer_first
        return
    }
    val chat = ids.firstOrNull { it in host.sidebar.chats }?.let { id -> host.chat(id)?.let { id to it } }
    val talk = ids.firstOrNull { it in host.sidebar.talks }
    val agent = talk ?: ids.firstOrNull { id -> host.sessions[id]?.facts?.let { AgentProgram.told(it.app, it.program) } != null }
    fun into(room: ChatRoom) = room.write(if (room.draft.isBlank()) text else room.draft.trimEnd() + "\n\n" + text)
    when {
        chat != null -> { into(chat.second); fleet.show(host, chat.first) }
        agent != null -> {
            val session = host.sessions[agent] ?: return
            fleet.show(host, agent)
            // Whether a conversation is seen as a chat is settled only as its tab comes to the front.
            val room = if (session.talk.chat) host.talk(agent) else null
            if (room != null) into(room) else session.put(text)
        }
        else -> {
            host.app.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Moonship", text))
            fleet.notice = R.string.hand_copied
        }
    }
}
