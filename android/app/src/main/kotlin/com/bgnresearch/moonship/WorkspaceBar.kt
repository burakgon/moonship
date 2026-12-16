package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.launch

@Composable
internal fun WorkspaceHeader(state: WorkspaceState) {
    val host = state.host
    val current = host.selectedSession
    val row = host.projects.active
    Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp).heightIn(min = 54.dp).testTag("workspace-heading"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.clip(CircleShape).background(ink.text.copy(alpha = .09f))
            .clickable { state.fleet.home() }.testTag("workspace-back"), verticalAlignment = Alignment.CenterVertically) {
            val label = t(R.string.back)
            Glyph(G.ChevronLeft, Modifier.padding(13.dp).semantics { contentDescription = label }, ink.text)
            val waiting = state.fleet.waiting().size
            if (waiting > 0) Text(waiting.toString(), Modifier.padding(end = 12.dp))
        }
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(row?.displayName ?: host.profile.name, maxLines = 1, overflow = TextOverflow.Ellipsis,
                fontSize = 16.sp, fontWeight = FontWeight.SemiBold, lineHeight = 20.sp)
            if (!row?.branch.isNullOrEmpty()) Text(row!!.branch, maxLines = 1, fontSize = 12.sp,
                lineHeight = 16.sp, color = ink.muted, overflow = TextOverflow.Ellipsis)
        }
        if (current != null) {
            Tool(G.Diff, t(R.string.changes), Modifier.testTag("workspace-changes"), color = ink.text) {
                state.fleet.open(ReviewPage(current))
            }
            Tool(G.Ellipsis, t(R.string.more), Modifier.background(ink.text.copy(alpha = .09f), CircleShape)
                .testTag("workspace-tools"), color = ink.text) { state.actions = Target(current) }
        }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (current != null) TerminalTabs(state, current.id, host.projects.tabs)
        Tool(G.Plus, t(R.string.new_tab_here), Modifier.testTag("workspace-new-tab"), color = ink.muted, enabled = host.interactive) {
            state.launching = true
        }
    }
}

@Composable
internal fun TabMenu(state: WorkspaceState) {
    val host = state.host
    val session = host.selectedSession
    Sheet(t(R.string.new_tab_here), { state.launching = false }) {
        Detail(t(R.string.terminal), Modifier.testTag("launch-shell"), icon = G.SquareTerminal) {
            state.launching = false
            state.stateNewTab()
        }
        if (host.profile.isBridge && session != null) {
            for (command in host.projects.listing.agents.ifEmpty { host.programs }) {
                val program = AgentProgram.named(command) ?: continue
                Detail(program.label, Modifier.testTag("launch-" + command), icon = G.Bot) {
                    state.launching = false
                    val opening = host.beginOpening() ?: return@Detail
                    host.scope.launch {
                        try {
                            val id = AgentTab(session.id, session.workspaceFolder, program).attempt().open(host::request)
                            host.selectOpened(id, opening)
                        } catch (error: Exception) {
                            opening.finish()
                            host.notice = error.projectMessage()
                        }
                    }
                }
            }
        }
        Detail(t(R.string.browser), Modifier.testTag("launch-browser"), icon = G.Globe) {
            state.launching = false
            state.fleet.open(BrowserPage(host))
        }
    }
}

@Composable
internal fun ActionSheet(state: WorkspaceState, target: Target) {
    val host = target.host
    fun dismiss() { state.actions = null }
    fun open(page: Panel) { dismiss(); if (target.selected) state.fleet.open(page) }
    Sheet(target.session.tabTitle, ::dismiss) {
        if (!target.valid) ErrorNote(t(R.string.target_changed))
        else {
            Detail(t(R.string.space_find), Modifier.testTag("terminal-find"), icon = G.Search) {
                dismiss()
                state.finding = target
            }
            if (host.canUseFiles || !target.session.raw) Detail(t(R.string.files), Modifier.testTag("workspace-files"), icon = G.Folder) {
                if (host.canUseFiles) open(FileBrowser(host, target.session)) else open(ProjectFilesPage(target.session))
            }
            Detail(t(R.string.browser), Modifier.testTag("workspace-browser"), icon = G.Globe) { open(BrowserPage(host)) }
            if (host.canReadVideo) Detail(t(R.string.space_screens), Modifier.testTag("workspace-screens"), icon = G.Monitor) {
                open(LivePage(host))
            }
            Detail(t(R.string.space_full), Modifier.testTag("workspace-full"), icon = G.Fullscreen) { dismiss(); host.full() }
            Rule()
            if (!target.session.raw) Detail(t(R.string.tab_rename_now), Modifier.testTag("tab-rename"), icon = G.Pencil) {
                dismiss(); state.rename = target
            }
            Detail(t(R.string.tab_close_now), Modifier.testTag("tab-close"), icon = G.X, danger = true) {
                dismiss(); state.closing = CloseIntent(target)
            }
        }
    }
}
