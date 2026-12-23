package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Position
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.terminal.TerminalMatch
import com.bgnresearch.moonship.terminal.TerminalPosition
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

private suspend fun Session.find(query: String, previous: TerminalMatch?, backwards: Boolean): TerminalMatch? {
    val live = screen ?: return null
    val edge = TerminalPosition(if (backwards) Long.MAX_VALUE else 0, 0)
    val start = previous?.first?.let {
        if (backwards) it else it.copy(col = it.col + 1)
    } ?: edge
    for (point in listOf(start, edge).distinct()) {
        val hit = if (raw) {
            suspendCancellableCoroutine { cont ->
                val search = live.find(query, point, backwards) { cont.resume(it) }
                cont.invokeOnCancellation { search.close() }
            }
        } else {
            val from = Position(if (point.row == Long.MAX_VALUE) -1 else point.row, point.col)
            val result = host.request(Request.find(id, query, from, backwards)) as? Reply.Match
            result?.hit?.let {
                TerminalMatch(TerminalPosition(it.first.row, it.first.column),
                    TerminalPosition(it.last.row, it.last.column), it.index, it.total)
            }
        }
        if (hit != null) return hit
    }
    return null
}

@Composable
internal fun FindBar(state: WorkspaceState, session: Session) {
    var query by remember(session) { mutableStateOf("") }
    var match by remember(session) { mutableStateOf<TerminalMatch?>(null) }
    var backwards by remember(session) { mutableStateOf(true) }
    var step by remember(session) { mutableIntStateOf(0) }
    var searching by remember(session) { mutableStateOf(false) }
    fun end() { state.finding = null }
    BackHandler { end() }
    DisposableEffect(session) { onDispose { session.view?.showMatch(null) } }
    LaunchedEffect(session, session.screen, query, step) {
        if (query.isEmpty()) { session.view?.showMatch(null); return@LaunchedEffect }
        searching = true
        try {
            if (step == 0) delay(160)
            val result = session.find(query, match, backwards)
            match = result
            session.view?.showMatch(result)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            session.host.notice = error.failure().message()
        } finally { searching = false }
    }
    Column(Modifier.fillMaxWidth().background(ink.layer).padding(horizontal = 8.dp, vertical = 4.dp)) {
        if (query.isNotEmpty() && !searching) CopyText(
            match?.let { "${it.index} / ${it.total}" } ?: t(R.string.no_results),
            Modifier.padding(horizontal = 5.dp),
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            Field(query, t(R.string.terminal_find), Modifier.weight(1f), focus = true, submit = { step++ }) {
                query = it.take(8192)
                match = null
                step = 0
            }
            Tool(G.ChevronUp, t(R.string.previous)) { backwards = true; step++ }
            Tool(G.ChevronDown, t(R.string.next)) { backwards = false; step++ }
            Tool(G.X, t(R.string.close)) { end() }
        }
    }
}
