package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.BotProfile
import com.bgnresearch.moonship.bridge.BotSchedule
import com.bgnresearch.moonship.bridge.BotStatus
import com.bgnresearch.moonship.bridge.SavedBot
import kotlinx.coroutines.launch

internal class BotsPage(val host: Computer) : Panel

internal class BotEditor(val host: Computer, val previous: SavedBot? = null) : Panel {
    private val origin = host.bridge
    val current get() = origin != null && host.bridge === origin && host.interactive
    var workspaceId by mutableStateOf(previous?.workspace ?: host.projects.active?.id)
    var name by mutableStateOf(previous?.profile?.name.orEmpty())
    var instructions by mutableStateOf(previous?.profile?.instructions.orEmpty())
    var agent by mutableStateOf(previous?.profile?.agent.orEmpty())
}

@Composable
internal fun BotSchedule.label() = t(when (this) {
    BotSchedule.Manual -> R.string.bot_manual
    BotSchedule.Hourly -> R.string.bot_hourly
    BotSchedule.Daily -> R.string.bot_daily
    BotSchedule.Weekly -> R.string.bot_weekly
})

@Composable
internal fun BotsScreen(fleet: Fleet, page: BotsPage) {
    val host = page.host
    val library = host.projects
    val listing = library.listing
    val scope = rememberCoroutineScope()
    val refresh = { scope.launch { library.refresh() }; Unit }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.bots), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("bots-refresh"),
                enabled = host.interactive && !library.changing, onClick = refresh)
            Tool(G.Plus, t(R.string.bot_add), Modifier.testTag("bot-add"), enabled = library.available) {
                fleet.open(BotEditor(host))
            }
        }
        HorizontalDivider(color = ink.hairline)
        if (library.legacy || !host.interactive) {
            CopyText(t(if (library.legacy) R.string.project_old else R.string.project_offline), Modifier.padding(16.dp))
            return
        }
        if (library.changing) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(library.detail ?: library.failure?.let { t(it) }, refresh)
        LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (listing.bots.isEmpty()) item {
                CopyText(t(R.string.bot_setup_hint))
                if (listing.workspaces.isEmpty()) {
                    Detail(t(R.string.project_add), icon = G.FolderPlus) { fleet.open(AddProject(host)) }
                } else Detail(t(R.string.bot_add), icon = G.Bot, enabled = library.available) { fleet.open(BotEditor(host)) }
            }
            val rows = listing.bots.sortedByDescending { it.status == BotStatus.Waiting }
            items(rows, key = { it.id }) { bot ->
                val workspace = listing.workspaces.firstOrNull { it.id == bot.workspace } ?: return@items
                BotRow(bot, visibleText(workspace.title()), library.draft(bot).isNotBlank()) {
                    fleet.open(BotConversation(host, bot.id))
                }
            }
        }
    }
}

@Composable
private fun BotRow(bot: SavedBot, workspace: String, draft: Boolean, open: () -> Unit) {
    Row(Modifier.fillMaxWidth().testTag("bot-row").clickable(role = Role.Button, onClick = open).padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Glyph(G.Bot, tint = ink.muted)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(bot.profile.name, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
            Text(workspace + " · " + bot.profile.agent.agentTitle(), color = ink.muted,
                fontSize = 13.sp, lineHeight = 18.sp)
            if (bot.status != BotStatus.Ready) BotStateLabel(bot.status)
            if (draft) Text(t(R.string.agent_draft_notice), color = ink.tint, fontSize = 13.sp)
        }
        Text(bot.schedule.label(), Modifier.testTag(if (bot.schedule == BotSchedule.Manual) "bot-manual" else "bot-scheduled"),
            color = ink.muted, fontSize = 13.sp, lineHeight = 18.sp)
        Glyph(G.ChevronRight, tint = ink.quiet, size = 16.dp)
    }
}

@Composable
internal fun BotEditorScreen(fleet: Fleet, page: BotEditor) {
    val host = page.host
    val library = host.projects
    val agents = library.listing.agents
    var picker by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val refresh = { scope.launch { library.refresh() }; Unit }
    val previous = page.previous
    val workspace = library.listing.workspaces.firstOrNull { it.id == page.workspaceId && it.id.isNotEmpty() }
    val changed = previous != null && previous !in library.listing.bots
    val enabled = page.current && library.available && !changed
    val profile = BotProfile(page.name, page.agent, page.instructions)
    Page(t(if (previous == null) R.string.bot_add else R.string.bot_edit), fleet::back, host.profile.name, tools = {
        TextButton(onClick = {
            if (page.current && fleet.panel === page && workspace != null) library.saveBot(fleet, workspace, profile, previous)
        }, enabled = enabled && workspace != null && profile.valid && profile.agent in agents &&
            previous?.profile != profile, modifier = Modifier.testTag("bot-save")) {
            Text(t(if (largeText) R.string.save else R.string.bot_save))
        }
    }) {
        if (!page.current) {
            ErrorNote(t(R.string.project_offline))
            return@Page
        }
        if (library.changing) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (changed) ErrorNote(t(R.string.bot_changed))
        if (previous == null) WorkspaceSelector(host, workspace, enabled) { page.workspaceId = it.id }
        else if (workspace != null) CopyText(visibleText(workspace.title()))
        if (library.listing.workspaces.isEmpty()) Detail(t(R.string.project_add), icon = G.FolderPlus) {
            fleet.open(AddProject(host))
        }
        val badName = page.name.toByteArray().size > 128 || page.name.any { it.isISOControl() }
        Field(page.name, t(R.string.bot_name), Modifier.testTag("bot-name"), invalid = badName,
            enabled = enabled) { page.name = it }
        if (badName) ErrorNote(t(R.string.bot_name_too_long))
        Group {
            Detail(page.agent.agentTitle().ifEmpty { t(R.string.agent_choose) }, Modifier.testTag("bot-agent"),
                icon = G.Bot, enabled = enabled && agents.isNotEmpty()) { picker = true }
        }
        CopyText(t(if (previous == null) R.string.bot_default else R.string.bot_edit_pauses))
        if (previous != null && page.agent != previous.profile.agent) CopyText(t(R.string.bot_change_agent))
        if (agents.isEmpty()) {
            ErrorNote(t(R.string.agent_no_programs), refresh)
            Detail(t(R.string.prompt_setup), icon = G.Settings) { fleet.open(AgentLibrary(host, LibrarySection.Setup)) }
        }
        BotPermissions(page.agent, host)
        val tooLong = page.instructions.toByteArray().size > 4096
        Field(page.instructions, t(R.string.bot_instructions), Modifier.testTag("bot-instructions"),
            single = false, minLines = 3, invalid = tooLong, enabled = enabled) { page.instructions = it }
        if (tooLong) ErrorNote(t(R.string.bot_instructions_too_long))
        else CopyText(t(R.string.bot_ask_hint))
        ErrorNote(library.detail ?: library.failure?.let { t(it) }, refresh)
    }
    if (picker && page.current) Sheet(t(R.string.agent_choose), { picker = false }) {
        CopyText(t(R.string.agent_choose_hint, host.profile.name))
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
            items(agents, key = { it }) { agent ->
                Detail(agent.agentTitle(), Modifier.testTag("bot-agent-$agent"),
                    icon = if (agent == page.agent) G.Check else G.Bot, hint = false) {
                    page.agent = agent
                    picker = false
                }
            }
        }
    }
}

@Composable
internal fun BotPermissions(program: String, host: Computer) {
    if (program.isNotEmpty() && program !in listOf("codex", "claude", "opencode", "pi", "agy")) {
        CopyText(t(R.string.bot_custom, host.profile.name), color = ink.warning)
    }
}
