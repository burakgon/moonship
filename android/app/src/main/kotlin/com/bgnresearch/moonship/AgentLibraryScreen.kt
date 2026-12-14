package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import java.text.DateFormat
import java.util.Date

internal val LibrarySection.title get() = when (this) {
    LibrarySection.Chats -> R.string.library_chats
    LibrarySection.Usage -> R.string.library_usage
    LibrarySection.Setup -> R.string.library_setup
}

internal val LibrarySection.icon get() = when (this) {
    LibrarySection.Chats -> G.Archive
    LibrarySection.Usage -> G.ChartNoAxesCombined
    LibrarySection.Setup -> G.SlidersHorizontal
}

internal fun atTime(time: Long): String = DateFormat.getDateTimeInstance(
    DateFormat.MEDIUM, DateFormat.SHORT,
).format(Date(time * 1000))

@Composable
internal fun AgentLibraryScreen(fleet: Fleet, page: AgentLibrary) {
    val host = page.host
    val back = { page.back(fleet) }
    BackHandler(onBack = back)
    if (!page.available) {
        Page(t(page.section.title), fleet::back, host.profile.name) {
            if (!host.canUseSSH) {
                CopyText(t(R.string.library_ssh))
                Action(t(R.string.library_connect), icon = G.KeyRound) { page.hide(); fleet.signIn(host) }
            } else {
                ErrorNote(t(R.string.failure_offline))
                Action(t(R.string.connect), icon = G.Plug, busy = host.connecting) { fleet.connect(host) }
            }
        }
        return
    }
    if (page.section == LibrarySection.Usage) {
        LibraryList(page, fleet::back)
        return
    }
    val status = page.configuring
    val item = page.opened
    TwoPanes(
        showDetail = page.current && (item != null || status != null),
        master = { LibraryList(page, fleet::back) },
        detail = {
            when {
                !page.current -> Unit
                item != null -> key(item) { SavedChatView(fleet, page, item, back) }
                status != null -> key(status) { SetupPreview(page, status, back) }
                else -> Box(Modifier.fillMaxSize().padding(40.dp), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Glyph(page.section.icon, size = 44.dp, tint = ink.quiet)
                        CopyText(t(R.string.library_privacy))
                    }
                }
            }
        },
    )
}

@Composable
private fun LibraryList(page: AgentLibrary, back: () -> Unit) {
    val section = page.section
    val provider = page.program
    val loaded = page.current && (page.chats != null || page.report != null || page.statuses != null)
    val loading = page.busy && !loaded
    Page(t(section.title), back, page.host.profile.name, tools = {
        if (loaded) {
            Tool(G.Trash, t(R.string.library_clear), Modifier.testTag("library-clear"),
                enabled = !page.busy, onClick = page::hide)
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("library-refresh"),
                enabled = !page.busy, onClick = page::load)
        }
    }) {
        if (section != LibrarySection.Setup) {
            val options = if (section == LibrarySection.Usage) listOf(AgentProgram.Codex, AgentProgram.Claude)
            else listOf(AgentProgram.Codex, AgentProgram.Claude, AgentProgram.OpenCode, AgentProgram.Pi)
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (value in options) FilterChip(
                    provider == value, { page.choose(value) }, { Text(value.label) },
                    Modifier.testTag("library-${value.command}"), enabled = !page.busy,
                )
            }
        }
        if (!loaded) {
            if (page.uncertain) ErrorNote(t(if (section == LibrarySection.Setup) R.string.setup_uncertain else R.string.saved_uncertain))
            Group {
                Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(13.dp)) {
                    Glyph(section.icon, size = 36.dp)
                    if (section != LibrarySection.Setup) Text(
                        t(if (section == LibrarySection.Chats) R.string.saved_title else R.string.usage_title),
                        fontSize = 21.sp, lineHeight = 27.sp, fontWeight = FontWeight.SemiBold,
                    )
                    CopyText(when (section) {
                        LibrarySection.Chats -> t(R.string.saved_intro, provider.label)
                        LibrarySection.Usage -> t(R.string.usage_intro, provider.label)
                        LibrarySection.Setup -> t(R.string.setup_intro)
                    })
                    val label = if (section == LibrarySection.Setup) t(R.string.setup_check)
                        else t(R.string.library_read, page.host.profile.name)
                    Action(label, Modifier.testTag("library-load"), G.LockKeyhole,
                        busy = loading, enabled = page.available, onClick = page::load)
                }
            }
            page.problem?.let { ErrorNote(t(it)) }
            CopyText(t(R.string.library_privacy))
        } else when (section) {
            LibrarySection.Chats -> {
                val chats = page.chats.orEmpty()
                if (chats.isEmpty()) CopyText(t(R.string.saved_empty, provider.label))
                else Group {
                    for ((i, item) in chats.withIndex()) {
                        if (i > 0) Rule()
                        Detail(item.title.ifEmpty { item.project }, Modifier.testTag("saved-chat-$i"),
                            item.project + " · " + atTime(item.modifiedAt), icon = G.MessagesSquare,
                            enabled = !page.busy, tone = if (page.opened === item) ink.tint else ink.quiet) { page.read(item) }
                    }
                }
                CopyText(t(R.string.library_privacy))
            }
            LibrarySection.Usage -> page.report?.let { key(it) { UsageView(it, provider) } }
            LibrarySection.Setup -> Group {
                for ((index, status) in page.statuses.orEmpty().withIndex()) {
                    if (index != 0) Rule()
                    val states = listOf(status.skill, status.hook)
                    val ready = states.all { it == SetupState.Current || it == SetupState.Unsupported }
                    val needsReview = states.any { it == SetupState.Foreign || it == SetupState.Outdated || it == SetupState.Unreadable }
                    Detail(status.program.label, Modifier.testTag("setup-${status.program.command}"),
                        subtitle = t(when {
                            needsReview -> R.string.setup_attention
                            ready -> R.string.setup_ready
                            status.installed -> R.string.setup_program
                            else -> R.string.setup_not_found
                        }),
                        icon = if (ready) G.CircleCheck else if (needsReview) G.CircleExclamationPoint else G.Bot,
                        enabled = !page.busy,
                        tone = when {
                            ready -> ink.good
                            needsReview -> ink.warning
                            status.installed -> ink.tint
                            else -> ink.quiet
                        }) { page.inspect(status) }
                }
            }
        }
    }
}

private val SetupChange.title get() = when (this) {
    SetupChange.Create -> R.string.setup_create
    SetupChange.Add -> R.string.setup_add
    SetupChange.Update -> R.string.setup_update
    SetupChange.Remove -> R.string.remove
    SetupChange.Unchanged -> R.string.setup_keep
    SetupChange.Missing -> R.string.setup_none
    SetupChange.Untouched -> R.string.setup_untouched
}

@Composable
private fun SetupPreview(page: AgentLibrary, status: SetupStatus, back: () -> Unit) {
    val program = status.program
    val action = page.action
    val name = page.host.profile.name
    val plan = page.plan
    val remove = action == SetupAction.Remove
    val done = page.changed
    Page(program.label, back, name) {
        if (done != null) {
            Group { Detail(t(R.string.setup_success), icon = G.CircleCheck, tone = ink.good) }
            if (done.isNotEmpty()) SelectionContainer { CopyText(done) }
            Action(t(R.string.setup_check), Modifier.testTag("setup-check"), G.RefreshCw, onClick = page::load)
            return@Page
        }
        if (listOf(status.skill, status.hook).any { it == SetupState.Current || it == SetupState.Outdated }) {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (option in SetupAction.entries) FilterChip(action == option, { page.inspect(status, option) },
                    { Text(t(if (option == SetupAction.Setup) R.string.setup_program else R.string.remove)) },
                    Modifier.testTag("setup-action-${option.name.lowercase()}"), enabled = !page.busy)
            }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        page.problem?.let { message ->
            ErrorNote(t(message)) { if (page.uncertain) page.load() else page.inspect(status, action) }
        }
        if (plan != null) Group {
            for ((index, step) in plan.steps.withIndex()) {
                if (index != 0) Rule()
                val skill = step.component == SetupComponent.Skill
                val color = if (!step.change.modifies) ink.quiet else if (remove) ink.danger else ink.tint
                SelectionContainer {
                    Detail(t(if (skill) R.string.setup_skill else R.string.setup_hook) + " · " + t(step.change.title),
                        subtitle = step.path, icon = if (skill) G.FileText else G.Link, tone = color)
                }
            }
        }
        if (!status.installed) CopyText(t(R.string.setup_missing))
        if (program != AgentProgram.Claude) CopyText(t(R.string.setup_shared))
        if (program.hook) CopyText(t(R.string.setup_hook_info))
        if (plan?.modifies == true) {
            Action(t(R.string.setup_review), Modifier.testTag("setup-review"), G.ListChecks,
                danger = remove, enabled = !page.busy && page.current) { page.confirming = true }
            if (page.confirming) Confirm(
                t(R.string.setup_confirm, name), t(R.string.setup_confirm_hint, program.label),
                t(if (remove) R.string.remove else R.string.setup_apply), { page.confirming = false }, danger = remove,
            ) { page.apply(plan) }
        }
    }
}
