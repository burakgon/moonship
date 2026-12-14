package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun QuickTools(
    fleet: Fleet, host: Computer, terminal: Session? = host.selectedSession, hide: () -> Unit = {},
) {
    fun launch(page: Panel) { hide(); fleet.open(page) }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        if (terminal != null && host.profile.isBridge) {
            QuickTool(G.Folders, R.string.workspaces, "workspaces", enabled = host.interactive) {
                launch(WorkspacePage(terminal))
            }
        } else QuickTool(G.List, R.string.terminals, "terminals") { launch(Panel.Terminals(host)) }
        QuickTool(G.Folder, R.string.files, "files", enabled = host.interactive) {
            if (host.canUseFiles) launch(FileBrowser(host, terminal))
            else { hide(); host.notice = R.string.file_sftp_missing; fleet.open(Panel.Manage(host)) }
        }
        if (terminal != null) QuickTool(G.GitPullRequest, R.string.changes, "changes", enabled = host.interactive) {
            launch(ReviewPage(terminal))
        } else QuickTool(G.Laptop, R.string.computer, "computer") { launch(Panel.Manage(host)) }
    }
    if (host.profile.isBridge) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        QuickTool(G.Bot, R.string.agents, "agents", enabled = terminal != null) {
            launch(AgentPage(host, terminal))
        }
        QuickTool(G.MessagesSquare, R.string.inbox, "inbox") {
            launch(Mailbox(fleet))
        }
        QuickTool(G.Activity, R.string.activity, "activity") { launch(Panel.Activity) }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        QuickTool(G.Globe, R.string.browser, "browser") { launch(BrowserPage(host)) }
        QuickTool(G.Server, R.string.servers, "servers", enabled = host.canReadServices) { launch(ServicesPage(host)) }
        QuickTool(G.Cable, R.string.web_ports, "ports") { launch(PortsPage(host)) }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        for (section in LibrarySection.entries) QuickTool(section.icon, section.title, section.name.lowercase()) {
            launch(AgentLibrary(host, section))
        }
    }
}

@Composable
internal fun RowScope.QuickTool(icon: G, label: Int, id: String, enabled: Boolean = true, click: () -> Unit) {
    Column(
        Modifier.weight(1f).heightIn(min = 70.dp).clip(RoundedCornerShape(18.dp))
            .background(ink.tint.copy(alpha = 0.09f)).clickable(enabled, role = Role.Button, onClick = click)
            .testTag("quick-$id").padding(horizontal = 4.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Glyph(icon, tint = if (enabled) ink.tint else ink.quiet)
        Text(t(label), fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center,
            color = if (enabled) ink.text else ink.quiet)
    }
}
