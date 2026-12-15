package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.open
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.waiting
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal enum class ActivityGroup(val title: Int) {
    Waiting(R.string.attention), Working(R.string.working), Finished(R.string.finished), Offline(R.string.offline)
}

internal fun activityGroup(facts: Facts, online: Boolean, turn: Turn? = null): ActivityGroup? {
    val group = when {
        facts.exitStatus != null && turn == null -> return null
        facts.openAsyncQuestions > 0 || facts.status in listOf("blocked", "error") ||
            turn?.waiting == true || turn?.state == Turn.State.Paused -> ActivityGroup.Waiting
        turn?.pending == true || facts.status == "working" -> ActivityGroup.Working
        facts.status == "done" || turn != null -> ActivityGroup.Finished
        else -> return null
    }
    return if (online) group else ActivityGroup.Offline
}

internal data class ActivityEntry(
    val host: Computer, val facts: Facts, val group: ActivityGroup, val turn: Turn?,
    val link: Long = host.connectionId, val session: Session? = host.sessions[facts.id],
) {
    val key get() = "${host.id}-$link-${facts.id}"
    val title get() = session?.tabTitle ?: turn?.question?.summaryLine() ?: facts.label
    val context get() = listOfNotNull(host.profile.name, host.projects.listing.workspace(facts.id)?.title())
        .joinToString(" · ")
    val current get() = host.connectionId == link && host.sessions[facts.id] === session &&
        (group == ActivityGroup.Offline) == !host.interactive &&
        (session == null || session.facts.let { it.status == facts.status && it.exitStatus == facts.exitStatus &&
            it.openAsyncQuestions == facts.openAsyncQuestions && it.questionRevision == facts.questionRevision }) &&
        (turn == null || host.agents.previews.contains(turn))
}

internal fun Fleet.activityEntries(): List<ActivityEntry> = saved.flatMap { host ->
    val updates = host.agents.previews.takeIf { !host.interactive || host.agents.fresh }.orEmpty().sortedBy { it.order() }.distinctBy { it.terminal }.associateBy { it.terminal }
    val ids = host.sidebar.ordered + updates.filter { (id, row) -> id !in host.sessions && (row.open || row.unread) }.keys
    ids.mapNotNull { id ->
        val turn = updates[id]
        val facts = host.facts[id] ?: turn?.let { Facts(id, title = it.agent.agentTitle(), conversation = true) }
            ?: return@mapNotNull null
        val group = activityGroup(facts, host.interactive, turn) ?: return@mapNotNull null
        ActivityEntry(host, facts, group, turn)
    }
}.sortedBy { it.group.ordinal }

internal fun Fleet.openActivity(item: ActivityEntry) {
    val host = item.host
    if (locked || host !in saved || !item.current) {
        notice = R.string.agent_changed
        return
    }
    if (item.turn != null && host.interactive && item.session?.facts?.conversation != true) {
        open(AgentPage(host, host.sessions[item.turn.parent], fromInbox = true, initial = item.turn))
    } else if (item.session != null) {
        val keyboard = selected?.selectedSession?.keyboard == true
        show(host, item.facts.id)
        if (keyboard && host.interactive && !item.session.showChat) item.session.keyboard = true
    } else open(Panel.Manage(host))
}

internal fun Fleet.nextWaiting() {
    val rows = activityEntries().filter { it.group == ActivityGroup.Waiting }
    if (rows.isEmpty()) {
        open(Panel.Activity)
        return
    }
    val index = rows.indexOfFirst { it.host === selected && it.facts.id == selected?.selected }
    openActivity(rows[(index + 1) % rows.size])
}

@Composable
internal fun ActivityTool(fleet: Fleet, onlyWaiting: Boolean = false) {
    val waiting = fleet.saved.sumOf { host -> if (host.interactive) host.facts.count { (_, info) ->
        activityGroup(info, true) == ActivityGroup.Waiting
    } else 0 }
    if (onlyWaiting && waiting == 0) return
    val title = if (waiting == 0) t(R.string.activity) else "${t(R.string.attention)} · $waiting"
    Box {
        Tool(if (waiting > 0) G.Bell else G.Activity, title, Modifier.testTag("attention"),
            color = if (waiting > 0) ink.warning else ink.tint) { fleet.open(Panel.Activity) }
        if (waiting > 0) Badge(Modifier.align(Alignment.TopEnd).padding(top = 1.dp, end = 2.dp),
            containerColor = ink.warning, contentColor = ink.layer) { Text(waiting.toString()) }
    }
}

@Composable
internal fun ProjectActivity(fleet: Fleet, host: Computer) {
    val count by remember(host) { derivedStateOf {
        host.sessions.values.groupingBy { activityGroup(it.facts, host.interactive, it.latestTurn) }.eachCount()
    } }
    val waiting = count[ActivityGroup.Waiting] ?: 0
    val working = count[ActivityGroup.Working] ?: 0
    if (waiting + working == 0) return
    Row(Modifier.fillMaxWidth().testTag("project-activity")
        .clickable(role = Role.Button, onClickLabel = t(R.string.activity)) { fleet.open(Panel.Activity) }
        .heightIn(min = 48.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            @Composable fun Status(icon: G, group: ActivityGroup, total: Int, tone: Color) {
                if (total > 0) Row(verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Glyph(icon, tint = tone, size = 16.dp)
                    Text(t(group.title), fontSize = 13.sp, color = ink.muted)
                    Text(total.toString(), fontSize = 13.sp, color = tone, fontWeight = FontWeight.SemiBold)
                }
            }
            Status(G.CircleQuestionMark, ActivityGroup.Waiting, waiting, ink.warning)
            Status(G.CircleDot, ActivityGroup.Working, working, ink.tint)
        }
        Glyph(G.ChevronRight, tint = ink.muted, size = 16.dp)
    }
    HorizontalDivider(color = ink.hairline)
}

@Composable
private fun ActivityRow(entry: ActivityEntry, open: () -> Unit) {
    val turn = entry.turn
    val facts = entry.facts
    val preview = turn?.answer?.ifBlank { turn.question }?.summaryLine() ?: facts.message.summaryLine()
    val detail = entry.session?.activitySummary() ?: turn?.let { it.agent.agentTitle() + " · " + t(it.statusLabel) }
        ?: facts.summary()
    Row(Modifier.fillMaxWidth().testTag("activity-${facts.id}").clickable(role = Role.Button, onClick = open)
        .padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (entry.group == ActivityGroup.Offline) Glyph(facts.icon, tint = ink.quiet, size = 18.dp)
        else if (entry.session != null) SessionMark(entry.session)
        else Glyph(facts.icon, tint = facts.accent(), size = 18.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(visibleText(entry.title), fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(visibleText(entry.context), color = ink.muted, fontSize = 13.sp)
            Text(visibleText("#${facts.id} · $detail"), color = ink.muted, fontSize = 13.sp)
            if (preview.isNotBlank() && preview != entry.title) Text(visibleText(preview),
                fontSize = 14.sp, maxLines = 3, overflow = TextOverflow.Ellipsis,
                color = if (turn?.waiting == true) ink.warning else ink.text)
        }
        Glyph(G.ChevronRight, tint = ink.quiet, size = 16.dp)
    }
}

@Composable
internal fun ActivityScreen(fleet: Fleet) {
    var filter by remember { mutableStateOf<ActivityGroup?>(null) }
    var query by remember { mutableStateOf("") }
    var dismiss by remember { mutableStateOf<ActivityEntry?>(null) }
    var refresh by remember { mutableIntStateOf(0) }
    val rows = fleet.activityEntries()
    val selected = rows.filter {
        val term = query.trim()
        (filter == null || it.group == filter) &&
            (it.facts.searchable().contains(term, true) || it.context.contains(term, true) || it.title.contains(term, true) ||
                it.turn?.let { turn -> turn.question.contains(term, true) || turn.answer.contains(term, true) } == true)
    }
    for (host in fleet.saved) key(host.id) {
        LaunchedEffect(host, host.connectionId, host.interactive, host.sidebar.inboxRevision, refresh) {
            if (host.interactive && host.profile.isBridge) {
                try {
                    host.agents.refresh(force = refresh > 0)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    if (host.interactive) fleet.notice = error.agentMessage()
                }
            }
        }
    }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.activity), t(R.string.all_computers), { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            MailboxTool(fleet)
            Tool(G.RefreshCw, t(R.string.refresh)) { refresh++ }
            Tool(G.ArrowRight, t(R.string.next_waiting), Modifier.testTag("activity-next"),
                enabled = rows.any { it.group == ActivityGroup.Waiting }) { fleet.nextWaiting() }
        }
        Column(Modifier.widthIn(max = 790.dp)) {
            Field(query, t(R.string.attention_filter), Modifier.padding(14.dp, 5.dp), icon = G.Search) { query = it.take(160) }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(filter == null, { filter = null }, { Text(t(R.string.all_activity)) })
                ActivityGroup.entries.forEach { group ->
                    val count = rows.count { it.group == group }
                    if (count > 0 || filter == group) FilterChip(filter == group, { filter = group }, {
                        Text(t(group.title) + " · $count")
                    })
                }
            }
            LazyColumn(
                Modifier.weight(1f).testTag("activity-list"), contentPadding = PaddingValues(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (selected.isEmpty()) item {
                    Group {
                        Detail(t(if (query.isEmpty()) R.string.no_attention else R.string.no_results),
                            subtitle = t(R.string.attention_hint), icon = G.CircleCheck, tone = ink.good)
                    }
                }
                for ((group, items) in selected.groupBy { it.group }) {
                    item { Section(t(group.title)) }
                    items(items, key = { it.key }) { entry ->
                        val facts = entry.facts
                        Group {
                            ActivityRow(entry) { fleet.openActivity(entry) }
                            if (facts.openAsyncQuestions > 0) {
                                Rule(16.dp)
                                Row(Modifier.fillMaxWidth().background(ink.warning.copy(alpha = 0.07f)).padding(14.dp, 4.dp),
                                    verticalAlignment = Alignment.CenterVertically) {
                                    Text("${t(R.string.agent_question_total)} · ${facts.openAsyncQuestions}",
                                        Modifier.weight(1f), color = ink.warning, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                    if (facts.questionRevision != 0L && entry.host.interactive) {
                                        TextButton({ dismiss = entry }, Modifier.testTag("dismiss-${facts.id}")) {
                                            Text(t(R.string.agent_dismiss))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    dismiss?.let { entry ->
        Confirm(t(R.string.agent_dismiss), t(R.string.agent_dismiss_hint), t(R.string.confirm), { dismiss = null }) {
            dismiss = null
            if (!entry.current || !entry.host.interactive) fleet.notice = R.string.agent_changed
            else entry.host.scope.launch {
                try { entry.host.agents.api.dismiss(entry.facts) }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (error: Exception) { fleet.notice = error.agentMessage() }
            }
        }
    }
}
