package com.bgnresearch.moonship

import android.view.accessibility.AccessibilityManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.QUIET
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A tab that is to be closed, and the helpers it has at that moment: another can come up before the question stands there. */
internal class CloseIntent(val target: Target) {
    val helpers = target.host.sidebar.helpers(target.id).mapNotNull(target.host.sessions::get)
    val name = visibleText(target.session.tabTitle)

    companion object {
        /** What is to be asked before [session]'s tab closes, if anything is. One that is closing already needs no Undo any more. */
        fun of(session: Session, ask: (CloseIntent) -> Unit) {
            val host = session.host
            if (host.pendingClose?.session === session) host.finishClose() else if (!session.closing) ask(CloseIntent(Target(session)))
        }
    }
}

/** Words or files in one of its fields, messages that wait in its chat, or notes on a plan there, which nobody has yet: they go with the tab. */
internal val Session.holdsWords: Boolean get() {
    val room = host.chat(id) ?: host.talk(id)
    return draft.isNotBlank() || room != null && (room.writing.unsaid || room.waiting.isNotEmpty() || room.asks.plans.book.holdsWords)
}

internal fun Session.unwrittenFiles(untitled: String): Set<String> = buildSet {
    for (tab in documents) if (tab.dirty || tab.saving) add(tab.shown)
    for (editor in projectDrafts) if (editor.dirty || editor.requiresCheck) add(editor.shown)
    fileDraft?.let { if (it.changed || it.uncertain) add(it.name.ifBlank { untitled }) }
}

/** Closes a tab that was asked to close. Where nothing would be lost with it that Undo does not bring back it goes at once; one in which
 * a program runs, whose helpers are open or that holds what was not sent or saved is asked about first, with all of that by name. */
@Composable
internal fun TerminalClosePrompt(fleet: Fleet, intent: CloseIntent, cancel: () -> Unit) {
    val context = LocalContext.current
    val target = intent.target
    val host = target.host
    val helpers = intent.helpers
    val untitled = t(R.string.file_new)
    val files = target.session.unwrittenFiles(untitled)
    val words = (helpers + target.session).any { it.holdsWords }
    var foreground by remember(intent) { mutableStateOf<Reply.Foreground?>(null) }
    var asks by remember(intent) { mutableStateOf(false) }
    fun close(with: List<Session>) {
        val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
        cancel()
        if (fleet.locked || fleet.lookup(host.id) !== host || host.sessions[target.id] !== target.session || target.session.closing) return
        // Whoever closes a tab here has done with the one that was closing on another computer.
        for (other in fleet.saved) if (other !== host) other.finishClose()
        // One of them may have ended since it was asked.
        val there = with.filter { host.sessions[it.id] === it }.map { it.id }
        if (!host.scheduleClose(target.id, there, accessible)) host.unclosed = intent.name
    }
    LaunchedEffect(intent) {
        if (!target.valid) {
            cancel()
            fleet.notice = if (host.interactive) R.string.target_changed else R.string.project_offline
            return@LaunchedEffect
        }
        // The question comes with what it has to say; a computer that takes its time to answer is not waited for longer than this.
        val late = launch {
            if (host.profile.isBridge) delay(QUIET)
            asks = true
        }
        val answer = if (!host.profile.isBridge) null else try {
            host.request(Request.foreground(target.id)) as? Reply.Foreground
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // What runs there is not known: the question says so.
            null
        }
        late.cancel()
        if (!asks && closesAtOnce(answer?.running, helpers.size, files.size, words)) close(emptyList())
        else {
            if (target.valid) foreground = answer
            asks = true
        }
    }
    if (!asks) return
    val answers = buildList {
        add(Answer(t(R.string.session_close_tab), "confirm-action") { close(helpers) })
        if (helpers.isNotEmpty()) add(Answer(t(R.string.session_keep_helpers), "keep-helpers", danger = false) { close(emptyList()) })
    }
    AskBeside(t(R.string.session_close_title, intent.name), answers, cancel, "close-tab", closeLines(target.session, foreground, files, helpers, words, untitled))
}

/** Whether a tab goes without a question. [running] is what its computer says of it, and nothing where it does not say. */
internal fun closesAtOnce(running: Boolean?, helpers: Int, files: Int, words: Boolean) = running == false && helpers == 0 && files == 0 && !words

/** What closing a tab ends or loses, each in a line of its own. */
@Composable
private fun closeLines(session: Session, foreground: Reply.Foreground?, files: Set<String>, helpers: List<Session>, words: Boolean, untitled: String): List<String> = buildList {
    val facts = session.facts
    val agent = if (facts.status.isEmpty() && !facts.conversation && session.id !in session.host.sidebar.chats) null else AgentProgram.told(facts.app, facts.program)?.label
    val program = agent ?: foreground?.program?.let { visibleText(it.take(80)).agentTitle() }.orEmpty()
    when {
        session.ended || foreground?.running == false -> Unit
        session.raw && session.shellMode.multiplexer -> add(t(R.string.session_close_detaches))
        foreground == null || program.isEmpty() -> add(t(R.string.session_close_may_run))
        else -> add(t(R.string.session_close_runs, program))
    }
    if (words) add(t(R.string.session_close_words))
    if (files.isNotEmpty()) add(t(R.string.session_close_files, files.joinToString(transform = ::visibleText)))
    if (helpers.isNotEmpty()) add(pluralStringResource(R.plurals.session_helpers, helpers.size, helpers.size, helpers.joinToString { visibleText(it.tabTitle) }))
    val theirs = helpers.flatMap { it.unwrittenFiles(untitled) }
    if (theirs.isNotEmpty()) add(t(R.string.session_close_helper_files, theirs.joinToString(transform = ::visibleText)))
}
