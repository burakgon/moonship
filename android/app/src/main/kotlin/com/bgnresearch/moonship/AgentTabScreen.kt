package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentTab

@Composable
internal fun AgentTabScreen(fleet: Fleet, page: AgentTabPage) {
    key(page.sent, page.problem) {
        AgentTabContent(fleet, page)
    }
}

@Composable
private fun AgentTabContent(fleet: Fleet, page: AgentTabPage) {
    val context = LocalContext.current
    val tab = page.tab
    Page(t(R.string.agent_tab_new), fleet::back, page.profile.name, tools = {
        if (!page.sent) Tool(G.RefreshCw, t(R.string.refresh), enabled = page.editable, onClick = page::refresh)
    }) {
        CopyText(t(R.string.agent_tab_intro))
        Source(page)
        if (!page.current) ErrorNote(t(R.string.agent_tab_stale))
        if (page.problem != null) ErrorNote(page.problem?.let { t(it) })
        if (page.sent) {
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            else {
                Action(t(R.string.all_terminals), icon = G.List) { page.showList(fleet) }
                if (page.current && tab != null) {
                    Section(tab.program.label)
                    GrantSummary(tab)
                }
            }
        } else {
            Section(t(R.string.agent_choose))
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            else if (page.installed.isEmpty() && page.current) ErrorNote(t(R.string.agent_no_programs), page::refresh)
            else ProviderPicker(page)
            if (tab != null) {
                Section(t(R.string.agent_tab_permissions))
                Group {
                    Grant("browser", G.Globe, R.string.agent_tab_browser, t(R.string.agent_tab_browser_note),
                        tab.browser, page.editable) { page.grants(it, tab.questions, tab.gitReview) }
                    Rule()
                    Grant("git", G.GitBranch, R.string.agent_tab_git, t(R.string.agent_tab_git_note),
                        tab.gitReview, page.editable) { page.grants(tab.browser, tab.questions, it) }
                    Rule()
                    val supported = tab.program != AgentProgram.OpenCode
                    Grant("questions", G.MessageCircleQuestionMark, R.string.agent_tab_questions, tab.questionNote(),
                        tab.questions, page.editable && supported) { page.grants(tab.browser, it, tab.gitReview) }
                }
                Action(t(R.string.agent_tab_review), Modifier.testTag("tab-review"), G.ShieldCheck,
                    enabled = page.editable && tab.valid && tab.program in page.installed, onClick = page::prepare)
            }
        }
        Section(t(R.string.agent_tab_mcp))
        CopyText(t(R.string.agent_tab_mcp_note))
        Group {
            Detail("moonship mcp", Modifier.testTag("tab-mcp"), t(R.string.agent_tab_copy),
                icon = G.SquareTerminal, end = { Glyph(G.Copy, tint = ink.tint) }) {
                context.copy("moonship mcp")
                fleet.notice = R.string.copied
            }
        }
    }
    page.review?.let { selection ->
        Sheet(t(R.string.agent_tab_confirm, selection.program.label), page::cancel) {
            Source(page)
            GrantSummary(selection)
            if (!page.current) ErrorNote(t(R.string.agent_tab_stale))
            Action(t(R.string.start), Modifier.testTag("tab-start"), G.Play,
                enabled = page.current && !page.busy && selection.program in page.installed) {
                page.confirm(fleet, selection)
            }
        }
    }
}

@Composable
private fun Source(page: AgentTabPage) {
    Group {
        Detail(t(R.string.agent_tab_source, page.id), subtitle = page.profile.endpoint.account, icon = G.SquareTerminal)
        Rule()
        SelectionContainer {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.Folder, tint = ink.tint)
                Spacer(Modifier.width(14.dp))
                Text(page.folder, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

@Composable
private fun ProviderPicker(page: AgentTabPage) {
    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (row in AgentProgram.entries.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (program in row) {
                    val active = program == page.tab?.program
                    val enabled = page.editable && program in page.installed
                    Row(Modifier.weight(1f).clip(RoundedCornerShape(16.dp))
                        .background(if (active) ink.tint.copy(alpha = .16f) else ink.layer)
                        .selectable(active, enabled, Role.RadioButton) { page.select(program) }
                        .testTag("tab-select-${program.command}").heightIn(min = 54.dp).padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        val tint = when { !enabled -> ink.quiet; active -> ink.tint; else -> ink.text }
                        Glyph(if (active) G.CircleCheck else G.Circle, tint = tint, size = 19.dp)
                        Text(program.label, color = tint, style = MaterialTheme.typography.titleSmall)
                    }
                }
            }
        }
    }
}

@Composable
private fun AgentTab.questionNote() = when (program) {
    AgentProgram.OpenCode -> t(R.string.agent_tab_unsupported)
    AgentProgram.Codex -> t(R.string.agent_tab_questions_note) + " " + t(R.string.agent_tab_codex)
    else -> t(R.string.agent_tab_questions_note)
}

@Composable
private fun Grant(
    name: String, icon: G, label: Int, note: String, granted: Boolean, enabled: Boolean, change: (Boolean) -> Unit,
) {
    Detail(t(label), Modifier.testTag("tab-$name").toggleable(granted, enabled, Role.Switch, onValueChange = change),
        subtitle = note, icon = icon, enabled = enabled,
        end = { Switch(granted, onCheckedChange = null, enabled = enabled) })
}

@Composable
private fun GrantSummary(selection: AgentTab) {
    Group {
        GrantReview(R.string.agent_tab_browser, selection.browser, t(R.string.agent_tab_browser_note))
        Rule()
        GrantReview(R.string.agent_tab_git, selection.gitReview, t(R.string.agent_tab_git_note))
        Rule()
        GrantReview(R.string.agent_tab_questions, selection.questions, selection.questionNote())
    }
}

@Composable
private fun GrantReview(label: Int, granted: Boolean, note: String) {
    Detail(t(label), subtitle = note.takeIf { granted },
        icon = if (granted) G.CircleCheck else G.Circle, tone = if (granted) ink.tint else ink.quiet,
        end = { Text(t(if (granted) R.string.enabled else R.string.disabled)) })
}
