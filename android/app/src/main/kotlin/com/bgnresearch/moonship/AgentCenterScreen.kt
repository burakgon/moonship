package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Only used if there is no active, verified working folder yet. */
@Composable
internal fun AgentCenterScreen(fleet: Fleet, page: AgentCenter) {
    val host = page.host
    val source = page.folder
    val allow = localNetwork()
    Page(t(R.string.agents), fleet::back, host.profile.name, tools = {
        Tool(G.MessagesSquare, t(R.string.inbox), Modifier.testTag("agent-center-inbox")) {
            fleet.open(Mailbox(fleet))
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
            page.busy -> Detail(t(R.string.agent_context_busy), end = { CircularProgressIndicator(Modifier.size(22.dp)) })
            page.uncertain || page.problem != null || source?.selected == false || page.waitingForFolder -> {
                ErrorNote(t(page.problem ?: R.string.prompt_reselect))
                if (page.folders.isNotEmpty()) Action(t(R.string.agent_select_folder),
                    Modifier.testTag("agent-context"), G.Folder) { page.selecting = true }
                Action(t(R.string.start_sessions), Modifier.testTag("agent-sessions"), G.List, secondary = true) {
                    fleet.open(Panel.Terminals(host))
                }
            }
            else -> {
                Spacer(Modifier.height(16.dp))
                Glyph(G.Bot, size = 36.dp)
                Text(t(R.string.prompt_start), fontWeight = FontWeight.SemiBold, fontSize = 24.sp, lineHeight = 30.sp)
                if (source == null) {
                    CopyText(t(R.string.prompt_prepare))
                    CopyText(t(R.string.prompt_empty_note))
                } else Detail(source.session.facts.label, Modifier.testTag("agent-context"),
                    subtitle = source.folder, icon = G.Folder) { page.selecting = true }
                Action(t(if (source == null) R.string.prompt_create else R.string.continue_action),
                    Modifier.testTag("agent-center-chat"), G.ArrowRight, enabled = page.canChoose) {
                    page.start(fleet, AgentStart.Chat, source)
                    // The explicit "Open terminal and write" button authorizes only an empty shell.
                    if (source == null) page.choice?.let { page.open(fleet, it) }
                }
                Spacer(Modifier.height(6.dp))
                Detail(t(R.string.prompt_terminal), Modifier.testTag("agent-center-tab"), icon = G.SquareTerminal,
                    enabled = page.canChoose) { page.start(fleet, AgentStart.Tab, source) }
            }
        }
        Detail(t(R.string.prompt_setup), Modifier.testTag("agent-center-setup"), icon = G.Settings) {
            fleet.open(AgentLibrary(host, LibrarySection.Setup))
        }
    }
    page.choice?.let { request ->
        Confirm(t(R.string.agent_new_context), t(R.string.agent_context_detail, host.profile.name),
            t(R.string.agent_context_open), page::cancel) { page.open(fleet, request) }
    }
    if (page.selecting) AgentFolderSheet(fleet, page.folders, source, { page.selecting = false }) {
        page.choose(fleet, it)
    }
}

@Composable
internal fun AgentFolderSheet(
    fleet: Fleet, folders: List<AgentFolder>, source: AgentFolder?, close: () -> Unit, choose: (AgentFolder) -> Unit,
) {
    Sheet(t(R.string.prompt_selection), close) {
        CopyText(t(R.string.prompt_folder_note))
        if (folders.isNotEmpty()) Group {
            folders.forEachIndexed { index, item ->
                if (index > 0) Rule()
                Detail("#${item.session.id}  " + item.session.facts.label,
                    Modifier.testTag("agent-pick-${item.session.id}"), icon = G.Folder,
                    subtitle = item.folder, end = { if (item.selected && source?.selected == true) Glyph(G.Check) }) {
                    choose(item)
                }
            }
        }
        if (source != null && source.selected) {
            Detail(t(R.string.workspaces), Modifier.testTag("agent-open-workspace"),
                subtitle = t(R.string.project_open_folder), icon = G.Folders) {
                close()
                if (source.selected) fleet.open(WorkspacePage(source.session))
            }
        }
        Detail(t(R.string.start_sessions), Modifier.testTag("agent-sessions"), icon = G.List) {
            close()
            fleet.selected?.let { fleet.open(Panel.Terminals(it)) }
        }
    }
}
