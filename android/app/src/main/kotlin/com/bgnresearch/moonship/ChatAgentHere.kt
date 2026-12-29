package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatHandOver
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatStopper
import com.bgnresearch.moonship.bridge.goesOn
import com.bgnresearch.moonship.bridge.had
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** An agent that can go on in this same chat, with all that was said in it (0.54). [id]: what its computer knows it by, an agent or one of its profiles. */
internal data class AgentHere(val id: String, val name: String,
    /** It was here before the one there now: its own conversation is taken up. */
    val wasHere: Boolean, val profile: AgentProfile?) {
    val program: AgentProgram? get() = profile?.program ?: AgentProgram.chatting(id.substringBefore('@'))
}

/** What is asked before [agent] goes on: these run beside the one there now, and end with it ([ends]); without any it is its Terminal that closes. */
internal class HandOver(val agent: AgentHere, val ends: List<String> = emptyList())

/** Those that can go on here, the ones that were here first. */
internal fun ChatRoom.agentsHere(): List<AgentHere> {
    val chat = state
    if (chat?.can?.contains("agent") != true || outer != null || over) return emptyList()
    val profiles = host.agentProfiles.orEmpty()
    val had = chat.had
    return had.map { one -> AgentHere(one.agent, visibleText(one.name), wasHere = true, profiles.firstOrNull { it.id == one.agent }) } +
        profiles.filter { !it.hidden && it.program.chatName != hello?.agent && host.canChat(it.program) && had.none { one -> one.agent == it.id } }
            .map { AgentHere(it.id, visibleText(it.title), wasHere = false, it) }
}

/** How another agent goes on in the chat, which begins anew for it. */
@Stable
internal class ChatHanding(private val room: ChatRoom) {
    var question by mutableStateOf<HandOver?>(null)
    private var going = false

    /** One of them was chosen. Where the agent there now has its own Terminal, that closes: the person is asked. */
    fun chooses(fleet: Fleet, agent: AgentHere) {
        if (room.follows) question = HandOver(agent) else goes(fleet, HandOver(agent))
    }

    /** It goes on. What runs beside the one there is asked about before it ends. */
    fun goes(fleet: Fleet, asked: HandOver) {
        if (going || room.early()) return
        going = true
        room.problem = null
        val moves = fleet.moves
        val host = room.host
        host.scope.launch {
            try {
                when (val told = room.line.goesOn(asked.agent.id, asked.ends.isNotEmpty())) {
                    is ChatHandOver.Ends -> question = HandOver(asked.agent, told.what.map { visibleText(it) })
                    // One that followed its agent's Terminal stands in another now, in the place of that.
                    is ChatHandOver.Goes -> told.terminal?.takeIf { it != room.terminal }?.let { room.carrying.comes(fleet, host, it, true) { room.carrying.stands(fleet, moves) } }
                }
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { room.problem = refusal.words }
            catch (_: Exception) { room.problem = room.app(R.string.chat_not_sent) }
            finally { going = false }
        }
    }
}

/** The rows that lead to them, in "…" and in the menu of who answers; none where nobody else can. */
@Composable
internal fun agentHereRows(fleet: Fleet, room: ChatRoom): (MenuRows.() -> Unit)? {
    val all = room.agentsHere().ifEmpty { return null }
    val say = appWords()
    val busy = room.state?.working == true
    val inks = all.map { makerInks(it.program).second }
    return {
        fun MenuGroup.row(one: AgentHere) = item(if (one.wasHere) t(R.string.agent_back, one.name) else one.name, null, "agent-here-${one.id}",
            if (busy) t(R.string.carry_stopped) else one.profile?.let { PlanWords.row(room.host.reading(it), say)?.first }, enabled = !busy && room.there,
            mark = { MakerMark(one.program, 18.dp, inks[all.indexOf(one)]) }) { room.handing.chooses(fleet, one) }
        group {
            more(t(R.string.agent_here), G.ArrowLeftRight, "chat-agent-here") {
                val (back, others) = all.partition { it.wasHere }
                group { for (one in back) row(one) }
                group { for (one in others) row(one) }
            }
        }
    }
}

/** The question before it, where something ends by that. */
@Composable
internal fun HandOverQuestion(room: ChatRoom) {
    val fleet = LocalFleet.current
    val asked = room.handing.question ?: return
    val name = asked.agent.name
    AskBeside(t(R.string.agent_goes_on, name), listOf(Answer(t(R.string.agent_go_on, name), "agent-goes-on", danger = asked.ends.isNotEmpty()) { room.handing.goes(fleet, asked) }),
        { room.handing.question = null }, "agent-here-ask",
        listOf(if (asked.ends.isEmpty()) t(R.string.agent_terminal_closes, room.agentName()) else t(R.string.agent_ends, asked.ends.joinToString(", "))))
}

/** "Stopped by Terminal 7 after 2 m": how a turn ended that no person stopped. [time] is empty where it was no second. */
@Composable
internal fun stoppedBy(who: ChatStopper, time: String): String {
    val name = who.terminal?.toString() ?: who.name?.let { visibleText(it) }
    return when {
        who.terminal != null -> if (time.isEmpty()) t(R.string.stopped_terminal, name.orEmpty()) else t(R.string.stopped_terminal_after, name.orEmpty(), time)
        name != null -> if (time.isEmpty()) t(R.string.stopped_named, name) else t(R.string.stopped_named_after, name, time)
        else -> if (time.isEmpty()) t(R.string.stopped_agent) else t(R.string.stopped_agent_after, time)
    }
}
