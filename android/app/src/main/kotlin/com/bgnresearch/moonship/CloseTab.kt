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

/** Capture on the user's tap. Another helper can appear before the
 * confirmation window gets its first frame, even on a healthy link. */
internal class CloseIntent(val target: Target) {
    val helpers = target.host.sidebar.helpers(target.id)
    val originals = helpers.map { target.host.sessions[it] }
    val name = visibleText(target.session.tabTitle)
}

private fun Session.unwrittenFiles(untitled: String): Set<String> = buildSet {
    for (tab in documents) if (tab.dirty || tab.saving) add(tab.path)
    for (editor in projectDrafts) if (editor.dirty || editor.requiresCheck) add(editor.path)
    fileDraft?.let { if (it.changed || it.uncertain) add(it.name.ifBlank { untitled }) }
}

/** Closes a tab that was asked to close. Where nothing would be lost with it that Undo does not bring back it goes at once; one in which
 * a program runs, whose helpers are open or that holds what is not saved is asked about first, with all of that by name. */
@Composable
internal fun TerminalClosePrompt(fleet: Fleet, intent: CloseIntent, cancel: () -> Unit) {
    val context = LocalContext.current
    val target = intent.target
    val host = target.host
    val helpers = intent.helpers
    val originals = intent.originals
    val untitled = t(R.string.file_new)
    val files = target.session.unwrittenFiles(untitled)
    var foreground by remember(intent) { mutableStateOf<Reply.Foreground?>(null) }
    var asks by remember(intent) { mutableStateOf(false) }
    fun close(include: Boolean) {
        val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
        cancel()
        if (!target.valid || fleet.lookup(host.id) !== host || fleet.locked || helpers != host.sidebar.helpers(target.id) ||
            helpers.indices.any { originals[it] == null || originals[it] !== host.sessions[helpers[it]] }
        ) fleet.notice = R.string.target_changed
        else {
            // It can be taken back from wherever the person goes meanwhile, so nothing they open or are told stands in its way.
            val scheduled = host.scheduleClose(target.id, helpers, accessible, includeHelpers = include) {
                !fleet.locked && fleet.lookup(host.id) === host
            }
            if (!scheduled) fleet.notice = R.string.target_changed
        }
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
        if (!asks && closesAtOnce(answer?.running, helpers.size, files.size)) close(include = false)
        else {
            if (target.valid) foreground = answer
            asks = true
        }
    }
    if (!asks) return
    val answers = buildList {
        add(Answer(t(R.string.session_close_tab), "confirm-action") { close(include = false) })
        if (helpers.isNotEmpty()) add(Answer(t(R.string.session_close_helpers), "close-helpers") { close(include = true) })
    }
    AskBeside(t(R.string.session_close_title, intent.name), answers, cancel, "close-tab", closeLines(target.session, foreground, files, originals.filterNotNull(), untitled))
}

/** Whether a tab goes without a question. [running] is what its computer says of it, and nothing where it does not say. */
internal fun closesAtOnce(running: Boolean?, helpers: Int, files: Int) = running == false && helpers == 0 && files == 0

/** What closing a tab ends or loses, each in a line of its own. */
@Composable
private fun closeLines(session: Session, foreground: Reply.Foreground?, files: Set<String>, helpers: List<Session>, untitled: String): List<String> = buildList {
    val facts = session.facts
    val agent = if (facts.status.isEmpty() && !facts.conversation && session.id !in session.host.sidebar.chats) null else AgentProgram.told(facts.app, facts.program)?.label
    val program = agent ?: foreground?.program?.let { visibleText(it.take(80)).agentTitle() }.orEmpty()
    when {
        session.ended || foreground?.running == false -> Unit
        session.raw && session.shellMode.multiplexer -> add(t(R.string.session_close_detaches))
        foreground == null || program.isEmpty() -> add(t(R.string.session_close_may_run))
        else -> add(t(R.string.session_close_runs, program))
    }
    if (files.isNotEmpty()) add(t(R.string.session_close_files, files.joinToString(transform = ::visibleText)))
    if (helpers.isNotEmpty()) add(pluralStringResource(R.plurals.session_helpers, helpers.size, helpers.size, helpers.joinToString { visibleText(it.tabTitle) }))
    val theirs = helpers.flatMap { it.unwrittenFiles(untitled) }
    if (theirs.isNotEmpty()) add(t(R.string.session_close_helper_files, theirs.joinToString(transform = ::visibleText)))
}
