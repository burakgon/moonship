package com.bgnresearch.moonship

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.LocalFootEdge
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.NoticeOther
import com.bgnresearch.moonship.kit.Notices
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.topOfFoot
import kotlinx.coroutines.delay

/** What is in the way of typing into a Terminal, the most pressing first. */
internal enum class InTheWay {
    /** The computer is away; words that did not get through are told in the same line. */
    Away,
    /** The program has ended. */
    Over,
    /** Its agent was put to sleep, wakes, or did not. */
    Asleep,
    /** Words were typed that did not get through, or may not have. */
    Unsent,
    /** The screen stands still until it is asked for again. */
    Stale,
    /** The screen is on its way. */
    Coming,
    /** The command that is being written holds characters that do not show. */
    Hidden;

    companion object {
        /** Of all that is so now, what the line says; nothing where typing works. Only what was typed is told of at once ([unsent], [hidden]):
         * the rest once it has lasted for a moment ([late]), as most of it passes before anyone could read of it. That its agent sleeps does
         * not pass by itself. */
        fun of(online: Boolean, unsent: Boolean, over: Boolean, stale: Boolean, coming: Boolean, late: Boolean, hidden: Boolean = false,
            asleep: Boolean = false): InTheWay? = when {
            !online -> Away.takeIf { unsent || late }
            over -> Over.takeIf { late }
            asleep -> Asleep
            unsent -> Unsent
            late && stale -> Stale
            late && coming -> Coming
            hidden -> Hidden
            else -> null
        }
    }
}

/** What is in the way of typing, over the keys, with the one way on. Without the [connection] where the page says that elsewhere. [hidden]
 * is how many characters of the command being written do not show. */
@Composable
internal fun SessionLine(state: WorkspaceState, session: Session, late: Boolean, connection: Boolean = true, hidden: Int = 0) {
    if (session.closing) return
    val host = state.host
    val issue = session.issue
    val code = session.facts.exitCode
    val way = InTheWay.of(host.online, issue != null, session.over, session.error != null,
        session.recovering || session.screen != null && !session.ready, late, hidden > 0, session.asleep)
    if (way == null || way == InTheWay.Away && !connection) return
    val beside = Modifier.padding(horizontal = Measure.margin).foot()
    val uncertain = issue == InputIssue.Uncertain
    val words = if (issue == null) null else t(if (uncertain) R.string.line_uncertain else R.string.line_unsent)
    val spoken = if (uncertain) t(R.string.line_uncertain_spoken) else null
    when (way) {
        InTheWay.Away -> ConnectionLine(state.fleet, host, beside, LINE, words, spoken)
        InTheWay.Over -> NetLine(Net.Over, if (code == null || code == 0) t(R.string.ended) else t(R.string.terminal_end, code), beside, LINE,
            t(R.string.line_close_tab)) { if (host.interactive) state.close(session) }
        InTheWay.Asleep -> SleepLine(session, beside, LINE)
        InTheWay.Unsent -> {
            val stale = session.error != null
            NetLine(Net.Failed, words.orEmpty(), beside, LINE,
                if (session.ready && host.interactive) t(R.string.line_keep_typing) else if (stale) t(R.string.refresh) else null, spoken) {
                if (session.ready) session.acknowledge() else session.refreshScreen()
            }
        }
        InTheWay.Stale -> NetLine(Net.Failed, t(R.string.line_stale), beside, LINE, t(R.string.refresh)) { session.refreshScreen() }
        InTheWay.Coming -> NetLine(Net.Dialing, t(R.string.line_updating), beside, LINE)
        InTheWay.Hidden -> NetLine(Net.Failed, pluralStringResource(R.plurals.command_hidden, hidden, hidden), beside, LINE, t(R.string.command_remove)) {
            session.command.dropHidden()
        }
    }
}

private const val LINE = "terminal-line"

/** That the agent of [session] sleeps, with the way to wake it; that it wakes; or why it did not. */
@Composable
internal fun SleepLine(session: Session, modifier: Modifier, tag: String) {
    val sleeping = session.host.sleeping
    val wake = { sleeping.wake(listOf(session.id), ofList = false) }
    when (session.facts.sleep) {
        Sleep.Waking -> NetLine(Net.Waking, t(R.string.sleep_waking), modifier, tag, stirred = session.stirred)
        Sleep.NotWoken -> NetLine(Net.Failed, t(R.string.sleep_not_woken, said(session.facts.sleepSays)), modifier, tag, t(R.string.kit_try_again),
            stirred = session.stirred, onAction = wake)
        else -> NetLine(Net.Asleep, t(R.string.sleep_asleep), modifier, tag, t(R.string.sleep_wake), t(R.string.sleep_press_return), session.stirred, onAction = wake)
    }
}

/** What stands between the person and [host], over the foot of its work, with the way on: it is being reached, it cannot be, it asks for
 * something first. [instead] are words that press more now, as those of an input that did not get through; the way on stays the same. A [note]
 * under them says of when that is which one sees. */
@Composable
internal fun ConnectionLine(fleet: Fleet, host: Computer, modifier: Modifier = Modifier, tag: String = "connection", instead: String? = null,
    spoken: String? = null, note: String? = null) {
    val connect = connecting(fleet)
    val name = visibleText(host.profile.name)
    // Where only another computer leads to it and that one is away, that one is what is the matter.
    val first = host.first
    val between = visibleText(first.profile.name)
    var restarted by remember(host) { mutableStateOf(false) }
    @Composable fun line(state: Net, words: String, action: String?, run: () -> Unit = {}) =
        NetLine(if (instead == null) state else Net.Failed, instead ?: words, modifier, tag, action, spoken, note = note, onAction = run)
    val reason = first.failure
    // Beside words of the input it would seem to stop those.
    val stop = if (instead == null) t(R.string.stop) else null
    when {
        // The phone itself has no network: nothing is tried until it has one.
        first.phase == Phase.Waiting -> line(Net.Offline, t(R.string.wait_network), stop) { host.stop() }
        first !== host && first.silent -> line(Net.Offline, t(R.string.net_behind, between, name), t(R.string.kit_try_again)) { connect(first) }
        host.connecting -> line(Net.Dialing, t(if (host.renews) R.string.updates_on else R.string.line_connecting, name), stop) { host.stop() }
        reason == Failure.Keeper -> line(Net.NeedsYou, t(R.string.line_restarted, between), t(R.string.line_review)) { restarted = true }
        reason == Failure.Authentication || reason == Failure.BadKey || first.needsLogin ->
            line(Net.NeedsYou, t(R.string.line_sign_in_needed), t(R.string.line_sign_in)) { fleet.signIn(first) }
        first.forgot -> line(Net.NeedsYou, t(here(R.string.net_forgot, R.string.net_forgot_tablet), between), t(R.string.net_again)) { fleet.network.again(first) }
        reason == Failure.Installation || reason == Failure.Identity || reason == Failure.HostKey ->
            line(Net.NeedsYou, t(R.string.line_another, first.profile.endpoint.networkHost), t(R.string.line_review)) { fleet.open(Panel.Manage(first)) }
        reason == null || reason in UNREACHED -> line(Net.Offline, t(R.string.kit_offline, name), t(R.string.connect)) { connect(host) }
        else -> line(Net.Failed, t(reason.message()), t(R.string.connect)) { connect(host) }
    }
    if (restarted) AskBeside(t(R.string.line_review_question),
        listOf(Answer(t(R.string.continue_action), "$tag-review", danger = false) { first.acceptKeeper() }), { restarted = false }, "$tag-ask",
        listOf(t(R.string.keeper_warning)))
}

/** The computer did not answer, or no longer: that it is not connected says it all. */
private val UNREACHED = setOf(Failure.Offline, Failure.Ended, Failure.Timeout, Failure.Channel, Failure.Refused)

/** That it is [so], and has been for a moment while the app was in front: most of what is in the way passes before anyone could read of it, also
 * as one comes back to the app. [already] where it is nothing new for this one, as in a tab that is opened. */
@Composable
internal fun lasting(so: Boolean, of: Any, already: Boolean = false): Boolean {
    var late by remember(of) { mutableStateOf(so && already) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(of, so, lifecycle) {
        if (!so) late = false
        else if (!late) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            // The app's first picture can take a busy phone longer than that. It stands once the next one begins.
            repeat(2) { withFrameNanos {} }
            delay(450)
            late = true
        }
    }
    return so && late
}

/** What stands between the person and the computer, where the foot does not say it: over the first lines of an older chat, and over the tools
 * at the end of a file. A Terminal says it over its own keys, and a chat over its field. */
@Composable
internal fun BoxScope.Status(fleet: Fleet, host: Computer) {
    val session = host.selectedSession
    if (!lasting(!host.online, host) || session?.let(host::hasKeys) == true) return
    val edge = LocalFootEdge.current
    val place = if (session?.document != null && edge != null) Modifier.topOfFoot(edge)
        else Modifier.align(Alignment.TopCenter).padding(horizontal = Measure.margin, vertical = Measure.gap)
    // It lies on what is read there, whose ground may have its own colour.
    ConnectionLine(fleet, host, place.border(1.dp, Plane.line, RoundedCornerShape(Measure.corner)))
}

/** Whether the foot of [session] is a Terminal's: not under a file, nor where a chat stands in the Terminal's place. */
private fun Computer.hasKeys(session: Session): Boolean {
    if (session.document != null || session.showChat) return false
    if (session.ended) return true
    val chat = chat(session.id)
    return if (chat != null) chat.state?.form == "terminal" else !session.talk.chat || talk(session.id) == null
}

/** A program has words for the clipboard. They are offered in passing and taken only by a press: what a program put there by itself
 * would be pasted somewhere else later. */
@Composable
internal fun OfferedCopy(session: Session, notices: Notices) {
    val offered = session.clipboard ?: return
    val context = LocalContext.current
    val words = t(R.string.line_copy_offered)
    val copy = t(R.string.copy)
    LaunchedEffect(session, offered) {
        if (session.clipboard === offered) session.clipboard = null
        notices.say(Notice(words, copy, tag = "program-copy") { context.copy(offered) })
    }
}

/** A tab of [host] that closes in a moment, or all of a row, told in the app's one line over whatever foot is there, with Undo: over the list, the other tabs and
 * places, and for as long as it can be taken back. A page or a sheet that opens has done with it: it closes then. "Close Now" is there for a
 * long press and for TalkBack. One that is there still, as its computer went away before it was asked, is told of too. */
@Composable
internal fun Closing(host: Computer, notices: Notices) {
    val item = host.pendingClose
    val session = item?.session
    val said = item?.let { t(R.string.frame_closing, it.name) }.orEmpty()
    val undo = t(R.string.frame_undo)
    val now = t(R.string.frame_close_now)
    DisposableEffect(item, notices) {
        if (item == null || session == null) return@DisposableEffect onDispose { }
        val notice = Notice(said, undo, due = item.due, whole = item.duration, tag = "closing", actionTag = "undo-close-${session.id}",
            other = NoticeOther(now, "finish-close-${session.id}", danger = true) { if (host.pendingClose === item) host.finishClose() }) {
            if (host.pendingClose === item) host.cancelClose()
        }
        notices.say(notice)
        onDispose { notices.drop(notice) }
    }
    val left = host.unclosed
    val stands = left?.let { t(R.string.frame_unclosed, it) }
    LaunchedEffect(left) {
        if (left == null || stands == null) return@LaunchedEffect
        if (host.unclosed == left) host.unclosed = null
        notices.say(Notice(stands, failed = true, tag = "tab-not-closed"))
    }
}
