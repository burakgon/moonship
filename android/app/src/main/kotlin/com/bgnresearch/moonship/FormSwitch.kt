package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import com.bgnresearch.moonship.bridge.*
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.RoundTarget
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The form the conversation in [session]'s tab is not shown in: true, as a chat; false, in its Terminal. None where
 * the tab has no conversation with two. */
internal fun WorkspaceState.otherForm(session: Session): Boolean? {
    if (session.raw || session.ended || session.document != null) return null
    host.chat(session.id)?.let { return it.state?.form == "terminal" }
    return if (session.id in host.sidebar.talks) !session.talk.chat else null
}

internal val Boolean.formName get() = if (this) R.string.chat_show else R.string.chat_show_terminal

/** The round control at the start of a session's foot, left of a chat's field and of a Terminal's keys: the same conversation the other
 * way, by its sign. It is the computer that changes the form, so the control turns once that did, and not with the press; meanwhile a
 * ring turns in it. What a change would stop is asked about first ([FormQuestions]). Nothing where a tab has one form. */
@Composable
internal fun FormSwitch(state: WorkspaceState, session: Session, modifier: Modifier = Modifier) {
    val asChat = state.otherForm(session) ?: return
    val own = state.host.chat(session.id)
    val changing = own?.formChanging == true || state.asChat?.let { it.target.session === session && it.stopping } == true
    RoundTarget(if (asChat) G.MessagesSquare else G.SquareTerminal, t(asChat.formName), Plane.raised, ink.text, modifier, "workspace-form", enabled = own == null || own.there,
        chosen = null, busy = changing) { state.showForm(Target(session), asChat) }
}

/** What is asked before a conversation goes on in its other form, and why it did not, in its program's own words: for the tab in front,
 * wherever the change was asked for. */
@Composable
internal fun FormQuestions(state: WorkspaceState) {
    val host = state.host
    state.asChat?.takeUnless { it.stopping }?.let { intent ->
        val facts = intent.target.session.facts
        FormQuestion(AgentProgram.told(facts.app, facts.program)?.label ?: t(R.string.chat_agent), asChat = true, doing = null, intent.problem,
            joins = host.chat(intent.target.id) == null, { state.asChat = null }) { state.continueAsChat(intent) }
    }
    val room = host.selectedSession?.let { host.chat(it.id) } ?: return
    room.formQuestion?.let { form ->
        FormQuestion(room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent), form == "chat", room.state?.doing, room.formProblem, joins = false,
            { room.formQuestion = null }) { room.form(form) }
    }
}

/** [joins] where the agent's Terminal gives its place to a chat that goes on with its conversation. */
@Composable
private fun FormQuestion(name: String, asChat: Boolean, doing: String?, problem: String?, joins: Boolean, dismiss: () -> Unit, go: () -> Unit) {
    if (problem != null) AskBeside(t(if (asChat) R.string.form_no_chat else R.string.form_no_terminal),
        listOf(Answer(t(R.string.chat_try_again), "form-confirm", danger = false, run = go)), dismiss, "form", listOf(said(problem)))
    else AskBeside(t(R.string.form_not_done, name), listOf(Answer(t(when {
        joins -> R.string.chat_continue_chat
        asChat -> R.string.chat_stop_show
        else -> R.string.chat_stop_show_terminal
    }), "form-confirm", run = go)), dismiss, "form", listOfNotNull(doing?.let { t(R.string.form_doing, said(it)) }, t(R.string.form_stops)))
}

/** One that goes on in its Terminal only looks different, at once. For a chat its program gives way to the agent's own,
 * or the other way, so one at work is asked about first; one whose turn goes on through it changes at once. */
internal fun WorkspaceState.showForm(target: Target, asChat: Boolean) {
    val room = host.chat(target.id)
    when {
        room == null -> host.showTalk(target.session, asChat)
        asChat && room.keepsItsTurn -> room.form("chat")
        asChat -> continueAsChat(target)
        else -> room.changeForm("terminal")
    }
}

/** An agent in a Terminal that goes on as a chat: asked about first while it works or waits for an answer, and why it did
 * not go on, in the engine's words. [stopping] from the person's word until the chat is there. */
internal class ChatIntent(val target: Target) {
    var problem by mutableStateOf<String?>(null)
    var stopping by mutableStateOf(false)
}

private val Session.atWork get() = signal == Signal.Working || signal == Signal.Waiting

internal fun WorkspaceState.continueAsChat(target: Target) {
    if (!target.valid) return
    val intent = ChatIntent(target)
    if (target.session.atWork) asChat = intent else continueAsChat(intent)
}

/** The Core puts a chat in the Terminal's place that goes on with its Claude Code conversation (tag 60); one that was a
 * chat before comes back. What still works is stopped first, by one Esc as at its own keys: a second would open Claude
 * Code's list of messages. */
internal fun WorkspaceState.continueAsChat(intent: ChatIntent) {
    val target = intent.target
    host.scope.launch {
        intent.problem = null
        intent.stopping = true
        asChat = intent
        try {
            target.check()
            if (target.session.atWork) {
                target.session.write(byteArrayOf(0x1b))
                withTimeoutOrNull(8_000) { snapshotFlow { target.session.atWork }.first { !it } }
                    ?: throw LinkException(Failure.Remote, "Claude Code is working: stop it first.")
            }
            target.check()
            val room = host.chat(target.id)
            if (room != null) room.form("chat")
            else {
                val opening = host.beginOpening() ?: throw LinkException(Failure.Conflict)
                // The computer closes this Terminal once the chat is in its place.
                target.session.closing = true
                try {
                    host.selectOpened((host.request(Request.asChat(target.id)) as Reply.Opened).id, opening)
                } catch (error: Exception) {
                    target.session.closing = false
                    opening.finish()
                    throw error
                }
            }
            asChat = null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val words = (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
            intent.problem = words
            asChat = intent.takeIf { words != null }
            if (words == null) host.notice = error.projectMessage()
        } finally {
            intent.stopping = false
        }
    }
}
