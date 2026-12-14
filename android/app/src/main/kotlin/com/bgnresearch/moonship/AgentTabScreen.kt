package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentTab

@Composable
internal fun AgentTabScreen(fleet: Fleet, page: AgentTabPage) {
    key(page.sent, page.problem, page.current) {
        val choices = rememberReadingScroll()
        val details = rememberReadingScroll()
        val focus = remember { ReadingFocus() }
        LaunchedEffect(focus.viewport) { focus.reveal(choices) }
        TwoPanes(false, master = { expanded ->
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                Top(t(R.string.agent_tab_new), page.profile.name, {
                    Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back)
                }) {
                    if (!page.sent) Tool(G.RefreshCw, t(R.string.refresh), enabled = page.editable, onClick = page::refresh)
                }
                Column(Modifier.weight(1f).widthIn(max = 640.dp).fillMaxWidth().testTag("tab-form")
                    .onGloballyPositioned(focus::viewport).nestedScroll(focus).verticalScroll(choices).padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (!expanded) Destination(page)
                    when {
                        !page.current -> ErrorNote(t(R.string.agent_tab_stale))
                        page.sent -> {
                            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                            else {
                                page.problem?.let { ErrorNote(t(it)) }
                                Action(t(R.string.all_terminals), icon = G.List) { page.showList(fleet) }
                                if (!expanded) page.tab?.let { tab ->
                                    Section(tab.program.label)
                                    GrantSummary(tab)
                                }
                            }
                        }
                        else -> {
                            page.problem?.let { ErrorNote(t(it)) }
                            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                            else {
                                if (!expanded) CopyText(t(R.string.agent_tab_intro))
                                Choices(page, focus)
                                if (!expanded) AccessAction(fleet, page)
                            }
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                }
            }
        }, detail = {
            Column(Modifier.fillMaxSize().verticalScroll(details).padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(13.dp)) {
                Destination(page)
                if (page.current) {
                    page.tab?.let { GrantSummary(it) }
                    if (!page.sent && !page.busy) {
                        AccessAction(fleet, page)
                        CopyText(t(R.string.agent_tab_intro))
                    }
                }
            }
        })
    }
    page.review?.let { selection ->
        Sheet(t(R.string.agent_tab_confirm, selection.program.label), page::cancel) {
            Destination(page)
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
private fun Destination(page: AgentTabPage) {
    Group {
        Detail(t(R.string.agent_tab_source, page.id), subtitle = page.profile.endpoint.account, icon = G.SquareTerminal)
        Rule()
        SelectionContainer {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                if (!largeText) {
                    Glyph(G.Folder, tint = ink.tint)
                    Spacer(Modifier.width(14.dp))
                }
                Text(page.folder, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

@Composable
private fun Choices(page: AgentTabPage, focus: ReadingFocus) {
    Section(t(R.string.agent_choose))
    if (page.installed.isEmpty()) CopyText(t(R.string.agent_tab_empty))
    ProviderPicker(page)
    Section(t(R.string.agent_tab_permissions))
    val tab = page.tab
    if (tab != null) {
        Grant(focus, "questions", G.MessageCircleQuestionMark, R.string.agent_tab_questions, tab.questionNote(),
            tab.questions, page.editable && tab.program != AgentProgram.OpenCode) {
            page.grants(tab.browser, it, tab.gitReview)
        }
    }
    Grant(focus, "git", G.GitBranch, R.string.agent_tab_git, t(R.string.agent_tab_git_note), page.gitReview, page.editable) {
        page.grants(page.browser, tab?.questions == true, it)
    }
    Grant(focus, "browser", G.Globe, R.string.agent_tab_browser, t(R.string.agent_tab_browser_note), page.browser, page.editable) {
        page.grants(it, tab?.questions == true, page.gitReview)
    }
}

@Composable
private fun ProviderPicker(page: AgentTabPage) {
    val all = AgentProgram.entries.map<AgentProgram, AgentProgram?> { it } + listOf(null)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val count = if (largeText || maxWidth < 305.dp) 1 else if (maxWidth >= 530.dp) 3 else 2
        Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (row in all.chunked(count)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (program in row) {
                        val active = program == page.tab?.program
                        val enabled = page.editable && (program == null || program in page.installed)
                        val id = program?.command ?: "other"
                        Row(Modifier.weight(1f).clip(RoundedCornerShape(16.dp))
                            .background(if (active) ink.tint.copy(alpha = .16f) else ink.layer)
                            .selectable(active, enabled, Role.RadioButton) { page.select(program) }
                            .testTag("tab-select-$id").heightIn(min = 54.dp).padding(11.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                            val tint = when { !enabled -> ink.quiet; active -> ink.tint; else -> ink.text }
                            Glyph(if (active) G.CircleCheck else G.Circle, tint = tint, size = 19.dp)
                            Text(program?.label ?: t(R.string.agent_tab_other), color = tint, style = MaterialTheme.typography.titleSmall)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun AccessAction(fleet: Fleet, page: AgentTabPage) {
    val tab = page.tab
    if (tab == null) {
        Command(fleet, page)
        return
    }
    val grants = listOfNotNull(
        t(R.string.agent_tab_alerts).takeIf { tab.questions },
        "Git".takeIf { tab.gitReview },
        t(R.string.browser).takeIf { tab.browser },
    )
    val summary = if (grants.isEmpty()) t(R.string.agent_tab_no_access) else grants.joinToString(" + ")
    Text("${tab.program.label} · $summary", Modifier.testTag("tab-summary").padding(horizontal = 4.dp),
        style = MaterialTheme.typography.titleSmall)
    Action(t(R.string.agent_tab_review), Modifier.testTag("tab-review"), G.ShieldCheck,
        enabled = page.editable && tab.valid && tab.program in page.installed, onClick = page::prepare)
}

@Composable
private fun Command(fleet: Fleet, page: AgentTabPage) {
    val context = LocalContext.current
    val command = page.command
    var copied by remember(command) { mutableStateOf(false) }
    Section(t(R.string.agent_tab_mcp))
    CopyText(t(R.string.agent_tab_mcp_note))
    Group {
        Text(command, Modifier.testTag("tab-command").padding(horizontal = 16.dp, vertical = 14.dp),
            fontFamily = FontFamily.Monospace)
        Rule(16.dp)
        Detail(t(if (copied) R.string.copied else R.string.agent_tab_copy), Modifier.testTag("tab-mcp"),
            icon = if (copied) G.Check else G.Copy, enabled = page.editable, hint = false) {
            if (fleet.panel === page && !fleet.locked && page.editable && page.tab == null && page.command == command) {
                context.copy(command)
                copied = true
            }
        }
    }
    CopyText(t(R.string.agent_tab_custom_help))
}

@Composable
private fun AgentTab.questionNote() = when (program) {
    AgentProgram.OpenCode -> t(R.string.agent_tab_unsupported)
    AgentProgram.Codex -> t(R.string.agent_tab_questions_note) + " " + t(R.string.agent_tab_codex)
    else -> t(R.string.agent_tab_questions_note)
}

@Composable
private fun Grant(
    focus: ReadingFocus, name: String, icon: G, label: Int, note: String,
    granted: Boolean, enabled: Boolean, change: (Boolean) -> Unit,
) {
    Group(Modifier.testTag("tab-$name").onGloballyPositioned { focus.row(name, it) }
        .clip(RoundedCornerShape(21.dp)).toggleable(granted, enabled, Role.Switch) {
            focus.chosen = name
            change(it)
        }) {
        Row(Modifier.fillMaxWidth().padding(start = 15.dp, end = 12.dp, top = 10.dp, bottom = 5.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!largeText) Glyph(icon, tint = if (enabled) ink.tint else ink.quiet)
            Text(t(label), Modifier.weight(1f), fontWeight = FontWeight.SemiBold, color = if (enabled) ink.text else ink.muted)
            Switch(granted, onCheckedChange = null, enabled = enabled)
        }
        CopyText(note, Modifier.padding(start = 15.dp, end = 15.dp, bottom = 13.dp))
    }
}

@Composable
private fun GrantSummary(selection: AgentTab) {
    Group {
        GrantReview(R.string.agent_tab_questions, selection.questions, selection.questionNote())
        Rule(16.dp)
        GrantReview(R.string.agent_tab_git, selection.gitReview, t(R.string.agent_tab_git_note))
        Rule(16.dp)
        GrantReview(R.string.agent_tab_browser, selection.browser, t(R.string.agent_tab_browser_note))
    }
}

@Composable
private fun GrantReview(label: Int, granted: Boolean, note: String) {
    val state = t(if (granted) R.string.enabled else R.string.disabled)
    Detail("${t(label)} · $state", subtitle = note.takeIf { granted },
        icon = if (granted) G.CircleCheck else G.Circle, tone = if (granted) ink.tint else ink.quiet)
}
