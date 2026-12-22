package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.LocalFootEdge
import com.bgnresearch.moonship.kit.RoundControl
import com.bgnresearch.moonship.kit.overFoot
import com.bgnresearch.moonship.kit.tells
import com.bgnresearch.moonship.kit.yields
import kotlinx.coroutines.delay
import androidx.lifecycle.repeatOnLifecycle

@Composable
internal fun Workspace(fleet: Fleet, host: Computer, back: Boolean = true) {
    val state = remember(host) { WorkspaceState(fleet, host) }
    // A tab its row in the list was asked to close: here it asks whether to, as for its own tab, and can be undone.
    LaunchedEffect(fleet.closeAsked) {
        val asked = fleet.closeAsked?.takeIf { it.host === host } ?: return@LaunchedEffect
        fleet.closeAsked = null
        if (asked.valid) state.closing = CloseIntent(asked)
    }
    val active = host.selectedSession
    KeyboardWatch(host)
    ShipWatch(host)
    // Panes of a Split are tabs on a phone; a wide screen shows the Split. The width comes from the layout, as
    // BoxWithConstraints would compose all of this inside a measure pass: when the tab on screen changes in the frame
    // that a sheet closes with its keyboard, a Terminal holding the focus would leave there, and Android hands the
    // focus on, Compose searching for it while it measures. That throws, and the tree can then not be let go.
    val density = LocalDensity.current
    var wide by remember { mutableStateOf<Boolean?>(null) }
    val measured = wide
    LaunchedEffect(measured) { if (measured != null) host.expandWorkspace(measured) }
    Box(Modifier.fillMaxSize().onSizeChanged { wide = with(density) { it.width.toDp() } >= 700.dp }) {
        // One surface with the terminal, as in the mock-up: no band around it.
        Column(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color(ink.terminal.background or 0xff000000.toInt()))) {
            // On a phone held sideways the keyboard leaves the work a strip: the head waits until it goes down.
            if (!host.fullScreen) Column(Modifier.yields()) { WorkspaceHeader(state, back) }
            Status(fleet, host)
            val tree = host.group
            // A tab whose Terminal holds a chat opens as the chat, in place of the terminal.
            val live = active?.takeIf { it.document == null && !it.ended }
            val chat = live?.let { host.chat(it.id) }
            // A chat going on as a Terminal shows the agent's own program; the room still listens for its way back.
            chat?.let { LaunchedEffect(it, host.bridge, host.connectionId, host.interactive) { it.attach() } }
            chat?.formQuestion?.let { form -> FormQuestion(chat, form) }
            // A conversation that goes on in its Terminal shows as a chat without a word to its program.
            val talk = live?.takeIf { it.talk.chat }?.let { host.talk(it.id) }
            // Its end brings the Terminal back; a moment without a name is none.
            LaunchedEffect(live, live?.talk?.chat, talk == null, talk?.over) {
                if (live == null || !live.talk.chat || host.chat(live.id) != null || talk != null && !talk.over) return@LaunchedEffect
                delay(1_000)
                host.endTalk(live)
            }
            val room = chat?.takeIf { it.state?.form != "terminal" } ?: talk
            Box(Modifier.fillMaxWidth().weight(1f).onPreviewKeyEvent { state.tabShortcut(it.nativeKeyEvent) }) {
                val document = active?.document
                if (document != null) {
                    key(document) { WorkspaceEditor(fleet, document) }
                } else if (active != null && room != null) {
                    key(room) { ChatScreen(state, active, room) }
                } else if (active != null && tree != null) {
                    TerminalCanvas(state, tree, Modifier.fillMaxSize())
                } else NoTerminal(fleet, host)
                if (host.openingTerminal) {
                    val opening = t(R.string.terminal_opening)
                    Row(Modifier.align(Alignment.BottomCenter).padding(8.dp)
                        .background(ink.raised, RoundedCornerShape(12.dp)).padding(horizontal = 12.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        CircularProgressIndicator(Modifier.size(16.dp), color = ink.tint, strokeWidth = 2.dp)
                        Text(opening, Modifier.tells(opening), fontSize = 14.sp, lineHeight = 18.sp)
                    }
                }
            }
            if (active != null && active.document == null && room == null) SessionFoot(state, active)
        }
        // Full Screen hides every bar, so the way out of it is always there: over the foot, where a thumb is, and over no line of a
        // program that begins at the top.
        val edge = LocalFootEdge.current
        if (host.fullScreen && edge != null) RoundControl(G.Minimize, t(R.string.frame_exit_full), Modifier.overFoot(edge, atEnd = true), "exit-full") { host.full() }
    }
    WorkspaceDialogs(state)
}

/** A Terminal remembers whether its keyboard is up, and brings it back when it is seen anew; who puts it away has it away. Android takes
 * it by itself as the window is made anew, when the device folds or turns: a moment before the old one goes, and again as the new one
 * gets the focus. Then nobody has put it away. */
@Composable
private fun KeyboardWatch(host: Computer) {
    val up = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val focused = LocalWindowInfo.current.isWindowFocused
    val activity = LocalActivity.current
    val seen = remember { SeenKeyboard() }
    LaunchedEffect(focused) { if (focused && seen.since == 0L) seen.since = SystemClock.uptimeMillis() }
    LaunchedEffect(up) {
        val now = SystemClock.uptimeMillis()
        val session = host.selectedSession
        val settled = seen.since > 0 && (seen.own || now - seen.since > 1_500)
        if (up) {
            if (session?.view?.isFocused == true) session.keyboard = true
            seen.own = seen.up == false && seen.since > 0
        } else if (seen.up == true && settled && session?.keyboard == true && !session.recovering && session.error == null) {
            session.keyboard = false
            seen.lost = session
            seen.at = now
        }
        seen.up = up
    }
    DisposableEffect(activity) {
        onDispose { if (activity?.isChangingConfigurations == true && SystemClock.uptimeMillis() - seen.at < 600) seen.lost?.keyboard = true }
    }
}

/** [since] is when the window had the focus first, and [own] whether the keyboard came up after that and is not the last window's.
 * [lost] is the Terminal that lost it last, at [at]. */
private class SeenKeyboard { var up: Boolean? = null; var since = 0L; var own = false; var lost: Session? = null; var at = 0L }

/** Read what comes next for the workspace in front: when it comes to the
 * front, when one of its agents changes, and every 4 seconds while an agent
 * works there and the screen shows. Nothing reads while nobody looks. */
@Composable
internal fun ShipWatch(host: Computer) {
    val row = host.projects.active ?: return
    if (row.id.isEmpty() || !host.interactive) return
    val signals = row.terminals.mapNotNull(host.sessions::get).map { it.signal }
    val working = Signal.Working in signals
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(host, row.id, signals, host.connectionId) {
        host.ships.read(row.id, github = true)
        if (!working) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while (true) {
                delay(4_000)
                host.ships.read(row.id)
            }
        }
    }
}

@Composable
private fun NoTerminal(fleet: Fleet, host: Computer) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        if (host.interactive) Action(t(R.string.new_terminal), icon = G.Plus) {
            if (host.profile.isBridge) host.projects.newTerminal(fleet) else host.openShell()
        }
    }
}
