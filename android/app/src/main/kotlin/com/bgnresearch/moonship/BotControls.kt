package com.bgnresearch.moonship

import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.bgnresearch.moonship.bridge.BotMessage
import com.bgnresearch.moonship.bridge.BotSchedule
import com.bgnresearch.moonship.bridge.SavedBot
import com.bgnresearch.moonship.bridge.WorkspaceInfo

@Composable
internal fun BotDraftReview(fleet: Fleet, page: BotConversation, bot: SavedBot, close: () -> Unit) {
    val host = page.host
    val projects = host.projects
    val workspace = projects.listing.workspaces.firstOrNull { it.id == bot.workspace } ?: return
    Sheet(t(R.string.bot_review_draft), close) {
        CopyText(host.profile.name + " · " + visibleText(workspace.title()))
        Text(bot.profile.name + " · " + bot.profile.agent.agentTitle() + " · " + bot.schedule.label())
        BotStateLabel(bot.status)
        BotPermissions(bot.profile.agent, host)
        Section(t(R.string.bot_instructions))
        Text(bot.profile.instructions)
        if (!page.received(bot)) {
            if (page.error == null) LinearProgressIndicator() else ErrorNote(page.error?.let { t(it) }) { page.refresh++ }
        } else page.messages?.lastOrNull()?.let { latest ->
            Section(t(R.string.bot_latest))
            if (latest.role == BotMessage.Role.Assistant) Answer(host, latest.text) else Text(latest.text)
        }
        Section(t(R.string.bot_unsent))
        Text(page.message)
        Action(t(R.string.bot_keep_draft), Modifier.testTag("bot-review-keep"),
            enabled = page.received(bot) && projects.available) {
            if (fleet.panel === page && page.received(bot)) projects.reviewDraft(bot)
            close()
        }
    }
}

@Composable
internal fun BotControls(
    fleet: Fleet, page: BotConversation, bot: SavedBot, workspace: WorkspaceInfo, close: () -> Unit,
) {
    val host = page.host
    val library = host.projects
    val profile = bot.profile
    if (page.bot != bot) {
        Sheet(profile.name, close) { ErrorNote(t(R.string.bot_changed)) }
        return
    }
    val current = page.current && library.available
    var schedule by remember(bot) { mutableStateOf(false) }
    var approval by remember(bot) { mutableStateOf<BotSchedule?>(null) }
    var removing by remember(bot) { mutableStateOf(false) }
    fun canSchedule() = page.received(bot) && profile.agent in library.listing.agents
    fun apply(interval: BotSchedule) {
        close()
        if (interval != BotSchedule.Manual && !canSchedule()) return
        if (fleet.panel === page && page.current && page.bot == bot) library.schedule(fleet, bot, interval)
    }
    approval?.takeIf { canSchedule() }?.let { interval ->
        Confirm(t(R.string.bot_schedule_prompt, profile.name), t(R.string.bot_schedule_body, interval.label(),
            visibleText(workspace.title()), host.profile.name, profile.agent.agentTitle()),
            t(R.string.bot_schedule_enable), close) { apply(interval) }
        return
    }
    if (removing) {
        Confirm(t(R.string.bot_remove_title, profile.name), t(R.string.bot_remove_body, host.profile.name),
            t(R.string.bot_remove), close, danger = true) {
            close()
            if (fleet.panel === page && page.current && page.bot == bot) library.removeBot(fleet, bot)
        }
        return
    }
    if (schedule) {
        Sheet(t(R.string.bot_schedule), close) {
            CopyText(profile.name + " · " + profile.agent.agentTitle() + " · " + visibleText(workspace.title()))
            CopyText(t(R.string.bot_schedule_hint, host.profile.name))
            BotPermissions(profile.agent, host)
            ErrorNote(page.error?.let { t(it) }) { page.refresh++ }
            Group {
                for (interval in BotSchedule.entries) {
                    val pause = interval == BotSchedule.Manual
                    val active = bot.schedule == interval
                    val label = if (pause && !active) t(R.string.bot_pause) else interval.label()
                    Detail(label, Modifier.testTag("schedule-${interval.minutes}"),
                        icon = if (active) G.CircleCheck else if (pause) G.Pause else G.Clock3,
                        enabled = current && !active && (pause || canSchedule()), hint = false) {
                        if (pause) apply(interval) else approval = interval
                    }
                }
            }
        }
        return
    }
    Sheet(profile.name, close) {
        CopyText(host.profile.name + " · " + visibleText(workspace.folder))
        Detail(t(R.string.bot_schedule), Modifier.testTag("bot-schedule"), icon = G.Clock3,
            subtitle = bot.schedule.label(), enabled = current) { schedule = true }
        if (!bot.editable) CopyText(t(R.string.bot_finish_first))
        Detail(t(R.string.bot_edit), Modifier.testTag("bot-edit"), icon = G.Pencil,
            enabled = current && bot.editable) {
            close()
            if (page.current && page.bot == bot) fleet.open(BotEditor(host, bot))
        }
        Detail(t(R.string.bot_remove), Modifier.testTag("bot-remove"), icon = G.Trash, danger = true,
            enabled = current && bot.editable) { removing = true }
        Section(t(R.string.bot_instructions))
        SelectionContainer { Text(profile.instructions) }
        BotPermissions(profile.agent, host)
    }
}
