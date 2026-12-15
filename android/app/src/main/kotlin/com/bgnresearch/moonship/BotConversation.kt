package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.BotMessage
import com.bgnresearch.moonship.bridge.BotStatus
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.SavedBot
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Keep the draft and transcript pinned to a single authenticated computer.
 * The bot can survive the loss of its live Ask terminal. */
internal class BotConversation(val host: Computer, private val id: String) : Panel {
    private val origin = host.bridge
    private val account = host.accountKey
    val current get() = origin != null && host.bridge === origin && host.interactive && host.accountKey == account
    val bot get() = host.projects.listing.bots.firstOrNull { it.id == id }
    val message get() = if (current) bot?.let(host.projects::draft).orEmpty() else ""
    var refresh by mutableIntStateOf(0)
    var messages by mutableStateOf<List<BotMessage>?>(null)
        private set
    private var historyFor by mutableStateOf<SavedBot?>(null)
    var error by mutableStateOf<Int?>(null)
        private set

    fun received(profile: SavedBot) = current && historyFor == profile && profile == bot && error == null

    suspend fun read(profile: SavedBot) {
        if (!current || profile != bot) return
        // A retry must not make a previous transcript approvable while
        // the fresh read is in flight. SavedBot includes its revision.
        historyFor = null
        error = null
        try {
            val history = ProjectDirectory(host::request).history(id)
            if (current && profile == bot) {
                messages = history
                historyFor = profile
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (problem: Exception) {
            if (current && profile == bot) error = if ((problem as? LinkException)?.failure == Failure.Remote)
                R.string.bot_history_error else problem.projectMessage()
        }
    }

    fun send(fleet: Fleet, profile: SavedBot) {
        if (fleet.panel !== this || !received(profile)) return
        host.projects.runBot(fleet, profile) { refresh++ }
    }
}

@Composable
internal fun BotConversationScreen(fleet: Fleet, page: BotConversation) {
    val host = page.host
    val library = host.projects
    val bot = page.bot
    val workspace = library.listing.workspaces.firstOrNull { it.id == bot?.workspace }
    val scope = rememberCoroutineScope()
    fun refresh() {
        page.refresh++
        scope.launch { library.refresh() }
    }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(bot?.profile?.name ?: t(R.string.bots), listOfNotNull(host.profile.name, bot?.profile?.agent?.agentTitle())
            .joinToString(" · "), { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(G.RefreshCw, t(R.string.refresh), enabled = page.current && !library.changing, onClick = ::refresh)
            val live = bot?.terminal?.let(host.sessions::get)
            if (live != null && page.current && !live.closing) {
                Tool(G.SquareTerminal, t(R.string.bot_terminal), Modifier.testTag("bot-terminal")) {
                    if (page.current && page.bot?.terminal == live.id && host.sessions[live.id] === live) {
                        fleet.show(host, live.id)
                    }
                }
            }
        }
        if (!page.current || bot == null || workspace == null) {
            ErrorNote(t(if (!page.current) R.string.project_offline else R.string.bot_missing))
            return
        }
        val legacyRevision = if (bot.revision == null) host.sidebar.projectsRevision else null
        LaunchedEffect(page, page.refresh, bot, legacyRevision) { page.read(bot) }
        Column(Modifier.widthIn(max = 780.dp).fillMaxSize()) {
            var details by remember { mutableStateOf<SavedBot?>(null) }
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("bot-controls")
                .clickable(role = Role.Button) { details = bot }
                .padding(horizontal = 16.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(visibleText(workspace.title()) + " · " + bot.schedule.label(), Modifier.weight(1f),
                    fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                BotStateLabel(bot.status)
                Glyph(G.ChevronDown, tint = ink.muted, size = 15.dp)
            }
            if (bot.next > 0) Text(t(R.string.bot_next, atTime(bot.next)), Modifier.testTag("bot-next-run")
                .padding(start = 16.dp, end = 16.dp, bottom = 8.dp), fontSize = 13.sp, color = ink.muted)
            details?.let { selected -> BotControls(fleet, page, selected, workspace) { details = null } }
            HorizontalDivider(color = ink.hairline)
            ErrorNote(library.detail ?: (library.failure ?: page.error)?.let { t(it) }, ::refresh)
            if (library.changing || page.messages == null && page.error == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            val history = page.messages.orEmpty()
            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("bot-history"),
                reverseLayout = true, contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.Bottom)) {
                if (history.isEmpty() && page.error == null) {
                    item {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            Section(t(R.string.bot_instructions))
                            Text(bot.profile.instructions)
                            BotPermissions(bot.profile.agent, host)
                            CopyText(t(R.string.bot_first_run))
                        }
                    }
                }
                items(history.asReversed()) { message ->
                    val fromBot = message.role == BotMessage.Role.Assistant
                    Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
                        Text(if (fromBot) bot.profile.name else t(R.string.bot_you),
                            color = if (fromBot) ink.tint else ink.muted, fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold, lineHeight = 18.sp)
                        if (fromBot) Answer(host, message.text) else SelectionContainer { Text(message.text) }
                    }
                }
            }
            BotComposer(page, bot, fleet)
        }
    }
}

@Composable
private fun BotComposer(page: BotConversation, bot: SavedBot, fleet: Fleet) {
    val projects = page.host.projects
    val focus = LocalFocusManager.current
    val waiting = bot.status == BotStatus.Waiting
    val long = page.message.toByteArray().size > 8192
    val installed = bot.profile.agent in projects.listing.agents
    val stale = projects.needsReview(bot)
    var stopping by remember(bot.turn) { mutableStateOf(false) }
    if (stale) {
        var review by remember(bot) { mutableStateOf(false) }
        Detail(t(R.string.bot_review_draft), Modifier.testTag("bot-review"),
            icon = G.TriangleExclamationPoint, tone = ink.warning) {
            focus.clearFocus()
            review = true
        }
        if (review) BotDraftReview(fleet, page, bot) { review = false }
    }
    if (!installed || long) ErrorNote(t(if (long) R.string.bot_message_limit else R.string.bot_no_agent))
    Row(Modifier.fillMaxWidth().background(ink.layer).padding(start = 12.dp, top = 6.dp, bottom = 10.dp, end = 5.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Field(page.message, t(if (waiting) R.string.bot_reply else R.string.bot_message),
            Modifier.weight(1f).testTag("bot-message"), single = false, maxLines = 4,
            invalid = long, enabled = !projects.changing) {
            if (page.current && page.bot == bot) projects.changeDraft(bot, it)
        }
        val run = page.message.isBlank() && !waiting
        if (bot.canStop) Tool(G.CircleStop, t(R.string.bot_stop), Modifier.testTag("bot-stop"),
            color = ink.danger, enabled = projects.available) { stopping = true }
        if (!bot.busy || !bot.canStop) Tool(if (run) G.Play else G.Send, t(if (run) R.string.bot_run else R.string.bot_ask),
            Modifier.testTag("bot-run"),
            enabled = !stale && installed && projects.available && page.received(bot) && bot.accepts(page.message)) {
            focus.clearFocus()
            page.send(fleet, bot)
        }
    }
    if (stopping && bot.canStop) Confirm(t(R.string.bot_stop_title, bot.profile.name),
        t(R.string.bot_stop_body, page.host.profile.name), t(R.string.bot_stop),
        { stopping = false }, danger = true) {
        stopping = false
        if (page.current && fleet.panel === page && page.bot == bot) projects.stopBot(fleet, bot)
    }
}

@Composable
internal fun BotStateLabel(value: BotStatus) {
    val text = t(when (value) {
        BotStatus.Ready -> R.string.bot_ready
        BotStatus.Running -> R.string.bot_running
        BotStatus.Answered -> R.string.bot_answered
        BotStatus.Waiting -> R.string.bot_needs_input
        BotStatus.Cancelled -> R.string.bot_cancelled
        BotStatus.Stopping -> R.string.bot_stopping
        BotStatus.Failed -> R.string.bot_failed
    })
    val color = when (value) {
        BotStatus.Running -> ink.tint
        BotStatus.Answered -> ink.good
        BotStatus.Waiting -> ink.warning
        BotStatus.Failed -> ink.danger
        else -> ink.muted
    }
    Text(text, color = color, fontSize = 13.sp, lineHeight = 18.sp)
}
