package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun AgentCenterScreen(fleet: Fleet, page: AgentCenter) {
    val host = page.host
    val source = page.folder
    val allow = localNetwork()
    val active = fleet.activityEntries().filter { it.host === host && it.group != ActivityGroup.Offline }
    Page(t(R.string.agents), fleet::back, host.profile.name, tools = {
        Tool(G.List, t(R.string.start_sessions), Modifier.testTag("agent-sessions")) {
            fleet.open(Panel.Terminals(host))
        }
    }) {
        when {
            !host.interactive -> {
                CopyText(host.status())
                Action(t(R.string.connect), icon = G.Plug, busy = host.connecting) {
                    allow { fleet.connect(host) }
                }
            }
            !page.current -> ErrorNote(t(R.string.agent_context_stale)) {
                fleet.back()
                fleet.openAgents(host)
            }
            else -> {
                if (source != null || page.waitingForFolder) Group {
                    val title = source?.let { t(R.string.agent_context) + " · #" + it.session.id }
                    Detail(title ?: t(R.string.agent_select_folder), Modifier.testTag("agent-context"),
                        subtitle = source?.folder, icon = G.Folder, enabled = !page.busy && page.folders.isNotEmpty()) {
                        page.selecting = true
                    }
                }
                if (page.busy) {
                    Detail(t(R.string.agent_context_busy), end = { CircularProgressIndicator(Modifier.size(22.dp)) })
                } else if (page.uncertain || page.problem != null || source?.selected == false || page.waitingForFolder) {
                    ErrorNote(t(page.problem ?: R.string.agent_context_stale))
                    Action(t(R.string.start_sessions), icon = G.List, secondary = true) {
                        fleet.open(Panel.Terminals(host))
                    }
                } else if (source == null) CopyText(t(R.string.agent_context_empty))
                if (source?.session?.facts?.conversation == true) {
                    Action(t(R.string.agent_resume_title), Modifier.testTag("agent-center-resume"),
                        G.MessagesSquare, enabled = page.canChoose) { page.start(fleet, AgentStart.Resume, source) }
                }
                AgentLaunchCard(page, fleet, source)
                if (host.programs.isNotEmpty()) {
                    val names = host.programs.take(5).joinToString(" · ") { it.agentTitle() }
                    CopyText(t(R.string.agent_available) + "  ·  " + names, Modifier.padding(horizontal = 4.dp))
                }
            }
        }
        Group {
            Detail(t(R.string.inbox), Modifier.testTag("agent-center-inbox"), subtitle = t(R.string.agent_inbox_note),
                icon = G.MessagesSquare) { fleet.open(Mailbox(fleet)) }
            Rule()
            Detail(t(R.string.activity), Modifier.testTag("agent-center-activity"), icon = G.Activity) {
                fleet.open(Panel.Activity)
            }
        }
        if (active.isNotEmpty()) {
            Section(t(R.string.agent_recent_work))
            Group {
                active.take(4).forEachIndexed { index, row ->
                    if (index > 0) Rule()
                    val needsInput = row.group == ActivityGroup.Waiting
                    Detail(row.facts.label, icon = if (needsInput) G.Bell else G.Bot,
                        tone = if (needsInput) ink.warning else ink.tint,
                        subtitle = t(row.group.title) + " · #" + row.facts.id) { fleet.openActivity(row) }
                }
            }
        }
        Section(t(R.string.agent_local_tools))
        Group {
            LibrarySection.entries.forEachIndexed { index, section ->
                if (index > 0) Rule()
                Detail(t(section.title), Modifier.testTag("agent-center-" + section.name.lowercase()),
                    icon = section.icon) { fleet.open(AgentLibrary(host, section)) }
            }
        }
    }
    page.choice?.let { request ->
        Confirm(t(R.string.agent_new_context), t(R.string.agent_context_detail, host.profile.name),
            t(R.string.agent_context_open), page::cancel) { page.open(fleet, request) }
    }
    if (page.selecting) Sheet(t(R.string.agent_select_folder), { page.selecting = false }) {
        if (source?.selected == true) Group {
            Detail(t(R.string.workspaces), Modifier.testTag("agent-open-workspace"),
                subtitle = t(R.string.project_open_folder), icon = G.Folders) {
                page.selecting = false
                if (source.selected && page.folder === source) fleet.open(WorkspacePage(source.session))
                else page.problem = R.string.agent_context_stale
            }
        }
        Group {
            page.folders.forEachIndexed { index, item ->
                if (index > 0) Rule()
                Detail("#${item.session.id}  " + item.session.facts.label,
                    Modifier.testTag("agent-pick-${item.session.id}"), icon = G.SquareTerminal,
                    subtitle = item.folder, end = { if (item.selected && source?.selected == true) Glyph(G.Check) }) {
                    page.choose(fleet, item)
                }
            }
        }
    }
}

@Composable
private fun AgentLaunchCard(page: AgentCenter, fleet: Fleet, source: AgentFolder?) {
    Group {
        Row(
            Modifier.fillMaxWidth()
                .background(Brush.linearGradient(listOf(ink.tint.copy(alpha = 0.11f), ink.end.copy(alpha = 0.035f))))
                .clickable(page.canChoose, role = Role.Button) { page.start(fleet, AgentStart.Chat, source) }
                .testTag("agent-center-chat").padding(horizontal = 17.dp, vertical = 19.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(46.dp).clip(RoundedCornerShape(16.dp))
                .background(Brush.linearGradient(listOf(if (page.canChoose) ink.tint else ink.quiet, ink.end))),
                contentAlignment = Alignment.Center) {
                Glyph(G.Bot, tint = ink.onTint, size = 27.dp)
            }
            Column(Modifier.weight(1f).padding(horizontal = 13.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(t(R.string.agent_chat_title), color = if (page.canChoose) ink.text else ink.muted,
                    fontSize = 19.sp, lineHeight = 23.sp, fontWeight = FontWeight.SemiBold)
                CopyText(t(R.string.agent_chat_note))
            }
            Glyph(G.ChevronRight, tint = ink.quiet, size = 18.dp)
        }
        Rule(0.dp)
        Detail(t(R.string.agent_tab_new), Modifier.testTag("agent-center-tab"), icon = G.PanelsTopLeft,
            subtitle = t(R.string.agent_console_note), enabled = page.canChoose) {
            page.start(fleet, AgentStart.Tab, source)
        }
    }
}
