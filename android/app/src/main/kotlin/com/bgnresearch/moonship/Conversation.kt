package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Only the conversation in this tab can receive a reply. Bind a draft to
 * the exact question so a late update can't silently change its recipient. */
@Composable
internal fun WorkspaceChat(workspace: WorkspaceState, session: Session) {
    val host = session.host
    val book = host.agents
    val draft = book.draft(session.id)
    var rows by remember(session) { mutableStateOf(emptyList<Turn>()) }
    var error by remember(session) { mutableStateOf<Int?>(null) }
    var retry by remember(session) { mutableIntStateOf(0) }
    val scroll = rememberLazyListState()
    val token = host.connectionId
    LaunchedEffect(session, host.interactive, token, host.sidebar.inboxRevision, retry) {
        if (!host.interactive) return@LaunchedEffect
        try {
            book.refresh()
            val receipt = book.receipt(session.id) ?: throw LinkException(Failure.Unsupported)
            val history = book.api.history(receipt, session.id)
            if (token != host.connectionId || host.sessions[session.id] !== session) return@LaunchedEffect
            rows = history
            error = null
            scroll.scrollToItem(rows.lastIndex.coerceAtLeast(0))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (problem: Exception) { error = problem.agentMessage() }
    }
    DisposableEffect(session) { onDispose { draft.recovery?.flush() } }
    Column(Modifier.fillMaxSize().padding(horizontal = 14.dp).testTag("conversation")) {
        LazyColumn(Modifier.weight(1f), state = scroll, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            items(rows, key = { it.id }) { turn ->
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    SelectionContainer { Text(turn.question, Modifier.background(ink.layer, RoundedCornerShape(14.dp)).padding(12.dp)) }
                    Text(turn.agent.agentTitle() + " · " + t(turn.statusLabel), color = ink.muted, fontSize = 13.sp)
                    // A page that it shows stands in its chat.
                    val answer = remember(turn.answer) { VisualLines.without(turn.answer) }
                    if (answer.isNotBlank()) Answer(host, answer)
                }
            }
        }
        ErrorNote(error?.let { t(it) }) { retry++ }
        val turn = rows.lastOrNull()
        if (turn != null && !turn.pending) {
            DraftReview(draft.recovery, draft.text.isEmpty() && draft.editable) { draft.review(it); true }
            if (draft.stale(turn)) ErrorNote(t(R.string.agent_changed)) { draft.readdress(turn) }
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                Field(draft.text, t(R.string.agent_reply), Modifier.weight(1f).testTag("reply"), single = false,
                    enabled = draft.editable, maxLines = 6) { draft.change(it, turn) }
                val message = AgentMessage(turn.parent, turn.agent, draft.text, task = turn.waiting && turn.task,
                    target = session.id, replyTo = draft.replyTo, after = draft.after)
                Tool(G.Send, t(R.string.agent_send), Modifier.testTag("send-reply"),
                    enabled = session.active && host.interactive && !draft.sending && !draft.stale(turn) && message.valid) {
                    if (session.active && token == host.connectionId && host.sessions[session.id] === session &&
                        workspace.fleet.selected === host && rows.lastOrNull() === turn && !draft.sending
                    ) {
                        val request = draft.prepare(message, false)
                        host.scope.launch {
                            try {
                                val sent = book.api.send(request, book.modern == true, turn)
                                if (token == host.connectionId) book.remember(sent)
                                draft.complete(request)
                                retry++
                            } catch (problem: Exception) {
                                draft.failed(request, problem.failure() == Failure.Remote)
                                error = problem.agentMessage(true)
                            }
                        }
                    }
                }
            }
        }
    }
}
