package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.NoticeOther
import com.bgnresearch.moonship.kit.Notices

/** What stands between the person and the computer of the session, with the way on: it is being reached, it cannot be, it asks for
 * something first. Nothing while it is there. */
@Composable
internal fun Status(fleet: Fleet, host: Computer) {
    if (host.online) return
    val reason = host.failure
    val failure = reason?.takeIf { !host.connecting }
    var keeper by remember { mutableStateOf(false) }
    val connect = connecting(fleet, fleet::connect)
    val message = if (failure != null) t(failure.message()) else if (host.selectedSession?.screen != null)
        t(R.string.terminal_paused) else null
    Row(
        Modifier.fillMaxWidth().background(ink.layer).padding(horizontal = 13.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (host.connecting) CircularProgressIndicator(Modifier.size(17.dp), strokeWidth = 2.dp)
        else Glyph(G.WifiOff, tint = ink.warning)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(host.status(), fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            if (message != null) CopyText(message)
        }
        if (host.connecting) Tool(G.X, t(R.string.stop)) { host.disconnect() }
        else when (failure) {
            Failure.Keeper -> Tool(G.RefreshCw, t(R.string.review_keeper)) { keeper = true }
            Failure.Authentication, Failure.BadKey -> Tool(G.KeyRound, t(R.string.sign_in)) { fleet.signIn(host) }
            Failure.Expired, Failure.Installation, Failure.Identity ->
                Tool(G.ScanQrCode, t(R.string.pair_scan)) { fleet.open(Pairing(true)) }
            else -> Tool(G.RefreshCw, t(R.string.retry)) { connect(host) }
        }
    }
    if (keeper) Confirm(t(R.string.review_keeper), t(R.string.keeper_warning), t(R.string.continue_action),
        { keeper = false }) { keeper = false; host.acceptKeeper() }
}

/** A tab of [host] that closes in a moment, told in the app's one line over whatever foot is there, with Undo: from every place, and
 * for as long as it can be taken back. Only Undo takes it back, the computer going away, or the app leaving the screen; a page that
 * opens or a word about something else does not. "Close Now" is there for a long press and for TalkBack. */
@Composable
internal fun Closing(host: Computer, notices: Notices) {
    val item = host.pendingClose
    val session = item?.session
    val said = session?.let { t(R.string.frame_closing, visibleText(it.tabTitle)) }.orEmpty()
    val undo = t(R.string.frame_undo)
    val now = t(R.string.frame_close_now)
    DisposableEffect(item, notices) {
        if (item == null || session == null) return@DisposableEffect onDispose { }
        val notice = Notice(said, undo, due = item.due, whole = item.duration, tag = "closing", actionTag = "undo-close-${session.id}",
            other = NoticeOther(now, "finish-close-${session.id}", danger = true) { if (host.pendingClose === item) host.finishClose(session.id) }) {
            if (host.pendingClose === item) host.cancelClose()
        }
        notices.say(notice)
        onDispose { notices.drop(notice) }
    }
}
