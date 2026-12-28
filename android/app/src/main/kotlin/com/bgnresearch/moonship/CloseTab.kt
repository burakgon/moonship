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
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A tab that is to be closed, with the [others] of its row in the list where that goes with all that is open in it, and the helpers they have at that moment: another can come up before
 * the question stands there. [called] is what the row says. */
internal class CloseIntent(val target: Target, val others: List<Session> = emptyList(), called: String? = null) {
    val tabs = listOf(target.session) + others
    val helpers = tabs.flatMap { target.host.sidebar.helpers(it.id) }.distinct().mapNotNull(target.host.sessions::get)
    val name = called ?: visibleText(target.session.tabTitle)

    companion object {
        /** What is to be asked before [session]'s tab closes, if anything is. One that is closing already needs no Undo any more. */
        fun of(session: Session, ask: (CloseIntent) -> Unit) {
            val host = session.host
            if (host.pendingClose?.session === session) host.finishClose() else if (!session.closing) ask(CloseIntent(Target(session)))
        }

        /** The same of all [tabs] of a row of the list, that of its name first. */
        fun of(tabs: List<Session>, called: String, ask: (CloseIntent) -> Unit) {
            val open = tabs.filterNot { it.closing }
            if (open.isNotEmpty()) ask(CloseIntent(Target(open.first()), open.drop(1), called))
        }
    }
}

/** Words or files in one of its fields, messages that wait in its chat, or notes on a plan there, which nobody has yet: they go with the tab. */
internal val Session.holdsWords: Boolean get() {
    val room = host.chat(id) ?: host.talk(id)
    return draft.isNotBlank() || room != null && (room.writing.unsaid || room.waiting.isNotEmpty() || room.asks.plans.book.holdsWords)
}

/** Closes a tab that was asked to close, or all of a row. Where nothing would be lost with it that Undo does not bring back it goes at once; one in which
 * a program runs, whose helpers are open or that holds what was not sent is asked about first, with all of that by name. What is written in a file stays on
 * this phone, whichever tab it was opened in. */
@Composable
internal fun TerminalClosePrompt(fleet: Fleet, intent: CloseIntent, cancel: () -> Unit) {
    val context = LocalContext.current
    val target = intent.target
    val host = target.host
    val helpers = intent.helpers
    val words = (helpers + intent.tabs).any { it.holdsWords }
    var foregrounds by remember(intent) { mutableStateOf(emptyList<Reply.Foreground?>()) }
    var asks by remember(intent) { mutableStateOf(false) }
    fun close(with: List<Session>) {
        val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
        cancel()
        // One of them may have ended since it was asked.
        fun there(those: List<Session>) = those.filter { host.sessions[it.id] === it }.map { it.id }
        val tabs = there(intent.tabs)
        if (fleet.locked || fleet.lookup(host.id) !== host || tabs.isEmpty() || intent.tabs.any { it.closing }) return
        // Whoever closes a tab here has done with the one that was closing on another computer.
        for (other in fleet.saved) if (other !== host) other.finishClose()
        if (!host.scheduleClose(tabs.first(), there(with), accessible, tabs.drop(1), intent.name)) host.unclosed = intent.name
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
        val answers = intent.tabs.map { tab -> async { host.foreground(tab.id) } }.awaitAll()
        late.cancel()
        if (!asks && closesAtOnce(answers.map { it?.running }, helpers.size, words)) close(emptyList())
        else {
            if (target.valid) foregrounds = answers
            asks = true
        }
    }
    if (!asks) return
    val answers = buildList {
        add(Answer(t(if (intent.others.isEmpty()) R.string.session_close_tab else R.string.close), "confirm-action") { close(helpers) })
        if (helpers.isNotEmpty()) add(Answer(t(R.string.session_keep_helpers), "keep-helpers", danger = false) { close(emptyList()) })
    }
    AskBeside(t(R.string.session_close_title, intent.name), answers, cancel, "close-tab", closeLines(intent, foregrounds, words))
}

/** What runs in the tab [id], as its computer says; none where it does not: the question says so. */
private suspend fun Computer.foreground(id: Int): Reply.Foreground? = if (!profile.isBridge) null else try {
    request(Request.foreground(id)) as? Reply.Foreground
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (_: Exception) {
    null
}

/** Whether the tabs that close go without a question. [running] is what their computer says of each, and nothing where it does not say. */
internal fun closesAtOnce(running: List<Boolean?>, helpers: Int, words: Boolean) = running.all { it == false } && helpers == 0 && !words

/** What closing them ends or loses, each in a line of its own: by what runs in each, of [foregrounds] in their order. */
@Composable
private fun closeLines(intent: CloseIntent, foregrounds: List<Reply.Foreground?>, words: Boolean): List<String> = buildList {
    val helpers = intent.helpers
    if (intent.others.isNotEmpty()) intent.tabs.size.let { add(pluralStringResource(R.plurals.delete_tabs, it, it)) }
    for ((at, session) in intent.tabs.withIndex()) {
        val foreground = foregrounds.getOrNull(at)
        val facts = session.facts
        val agent = if (facts.status.isEmpty() && !facts.conversation && session.id !in session.host.sidebar.chats) null else AgentProgram.told(facts.app, facts.program)?.label
        val program = agent ?: foreground?.program?.let { visibleText(it.take(80)).agentTitle() }.orEmpty()
        val runs = when {
            session.ended || foreground?.running == false -> null
            session.raw && session.shellMode.multiplexer -> t(R.string.session_close_detaches)
            foreground == null || program.isEmpty() -> t(R.string.session_close_may_run)
            else -> t(R.string.session_close_runs, program)
        }
        // Two of one kind are said once.
        if (runs != null && runs !in this) add(runs)
    }
    if (words) add(t(R.string.session_close_words))
    if (helpers.isNotEmpty()) add(pluralStringResource(R.plurals.session_helpers, helpers.size, helpers.size, helpers.joinToString { visibleText(it.tabTitle) }))
}
