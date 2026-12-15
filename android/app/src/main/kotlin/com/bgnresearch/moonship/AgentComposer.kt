package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.waiting

@Composable
internal fun effortLabel(value: String): String = when (value) {
    "none", "off" -> t(R.string.prompt_effort_none)
    "minimal" -> t(R.string.prompt_effort_minimal)
    "low" -> t(R.string.prompt_effort_low)
    "medium" -> t(R.string.prompt_effort_medium)
    "high" -> t(R.string.prompt_effort_high)
    "xhigh" -> t(R.string.prompt_effort_xhigh)
    "max" -> t(R.string.prompt_effort_max)
    "auto" -> t(R.string.prompt_effort_auto)
    else -> value
}

@Composable
internal fun ModelSummary.label(): String = if (effort.isBlank()) title else "$title · ${effortLabel(effort)}"

@Composable
internal fun NewMessageHeader(page: AgentPage, back: () -> Unit, wide: Boolean) {
    val profile = page.host.profile.name
    val folder = page.launch?.folder ?: page.folder
    val leaf = folder.trimEnd('/').substringAfterLast('/').ifBlank { "/" }
    val label = t(R.string.prompt_current, folder)
    val focus = LocalFocusManager.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tool(G.ArrowLeft, t(R.string.back), onClick = back)
        Column(
            Modifier.weight(1f).testTag("agent-context").clip(RoundedCornerShape(12.dp))
                .semantics { contentDescription = label }
                .clickable(role = Role.Button, enabled = !page.busy && page.draft.editable) {
                    focus.clearFocus()
                    page.dialog = AgentDialog.Folder
                }.padding(horizontal = 5.dp, vertical = 5.dp),
        ) {
            Text(t(R.string.agents), Modifier.semantics { heading() }, fontWeight = FontWeight.SemiBold,
                fontSize = 19.sp, lineHeight = 24.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                val identity = page.origin?.let { "#${it.id} · " }.orEmpty()
                Text("$leaf · $identity$profile", Modifier.weight(1f, fill = false),
                    fontSize = 13.sp, color = ink.muted, lineHeight = 17.sp, maxLines = if (largeText) 2 else 1,
                    overflow = TextOverflow.Ellipsis)
                Glyph(G.ChevronDown, Modifier.padding(start = 4.dp), tint = ink.muted, size = 16.dp)
            }
        }
        if (!wide) Tool(G.MessagesSquare, t(R.string.inbox), Modifier.testTag("agent-inbox")) {
            focus.clearFocus()
            page.inbox = true
        }
        Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("agent-options")) {
            focus.clearFocus()
            page.dialog = AgentDialog.More
        }
    }
}

@Composable
internal fun AgentIntro(page: AgentPage, compact: Boolean) {
    val fleet = LocalFleet.current
    val draft = page.draft
    val host = page.host
    val origin = page.origin
    val recent = page.rows.sortedBy { it.order() }.distinctBy { it.terminal }.take(3)
    Column(
        Modifier.fillMaxWidth().padding(top = if (compact) 0.dp else 12.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        if (!compact) Text(t(if (draft.task) R.string.agent_task_title else R.string.prompt_new),
            Modifier.semantics { heading() }, fontSize = 25.sp, lineHeight = 31.sp, fontWeight = FontWeight.Bold)
        if (page.program.isNotBlank() && page.program !in listOf("claude", "codex", "opencode", "pi", "agy")) {
            CopyText(t(R.string.agent_custom_hint), color = ink.warning)
        } else if (!compact || draft.task) {
            CopyText(t(if (draft.task) R.string.prompt_task_guide else R.string.prompt_ask_guide),
                color = if (draft.task) ink.warning else ink.muted)
        }
        if (host.programs.isEmpty()) {
            ErrorNote(t(R.string.agent_no_programs), page::refresh)
            Detail(t(R.string.prompt_setup), Modifier.testTag("agent-center-setup"), icon = G.Settings) {
                fleet.open(AgentLibrary(host, LibrarySection.Setup))
            }
        }
        if (page.modelError && !page.missingModel) Detail(t(R.string.agent_models_retry), icon = G.RefreshCw,
            subtitle = t(R.string.agent_model_missing), onClick = page::models)
        if (draft.text.isNotEmpty() || compact && draft.task) return@Column
        if (origin != null && origin.facts.conversation && recent.none { it.terminal == origin.id }) {
            Detail(t(R.string.agent_resume_title), Modifier.testTag("agent-center-resume"),
                subtitle = origin.facts.label, icon = G.MessagesSquare, enabled = !draft.sending) {
                if (origin === host.sessions[origin.id] && origin.facts.conversation) page.choose(origin.id)
            }
        }
        if (recent.isNotEmpty()) {
            Section(t(R.string.prompt_activity))
            Group {
                recent.forEachIndexed { index, turn ->
                    if (index > 0) Rule()
                    Detail(turn.question.summaryLine().take(82), Modifier.testTag("agent-recent-${turn.terminal}"),
                        subtitle = turn.agent.agentTitle() + " · " + t(turn.statusLabel),
                        icon = if (turn.waiting) G.Bell else G.MessagesSquare,
                        tone = if (turn.waiting) ink.warning else ink.muted, enabled = !draft.sending) {
                        page.choose(turn.terminal, turn)
                    }
                }
            }
        } else if (!draft.task && host.programs.isNotEmpty()) {
            Column {
                for (entry in listOf(
                    Triple(G.GitPullRequest, R.string.agent_hint_review, R.string.agent_prompt_review),
                    Triple(G.BookOpen, R.string.agent_hint_explain, R.string.agent_prompt_explain),
                    Triple(G.ListChecks, R.string.agent_hint_test, R.string.agent_prompt_test),
                )) {
                    val prompt = t(entry.third)
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp))
                        .clickable(role = Role.Button, enabled = draft.editable && !page.sourceChanged) {
                            if (draft.editable && draft.text.isEmpty() && !draft.task && page.waiting == null) draft.change(prompt)
                        }.padding(horizontal = 4.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Glyph(entry.first, size = 18.dp)
                        Text(t(entry.second), Modifier.weight(1f).padding(horizontal = 10.dp), fontSize = 15.sp,
                            lineHeight = 20.sp, fontWeight = FontWeight.Medium)
                        Glyph(G.ArrowUpRight, size = 17.dp, tint = ink.muted)
                    }
                }
            }
        }
        if (origin != null) {
            TextButton(
                onClick = {
                    if (origin.usableForAgent() && origin.active && !page.sourceChanged && fleet.panel === page)
                        fleet.open(AgentTabPage(origin))
                },
                modifier = Modifier.testTag("agent-center-tab"),
                enabled = !page.sourceChanged && host.interactive && origin.active && !draft.sending,
            ) {
                Glyph(G.SquareTerminal, size = 18.dp)
                Text(t(R.string.prompt_terminal), Modifier.padding(start = 8.dp))
            }
        }
    }
}

@Composable
internal fun MessageEditor(page: AgentPage, short: Boolean, typing: Boolean, send: () -> Unit) {
    val draft = page.draft
    val waiting = page.waiting
    val stale = draft.stale(page.address)
    var focused by remember(draft) { mutableStateOf(false) }
    val editable = page.currentEditor && draft.editable && !page.busy && !stale
    val task = waiting?.task ?: draft.task
    val allowed = page.envelope(start = draft.uncertain && draft.start) != null
    val mentions = (if (page.isNew) page.parent else page.shown)?.canFindFiles == true && !page.sourceChanged
    val prompt = t(when {
        waiting != null -> R.string.agent_reply
        mentions -> if (task) R.string.prompt_task_files else R.string.prompt_ask_files
        task -> R.string.prompt_task_hint
        else -> R.string.prompt_ask_hint
    })
    val focus = LocalFocusManager.current
    val frame = RoundedCornerShape(24.dp)
    val tone = if (task) ink.warning else ink.tint
    BoxWithConstraints(
        Modifier.fillMaxWidth().padding(horizontal = if (short) 6.dp else 10.dp, vertical = if (short) 3.dp else 8.dp),
        contentAlignment = Alignment.BottomCenter,
    ) {
        val font = LocalDensity.current.fontScale
        val narrow = maxWidth.value / font < 305f
        val tiny = maxWidth.value / font < 236f
        // Keep the text field at the same composition position as in portrait.
        // Two full rows do not fit above many landscape keyboards.
        val inline = typing && maxHeight < 134.dp && maxWidth >= 411.dp
        val providerWidth = (maxWidth * .24f).coerceAtMost(if (largeText) 192.dp else 154.dp)
        val permissionWidth = (maxWidth * .31f).coerceAtMost(208.dp)
        val condensed = typing && maxHeight < 179.dp
        Column(Modifier.widthIn(max = 760.dp).fillMaxWidth()
            .border(1.dp, if (task) tone.copy(alpha = .64f) else ink.hairline, frame)
            .background(ink.layer, frame).padding(horizontal = 7.dp, vertical = if (condensed) 1.dp else 5.dp)) {
            if (!condensed && (draft.uncertain || stale)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    if (stale && !short) CopyText(t(R.string.agent_reply_stale), Modifier.weight(1f), color = ink.warning)
                    TextButton({ page.dialog = if (draft.uncertain) AgentDialog.Discard else AgentDialog.Readdress }) {
                        Text(t(if (draft.uncertain) R.string.agent_discard else R.string.agent_readdress))
                    }
                }
            } else if (!condensed && draft.recalled != null) Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton({ draft.recalled?.let(draft::restore) }, Modifier.weight(1f),
                    enabled = draft.text.isEmpty() && waiting == null && editable) { Text(t(R.string.agent_recalled)) }
                Tool(G.Trash, t(R.string.agent_discard), color = ink.danger) { page.dialog = AgentDialog.DiscardRecall }
            }
            if (focused && editable && !condensed) ProjectMentions(page)
            if (!condensed) References(draft.references, draft.text, editable) { draft.change(it, page.address) }
            if (!condensed && draft.size > AgentMessage.MAX_BYTES) CopyText(t(R.string.agent_too_long), color = ink.danger)
            Row(Modifier.fillMaxWidth(), verticalAlignment = if (condensed) Alignment.CenterVertically else Alignment.Bottom) {
                if (typing) {
                    Tool(G.KeyboardOff, t(R.string.terminal_keyboard_hide), Modifier.testTag("agent-hide-ime")) {
                        focus.clearFocus()
                    }
                } else {
                    Tool(G.Paperclip, t(R.string.agent_attach), Modifier.testTag("agent-add"), enabled = editable) {
                        page.dialog = AgentDialog.Insert
                    }
                }
                if (!typing) DraftReview(draft.recovery, draft.text.isEmpty() && page.ready) {
                    if (draft === page.draft && draft.editable && draft.text.isEmpty() && page.ready) {
                        draft.review(it)
                        true
                    } else false
                }
                Box(
                    Modifier.weight(1f).heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart,
                ) {
                    if (draft.text.isEmpty()) Text(prompt, maxLines = if (condensed) 1 else 2, color = ink.muted,
                        fontSize = 16.sp, lineHeight = 21.sp, overflow = TextOverflow.Ellipsis)
                    BasicTextField(
                        draft.input, Modifier.fillMaxWidth().testTag("agent-text").semantics { contentDescription = prompt }
                            .onFocusChanged { focused = it.isFocused }
                            .padding(vertical = if (condensed) 2.dp else 10.dp),
                        readOnly = !editable,
                        inputTransformation = InputTransformation {
                            // An IME edit may arrive before readOnly is recomposed.
                            if (!page.currentEditor || page.draft !== draft || length > AgentMessage.MAX_BYTES * 2)
                                revertAllChanges()
                        },
                        lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = when {
                            condensed || short && tiny -> 1
                            short -> 2
                            else -> 6
                        }),
                        cursorBrush = SolidColor(ink.tint),
                        textStyle = LocalTextStyle.current.copy(color = ink.text, fontSize = 16.sp, lineHeight = 22.sp),
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
                    )
                }
                if (inline) {
                    Spacer(Modifier.padding(horizontal = 3.dp).width(1.dp).height(24.dp).background(ink.hairline))
                    ProviderButton(page, editable, Modifier.width(providerWidth), compact = true)
                    PermissionChoice(page, editable, narrow = true, Modifier.width(permissionWidth))
                } else if ('\n' in draft.text || draft.text.length > 80) {
                    Tool(G.Expand, t(R.string.agent_draft_full), enabled = !draft.sending) { page.dialog = AgentDialog.Expand }
                } else {
                    Tool(G.Mic, t(R.string.voice), Modifier.testTag("agent-voice"), enabled = editable && page.ready) {
                        page.dialog = AgentDialog.Voice
                    }
                }
                val label = t(when {
                    draft.uncertain -> R.string.agent_retry
                    task -> R.string.prompt_review
                    waiting != null -> R.string.agent_reply
                    else -> R.string.prompt_send_question
                })
                IconButton(send, Modifier.size(48.dp).testTag("agent-send").semantics { contentDescription = label },
                    enabled = allowed) {
                    Box(Modifier.size(38.dp).clip(CircleShape).background(if (allowed) ink.tint else ink.raised),
                        contentAlignment = Alignment.Center) {
                        if (draft.sending) CircularProgressIndicator(Modifier.size(17.dp), strokeWidth = 2.dp)
                        else Glyph(if (draft.uncertain) G.RefreshCw else G.ArrowUp,
                            tint = if (allowed) ink.onTint else ink.quiet, size = 21.dp)
                    }
                }
            }
            if (inline) return@Column
            if (tiny && !short) {
                ProviderButton(page, editable, Modifier.fillMaxWidth())
                PermissionChoice(page, editable, narrow, Modifier.fillMaxWidth())
            } else {
                Row(
                    Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ProviderButton(page, editable, Modifier.weight(if (narrow) 1.05f else 1f))
                    PermissionChoice(page, editable, narrow, Modifier.weight(1.24f))
                }
            }
        }
    }
}

@Composable
private fun ProviderButton(page: AgentPage, editable: Boolean, modifier: Modifier, compact: Boolean = false) {
    val focus = LocalFocusManager.current
    val name = page.program.agentTitle().ifEmpty { t(R.string.agent_choose) }
    val detail = when {
        !page.isNew -> "#${page.destination}"
        page.missingModel -> t(R.string.prompt_review_model)
        page.program.isBlank() -> ""
        else -> page.modelSummary?.label() ?: t(R.string.prompt_default_model)
    }
    val enabled = if (page.isNew) editable else !page.draft.sending
    val action = t(when {
        page.embedded -> R.string.options
        page.isNew -> R.string.prompt_agent
        else -> R.string.agent_choose
    })
    val label = if (detail.isBlank()) action else t(R.string.prompt_selection_label, action, name, detail)
    val concise = compact && largeText && page.program == "claude"
    Row(
        modifier.heightIn(min = 48.dp).testTag("agent-program").clip(RoundedCornerShape(14.dp))
            .semantics { contentDescription = label }
            .clickable(enabled, role = Role.Button, onClickLabel = action) {
                focus.clearFocus()
                page.dialog = when {
                    page.embedded -> AgentDialog.More
                    page.isNew -> AgentDialog.Models
                    else -> AgentDialog.Program
                }
            }.padding(horizontal = 7.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Column(Modifier.weight(1f, fill = false).clearAndSetSemantics { }) {
            Text(if (concise) "Claude" else name, maxLines = 1, fontWeight = FontWeight.SemiBold,
                color = if (enabled) ink.text else ink.muted,
                overflow = TextOverflow.Ellipsis, fontSize = 14.sp, lineHeight = 18.sp)
            if (detail.isNotEmpty() && !compact) Text(detail, maxLines = 1, color = ink.muted, fontSize = 12.sp,
                lineHeight = 16.sp, overflow = TextOverflow.Ellipsis)
        }
        if (page.fetching) CircularProgressIndicator(Modifier.size(15.dp), strokeWidth = 2.dp)
        else Glyph(G.ChevronDown, tint = ink.muted, size = 16.dp)
    }
}

@Composable
private fun PermissionChoice(page: AgentPage, editable: Boolean, narrow: Boolean, modifier: Modifier) {
    val draft = page.draft
    val waiting = page.waiting
    val task = waiting?.task ?: draft.task
    if (waiting != null) {
        Text(t(if (task) R.string.agent_reply_task else R.string.agent_reply), modifier.padding(6.dp),
            color = if (task) ink.warning else ink.muted, fontSize = 14.sp, lineHeight = 18.sp)
        return
    }
    Row(
        modifier.selectableGroup().padding(vertical = 4.dp).clip(RoundedCornerShape(14.dp))
            .background(ink.raised).padding(3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        for (edit in listOf(false, true)) {
            val chosen = task == edit
            val note = t(if (edit) R.string.prompt_task_note else R.string.prompt_read_note)
            val text = t(when {
                narrow && edit -> R.string.agent_task
                narrow -> R.string.agent_ask
                edit -> R.string.prompt_task
                else -> R.string.prompt_ask
            })
            Box(
                Modifier.weight(1f).heightIn(min = 35.dp).clip(RoundedCornerShape(11.dp))
                    .background(if (chosen) ink.layer else Color.Transparent)
                    .testTag(if (edit) "agent-mode" else "agent-ask")
                    .semantics { contentDescription = note }
                    .selectable(chosen, enabled = editable, role = Role.RadioButton) {
                        if (page.draft === draft && draft.editable && !page.busy &&
                            page.waiting == null && !draft.stale(page.address)) draft.task = edit
                    }.padding(horizontal = 2.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(text, color = when {
                    !chosen -> ink.muted
                    edit -> ink.warning
                    else -> ink.tint
                }, maxLines = 2, textAlign = TextAlign.Center, fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium,
                    fontSize = 13.sp, lineHeight = 17.sp, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
