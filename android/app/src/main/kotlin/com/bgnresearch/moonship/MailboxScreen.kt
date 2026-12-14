package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.maxLengthReject
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.CancellationException

@Composable
internal fun MailboxTool(fleet: Fleet) {
    Tool(G.MessagesSquare, t(R.string.mail_all), Modifier.testTag("open-mailbox")) { fleet.open(Mailbox(fleet)) }
}

@Composable
internal fun MailboxScreen(box: Mailbox) {
    val fleet = box.fleet
    val selected = box.item
    BackHandler(onBack = box::back)
    for (host in fleet.saved) key(host.id) {
        val revision = host.sidebar.inboxRevision
        LaunchedEffect(host, host.connectionId, host.interactive, revision, box.reload) {
            box.issues.remove(host.id)
            if (host.interactive && host.profile.isBridge && revision != 0L) {
                try {
                    host.agents.refresh(force = box.reload > 0)
                    if (host.agents.modern == false) box.issues[host.id] = R.string.agent_older
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    if (host.interactive) box.issues[host.id] = R.string.mail_error
                }
            }
        }
    }
    TwoPanes(
        showDetail = selected != null,
        master = { MailList(box) },
        detail = {
            if (selected != null) key(selected) { MailDetails(box, selected) }
            else Box(Modifier.fillMaxSize().padding(30.dp), contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Glyph(G.MessagesSquare, size = 42.dp, tint = ink.quiet)
                    CopyText(t(R.string.mail_choose))
                }
            }
        },
    )
    box.confirmation?.let { MailConfirmation(box, it) }
}

@Composable
private fun MailList(box: Mailbox) {
    val fleet = box.fleet
    val rows = fleet.mailEntries()
    val terms = remember(box.query) { box.query.trim().split(Regex("\\s+")).filter(String::isNotBlank) }
    val items = rows.filter { (box.group == null || box.group == it.group) && it.contains(terms) }
    val computer = fleet.selected?.takeIf { it.profile.isBridge && it.interactive && it.selectedSession != null }
        ?: fleet.saved.firstOrNull { it.profile.isBridge && it.interactive && it.selectedSession != null }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.mail_all), t(R.string.all_computers),
            { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("mail-reload")) { box.reload++ }
            Tool(G.SquarePen, t(R.string.mail_write), enabled = computer != null) {
                if (computer != null) fleet.open(AgentPage(computer, forceNew = true))
            }
        }
        Column(Modifier.widthIn(max = 820.dp)) {
            Field(box.query, t(R.string.mail_search), Modifier.padding(14.dp, 4.dp).testTag("mail-search"), icon = G.Search) {
                box.query = it.take(128)
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(box.group == null, { box.group = null }, { Text(t(R.string.all_activity)) })
                for (group in MailGroup.entries) {
                    val count = rows.count { it.group == group }
                    FilterChip(box.group == group, { box.group = if (box.group == group) null else group },
                        { Text(t(group.title) + " · $count") }, Modifier.testTag("mail-filter-${group.ordinal}"))
                }
            }
            LazyColumn(Modifier.weight(1f).testTag("mail-list"), contentPadding = PaddingValues(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)) {
                for (host in fleet.saved) box.issues[host.id]?.let { issue ->
                    item { ErrorNote(t(issue, host.profile.name)) { box.reload++ } }
                }
                if (items.isEmpty()) item {
                    Group {
                        if (terms.isNotEmpty() || box.group != null) Detail(t(R.string.no_results),
                            subtitle = t(R.string.mail_clear), icon = G.X) { box.query = ""; box.group = null }
                        else Detail(t(R.string.mail_none), subtitle = t(R.string.mail_explain), icon = G.CircleCheck)
                    }
                }
                for ((group, entries) in items.groupBy { it.group }) {
                    item { Section(t(group.title)) }
                    items(entries, key = { "${it.host.id}-${it.id}-${it.preview?.id}" }) { row ->
                        MailCard(row, active = box.item?.key == row.key) { box.show(row) }
                    }
                }
            }
        }
    }
}

@Composable
private fun MailCard(row: MailEntry, active: Boolean, choose: () -> Unit) {
    val facts = row.facts
    val turn = row.preview
    val draft = row.host.agents.replies[row.key]
    val body = if (row.unsent) draft?.value.orEmpty() else row.description
    val status = when (row.group) {
        MailGroup.Attention -> ink.warning
        MailGroup.Working -> ink.tint
        MailGroup.Results -> ink.good
    }
    val tag = "mail-${row.host.id}-${row.id}-${turn?.number ?: 0}"
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp))
        .background(if (active) ink.tint.copy(alpha = 0.10f) else ink.layer)
        .clickable(role = Role.Button, onClick = choose).testTag(tag).padding(15.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Glyph(facts?.icon ?: G.MessagesSquare, tint = status, size = 19.dp)
            Text(turn?.agent?.agentTitle() ?: facts?.app?.ifBlank { facts.label }.orEmpty(), Modifier.weight(1f),
                fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            when {
                row.unsent -> CopyText(t(R.string.mail_unsent), color = ink.warning)
                turn != null -> TurnStatus(turn)
                facts != null -> facts.labelResource?.let { CopyText(t(it), color = status) }
            }
        }
        Text(row.title, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium,
            maxLines = 3, overflow = TextOverflow.Ellipsis)
        if (body.isNotBlank()) Text(body, color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp,
            maxLines = 2, overflow = TextOverflow.Ellipsis)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Glyph(G.Laptop, size = 15.dp, tint = ink.quiet)
            Text(row.host.profile.name + " · #${row.id}", Modifier.weight(1f), color = ink.muted,
                maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 13.sp)
            if (!row.unsent && draft?.value?.isNotEmpty() == true) Glyph(G.SquarePen, tint = ink.warning, size = 15.dp)
            if (turn?.task == true) Glyph(G.Pencil, tint = ink.warning, size = 15.dp)
            if (turn == null && facts != null && facts.openAsyncQuestions > 0) {
                CopyText(t(R.string.agent_question_total) + " · ${facts.openAsyncQuestions}", color = ink.warning)
            }
        }
    }
}

@Composable
private fun MailDetails(box: Mailbox, row: MailEntry) {
    val context = LocalContext.current
    val fleet = box.fleet
    val host = row.host
    val turn = box.full
    val facts = row.facts
    val note = box.note
    val editable = turn?.waiting == true && note != null && note.original.preview?.sameReceipt(turn) == true
    val current = if (host.agents.fresh && host.sidebar.inboxRevision != 0L) {
        host.agents.previews.firstOrNull { it.id == row.preview?.id }
    } else null
    LaunchedEffect(row, current?.state, box.busy, box.sending, box.confirmation, turn?.state) {
        box.follow(row, current)
    }
    val title = turn?.agent?.agentTitle() ?: row.preview?.agent?.agentTitle() ?: facts?.label ?: t(R.string.mail_unsent)
    Page(title, box::back, host.profile.name + " · #${row.id}", tools = {
        if (!row.unsent && host.interactive) Tool(G.RefreshCw, t(R.string.refresh), enabled = !box.sending && !box.busy) {
            box.refresh(row)
        }
    }) {
        if (box.busy || box.sending) LinearProgressIndicator(Modifier.fillMaxWidth())
        box.problem?.takeUnless { it == R.string.agent_changed && !box.writable }?.let { ErrorNote(t(it)) }
        if (row.unsent || note?.value?.isNotEmpty() == true && (!editable || !box.writable) && !box.sending && !box.busy) {
            CopyText(t(R.string.mail_stale), color = ink.warning)
        } else if (!row.connected(fleet) || !box.busy && !box.sending && !box.writable && turn?.open == true) {
            CopyText(t(R.string.mail_stale_empty), color = ink.warning)
        }
        if (turn != null) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                TurnStatus(turn)
                CopyText(t(if (turn.task) R.string.agent_task else R.string.agent_ask))
                if (turn.model.isNotBlank()) Text(turn.model, Modifier.weight(1f), color = ink.muted,
                    fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (turn.answer.isNotBlank()) {
                Answer(host, turn.answer)
                Tool(G.Copy, t(R.string.copy)) { context.copy(turn.answer); host.notice = R.string.copied }
            }
            if (editable) {
                CopyText(t(if (turn.task) R.string.mail_task else R.string.mail_ask),
                    color = if (turn.task) ink.warning else ink.muted)
                if (note.previous != null) CopyText(t(R.string.mail_retry), color = ink.warning)
                OutlinedTextField(note.input, Modifier.fillMaxWidth().testTag("mail-reply"),
                    label = { Text(t(R.string.mail_message)) },
                    readOnly = box.sending || !row.connected(fleet) || (host.agents.fresh && !box.writable),
                    inputTransformation = InputTransformation.maxLengthReject(AgentMessage.MAX_BYTES * 2),
                    lineLimits = TextFieldLineLimits.MultiLine(minHeightInLines = 3, maxHeightInLines = 8),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
                    shape = RoundedCornerShape(17.dp))
                if (note.value.toByteArray().size > AgentMessage.MAX_BYTES) ErrorNote(t(R.string.agent_too_long))
                Action(t(R.string.mail_check), Modifier.testTag("mail-send"), G.Send,
                    enabled = note.valid && box.writable) { box.prepare(MailAction.Reply) }
            }
            if (turn.state == Turn.State.Paused) Action(t(R.string.agent_resume), Modifier.testTag("mail-resume"), G.Play,
                enabled = box.writable) { box.prepare(MailAction.Resume) }
            if (turn.question.isNotBlank()) {
                Section(t(R.string.mail_original))
                SelectionContainer { CopyText(turn.question) }
            }
            if (turn.folder.isNotEmpty()) {
                Section(t(R.string.mail_folder))
                SelectionContainer { CopyText(turn.folder) }
            }
        } else if (row.preview == null && facts != null) {
            CopyText(facts.summary(), color = facts.accent())
            if (facts.message.isNotBlank()) SelectionContainer { Text(facts.message) }
            if (facts.openAsyncQuestions > 0 || facts.status == "blocked") {
                CopyText(t(when {
                    facts.status == "blocked" && facts.kind == "auth" -> R.string.mail_auth
                    facts.status == "blocked" && facts.kind == "permission" -> R.string.mail_permission
                    else -> R.string.mail_answer_in_terminal
                }))
            }
            if (facts.openAsyncQuestions > 0) Action(t(R.string.agent_dismiss), Modifier.testTag("mail-dismiss"), G.BellOff,
                enabled = box.writable, secondary = true) { box.prepare(MailAction.Dismiss) }
        }
        if (note != null && note.value.isNotEmpty() && !box.sending) {
            if (!editable) {
                Section(t(R.string.mail_unsent))
                SelectionContainer { Text(note.value) }
            }
            Group {
                Detail(t(R.string.mail_copy), icon = G.Copy) { context.copy(note.value); host.notice = R.string.copied }
                Rule()
                Detail(t(R.string.agent_discard), Modifier.testTag("mail-discard"), icon = G.Trash, danger = true) {
                    box.prepare(MailAction.Discard)
                }
            }
        }
        if (!row.unsent) Group {
            if (turn != null) {
                Detail(t(R.string.mail_open), Modifier.testTag("mail-open"), icon = G.MessagesSquare,
                    enabled = row.connected(fleet)) { box.conversation() }
                Rule()
            }
            Detail(t(R.string.mail_terminal), Modifier.testTag("mail-terminal"), icon = G.Terminal,
                enabled = row.live(fleet) != null) { box.jump(false) }
            if (turn != null) {
                Rule()
                Detail(t(R.string.agent_show_owner), Modifier.testTag("mail-parent"), icon = G.CornerDownLeft,
                    enabled = row.live(fleet, true) != null) { box.jump(true) }
            }
        }
        if (turn?.open == true && turn.state != Turn.State.Stopping) {
            Action(t(R.string.stop), Modifier.testTag("mail-stop"), G.CircleStop, enabled = box.writable, danger = true) {
                box.prepare(MailAction.Stop)
            }
        }
    }
}

@Composable
private fun MailConfirmation(box: Mailbox, review: MailReview) {
    val close = { box.confirmation = null }
    if (review.action == MailAction.Reply && review.turn != null) {
        val turn = review.turn
        val action = t(if (turn.task) R.string.agent_reply_task else R.string.agent_reply)
        Sheet(action, close) {
            Group {
                Detail(review.item.host.profile.name, subtitle = turn.folder, icon = G.Laptop)
                Rule()
                Detail(turn.agent.agentTitle() + " · #${turn.terminal}", subtitle = turn.answer, icon = G.Bot)
            }
            if (turn.task) CopyText(t(R.string.agent_task_hint), color = ink.warning)
            SelectionContainer { Text(review.body) }
            if (!box.writable) ErrorNote(t(R.string.agent_changed))
            Action(action, Modifier.testTag("mail-confirm"), G.Send, enabled = box.writable) { box.confirm(review) }
        }
        return
    }
    val (title, message, label) = when (review.action) {
        MailAction.Stop -> Triple(R.string.agent_stop_title, R.string.agent_stop_hint, R.string.stop)
        MailAction.Resume -> Triple(R.string.agent_resume, R.string.agent_resume_hint, R.string.agent_resume)
        MailAction.Dismiss -> Triple(R.string.agent_dismiss, R.string.agent_dismiss_hint, R.string.confirm)
        MailAction.Discard -> Triple(R.string.agent_discard, R.string.agent_discard_text, R.string.remove)
        else -> return
    }
    Confirm(t(title), t(message), t(label), close, danger = review.action in listOf(MailAction.Stop, MailAction.Discard)) {
        box.confirm(review)
    }
}
