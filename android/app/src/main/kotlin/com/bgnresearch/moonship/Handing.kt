package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside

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

/** What becomes of words for one of a workspace's agents. */
internal sealed interface Handing {
    /** No agent is there. */
    data object Copied : Handing
    /** Each of them asks something: what comes to one that does could be taken for the answer. */
    data object AnswerFirst : Handing
    /** One of these gets them, and the person says which where there are several: the one in front first, then the one the workspace opens with. */
    data class To(val agents: List<Int>) : Handing

    companion object {
        fun of(agents: List<Facts>, front: Int?, opens: Int?): Handing {
            val free = agents.filter { it.status != "blocked" && it.openAsyncQuestions == 0 }.map { it.id }
            return when {
                agents.isEmpty() -> Copied
                free.isEmpty() -> AnswerFirst
                else -> To(free.sortedBy { if (it == front) 0 else if (it == opens) 1 else 2 })
            }
        }
    }
}

/** Words for an agent of [ws], until the person has said which. [taken] is told once they are with one. */
internal class WordsForAgent(val host: Computer, val ws: WorkspaceInfo, val text: String, val taken: () -> Unit) {
    /** As its agents stand now: one can begin to ask, or close, while the question is open. */
    fun handing(): Handing {
        val agents = ws.terminals.mapNotNull(host.sessions::get).filter { !it.closing && !it.ended }.map { it.facts }
            .filter { it.id in host.sidebar.chats || it.id in host.sidebar.talks || AgentProgram.told(it.app, it.program) != null }
        return Handing.of(agents, host.selected, host.projects.destination(ws)?.id)
    }
}

/** What a press hands an agent goes into the field of the workspace's agent, to be read before it is sent: a chat's field
 * (after what is written there), or its prompt in a Terminal without Return. Where that takes nothing now, or would run each line
 * as it comes, it waits in the field over its keys. Of several agents the person says which. Where each of them asks something, that is answered first.
 * Where no agent is, it is copied. [taken] runs once an agent has it. */
internal fun handToAgent(fleet: Fleet, host: Computer, ws: WorkspaceInfo, text: String, taken: () -> Unit = {}) {
    if (text.isBlank()) return
    val words = WordsForAgent(host, ws, text, taken)
    when (val handing = words.handing()) {
        Handing.Copied -> {
            host.app.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Moonship", text))
            fleet.notice = R.string.hand_copied
        }
        Handing.AnswerFirst -> fleet.notice = R.string.hand_answer_first
        is Handing.To -> handing.agents.singleOrNull()?.let { words.give(fleet, it) } ?: run { fleet.handed = words }
    }
}

private fun WordsForAgent.give(fleet: Fleet, id: Int) {
    val session = host.sessions[id] ?: return
    fun into(room: ChatRoom) = room.write(if (room.draft.isBlank()) text else room.draft.trimEnd() + "\n\n" + text)
    val chat = if (id in host.sidebar.chats) host.chat(id) else null
    chat?.let(::into)
    fleet.show(host, id)
    if (chat == null) {
        // Whether a conversation is seen as a chat is settled only as its tab comes to the front.
        val room = if (session.talk.chat) host.talk(id) else null
        if (room != null) into(room) else session.put(text)
    }
    taken()
}

/** Which of the agents gets the words. Whoever closes it gives them to nobody, and is where they were. */
@Composable
internal fun HandingQuestion(fleet: Fleet, words: WordsForAgent) {
    val agents = (words.handing() as? Handing.To)?.agents.orEmpty()
    LaunchedEffect(words, agents.isEmpty()) {
        if (agents.isNotEmpty() || fleet.handed !== words) return@LaunchedEffect
        // Meanwhile each of them asks something, or is gone: that is said as if the words came now.
        fleet.handed = null
        handToAgent(fleet, words.host, words.ws, words.text, words.taken)
    }
    AskBeside(t(R.string.hand_which), agents.mapNotNull(words.host.sessions::get).map { agent ->
        Answer(visibleText(agent.tabTitle), "send-to-${agent.id}", danger = false) { words.give(fleet, agent.id) }
    }, { if (fleet.handed === words) fleet.handed = null }, "send-to")
}
