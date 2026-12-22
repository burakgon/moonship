package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/** The computer's words where it refused, else this phone's for what went wrong. */
internal fun Computer.wordsOf(error: Exception): String =
    (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
        // A request of a later Moonship that this computer's does not know (0.31) says what to do, never its bare refusal.
        ?.let { if (it == "Unknown Projects command.") app.getString(R.string.git_update_there) else it }
        ?: app.getString(error.failure().message())

/** What a press hands an agent goes into the field of the workspace's agent, to be read before it is sent: a chat's field
 * (after what is written there), or its prompt in a Terminal without Return. Where that takes nothing now, or would run each line
 * as it comes, it waits in the field over its keys. Where no agent is, it is copied. */
internal fun handToAgent(fleet: Fleet, host: Computer, ws: WorkspaceInfo, text: String) {
    if (text.isBlank()) return
    val ids = ws.terminals.filter { id -> host.sessions[id]?.let { !it.closing && !it.ended } == true }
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
