package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private enum class ToolsTab(val title: Int) {
    Terminal(R.string.terminal), Project(R.string.nav_project), Computer(R.string.computer),
}

/** Fixed tabs separate local terminal actions, the project and computer-wide tools.
 * Switching tabs resets only the list position, never the session or its working folder. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SessionTools(
    fleet: Fleet, target: Target, dismiss: () -> Unit, terminal: @Composable ColumnScope.() -> Unit,
) {
    val host = target.host
    val session = target.session
    val document = session.document
    val current = when {
        document != null -> R.string.files
        session.showChat -> R.string.agent_thread
        else -> R.string.terminal
    }
    val tabs = if (host.profile.isBridge) ToolsTab.entries else listOf(ToolsTab.Terminal, ToolsTab.Computer)
    var active by remember(target) { mutableStateOf(ToolsTab.Terminal) }
    ModalBottomSheet(
        onDismissRequest = dismiss, sheetState = rememberBottomSheetState(
            SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded),
        ), containerColor = ink.base, contentColor = ink.text,
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(visibleText(document?.name ?: session.tabTitle), Modifier.weight(1f), fontWeight = FontWeight.SemiBold,
                fontSize = 20.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Tool(G.X, t(R.string.close), onClick = dismiss)
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).selectableGroup()) {
            for (tab in tabs) {
                val selected = tab == active
                Box(Modifier.weight(1f).testTag("tools-" + tab.name.lowercase()).heightIn(min = 48.dp)
                    .selectable(selected, role = Role.Tab) { active = tab }, contentAlignment = Alignment.Center) {
                    Text(t(if (tab == ToolsTab.Terminal) current else tab.title), fontSize = 14.sp, lineHeight = 19.sp,
                        modifier = Modifier.padding(horizontal = 3.dp, vertical = 7.dp),
                        textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (selected) ink.tint else ink.muted)
                    Spacer(Modifier.align(Alignment.BottomCenter).fillMaxWidth(.72f)
                        .height(2.dp).background(if (selected) ink.tint else Color.Transparent))
                }
            }
        }
        HorizontalDivider(color = ink.hairline)
        key(active) {
            Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState())
                .padding(start = 16.dp, top = 14.dp, end = 16.dp, bottom = 26.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                when (active) {
                    ToolsTab.Terminal -> terminal()
                    ToolsTab.Project -> ProjectTools(fleet, target, dismiss)
                    ToolsTab.Computer -> ComputerTools(fleet, host, session, dismiss)
                }
            }
        }
    }
}

@Composable
private fun ProjectTools(fleet: Fleet, target: Target, dismiss: () -> Unit) {
    val session = target.session
    val host = target.host
    val ready = target.selected && session.facts.exitStatus == null
    fun launch(page: () -> Panel) {
        dismiss()
        if (target.selected && !fleet.locked && fleet.selected === host) fleet.open(page())
        else host.notice = R.string.target_changed
    }
    Group {
        Detail(t(R.string.files), Modifier.testTag("quick-files"), icon = G.Folder,
            enabled = host.interactive) {
            if (host.canUseFiles) launch { FileBrowser(host, session) }
            else {
                host.notice = R.string.file_sftp_missing
                launch { Panel.Manage(host) }
            }
        }
        Rule()
        OpenProjectFile(fleet, session, dismiss)
        Rule()
        Detail(t(R.string.changes), Modifier.testTag("quick-changes"), icon = G.GitPullRequest, enabled = ready) {
            launch { ReviewPage(session) }
        }
        Rule()
        Detail(t(R.string.workspaces), Modifier.testTag("quick-workspaces"), icon = G.Folders, enabled = ready) {
            launch { WorkspacePage(session) }
        }
    }
    Group {
        NewAgentTab(fleet, session, dismiss)
        Rule()
        Detail(t(R.string.program_title), Modifier.testTag("open-program"), icon = G.CirclePlay,
            subtitle = t(R.string.program_entry), enabled = ready) { launch { OpenProgram(session) } }
    }
    Group {
        Detail(t(R.string.browser), Modifier.testTag("quick-browser"), icon = G.Globe) {
            dismiss()
            fleet.open(BrowserPage(host))
        }
        Rule()
        Detail(t(R.string.servers), Modifier.testTag("quick-servers"), icon = G.Server,
            enabled = host.canReadServices) {
            dismiss()
            fleet.open(ServicesPage(host))
        }
        Rule()
        Detail(t(R.string.web_ports), Modifier.testTag("quick-ports"), icon = G.Cable) {
            dismiss()
            fleet.open(PortsPage(host))
        }
    }
}

@Composable
internal fun ComputerTools(fleet: Fleet, host: Computer, session: Session? = null, dismiss: () -> Unit = {}) {
    fun launch(page: Panel) { dismiss(); fleet.open(page) }
    Group {
        LiveLink(fleet, host, dismiss = dismiss)
        Rule()
        SimulatorLink(fleet, host, dismiss)
        if (session != null && host.profile.isBridge) {
            Rule()
            DesktopTabsLink(fleet, session, dismiss)
        }
    }
    if (session == null || !host.profile.isBridge) Group {
        if (host.canUseFiles) {
            Detail(t(R.string.files), Modifier.testTag("quick-files"), icon = G.Folder, enabled = host.interactive) {
                launch(FileBrowser(host, session))
            }
            Rule()
        }
        Detail(t(R.string.browser), Modifier.testTag("quick-browser"), icon = G.Globe) { launch(BrowserPage(host)) }
        Rule()
        Detail(t(R.string.servers), Modifier.testTag("quick-servers"), icon = G.Server, enabled = host.canReadServices) {
            launch(ServicesPage(host))
        }
        Rule()
        Detail(t(R.string.web_ports), Modifier.testTag("quick-ports"), icon = G.Cable) { launch(PortsPage(host)) }
    }
    if (host.profile.isBridge) Group {
        Detail(t(R.string.inbox), Modifier.testTag("quick-inbox"), icon = G.MessagesSquare) { launch(Mailbox(fleet)) }
        Rule()
        Detail(t(R.string.activity), Modifier.testTag("quick-activity"), icon = G.Activity) { launch(Panel.Activity) }
    }
    Group {
        for (section in LibrarySection.entries) {
            if (section != LibrarySection.entries.first()) Rule()
            Detail(t(section.title), Modifier.testTag("quick-" + section.name.lowercase()), icon = section.icon) {
                launch(AgentLibrary(host, section))
            }
        }
    }
    ToolLinks(fleet, host)
}
