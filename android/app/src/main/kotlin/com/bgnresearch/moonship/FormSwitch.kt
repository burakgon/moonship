package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.*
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
private val Boolean.formSign get() = if (this) S.Chat else S.Prompt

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
 * not go on, in the engine's words. */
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
