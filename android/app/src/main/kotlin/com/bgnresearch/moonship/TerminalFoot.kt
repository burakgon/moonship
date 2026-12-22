package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import com.bgnresearch.moonship.kit.foot

/** What stands under a Terminal, one thing at a time: what was not sent, how its program ended, the words that are looked for, the
 * way through what it said before, else the keys. In Full Screen the keys are there only with the keyboard.
 *
 * Its height is the Terminal's: the program is told of every change and draws itself anew. What comes in passing lies over it. */
@Composable
internal fun SessionFoot(state: WorkspaceState, session: Session) {
    val host = state.host
    val writing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val code = session.facts.exitCode
    Column(Modifier.foot()) {
        when {
            session.issue != null -> {
                val issue = if (session.issue == InputIssue.Uncertain) R.string.terminal_unconfirmed
                    else R.string.terminal_missed
                Detail(t(R.string.terminal_continue), Modifier.testTag("terminal-continue"), subtitle = t(issue),
                    icon = G.CircleExclamationPoint, tone = ink.warning,
                    enabled = session.ready && host.interactive) { session.acknowledge() }
            }
            code != null || session.ended -> Detail(
                if (code == null) t(R.string.ended) else t(R.string.terminal_end, code),
                icon = G.CircleStop, end = {
                    Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) {
                        host.projects.newTerminal(state.fleet, session)
                    }
                    Tool(G.X, t(R.string.close), enabled = host.interactive) { state.closing = CloseIntent(Target(session)) }
                },
            )
            state.finding?.session === session -> FindBar(state, session)
            session.showChat -> Unit
            session.history != null -> HistoryBar(state, session)
            !host.fullScreen || writing -> KeyShelf(state, session, writing)
        }
    }
}
