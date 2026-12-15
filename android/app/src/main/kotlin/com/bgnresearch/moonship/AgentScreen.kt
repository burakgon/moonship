package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.open
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.queued
import com.bgnresearch.moonship.bridge.waiting
import kotlinx.coroutines.launch

@Composable
internal fun WorkspaceChat(workspace: WorkspaceState, session: Session) {
    val host = session.host
    val page = remember(session) { AgentPage(host, session, embedded = true) }
    DisposableEffect(page) { onDispose { page.close() } }
    DisposableEffect(page, session.active) {
        if (session.active) workspace.conversation = page
        onDispose { if (workspace.conversation === page) workspace.conversation = null }
    }
    Box(Modifier.fillMaxSize().testTag("workspace-chat-${session.id}")) {
        AgentScreen(workspace.fleet, page)
    }
}

@Composable
internal fun AgentScreen(fleet: Fleet, page: AgentPage) {
    LaunchedEffect(page) { page.observe() }
    LaunchedEffect(page) { page.observeModels() }
    val back = { page.back(fleet) }
    BackHandler(!page.embedded || page.dialog != null || page.quote != null, onBack = back)
    val quote = page.quote
    val draft = page.draft
    val address = page.address
    if (draft.text.isBlank()) SideEffect { draft.arm(address) }
    val writer = draft.recovery
    val generation = writer?.center?.generation
    if (writer != null && generation != null) {
        LaunchedEffect(writer, generation) {
            snapshotFlow { draft.savedBody() }.collect { value -> writer.schedule(value, immediate = value.attempt != null) }
        }
        DisposableEffect(writer, generation) { onDispose { writer.flush() } }
    }
    when {
        quote != null -> QuoteAnswer(quote.answer, draft.text, back) { value ->
            if (!draft.editable || draft.stale(page.address) ||
                page.history.none { it.id == quote.id && it.answer == quote.answer }
            ) page.problem = R.string.agent_changed
            else draft.change(value, page.address)
            page.quote = null
        }
        page.dialog == AgentDialog.Search -> {
            val entries = remember(page.history) {
                page.history.map { ConversationItem(it.id, it.question, it.answer) }
            }
            ConversationSearch(entries, back) { page.jumping = it; back() }
        }
        page.dialog == AgentDialog.Models -> AgentModels(fleet, page, back)
        page.dialog == AgentDialog.Expand -> ExpandedMessage(page, back)
        page.embedded -> ReadAloud(page.destination) { AgentConversation(fleet, page, back, true) }
        else -> TwoPanes(
            showDetail = !page.inbox,
            // Use the window size before IME insets. Changing the pane structure
            // as the keyboard opens would restart the active text field.
            allowSideBySide = LocalWindowInfo.current.containerDpSize.height >= 480.dp,
            master = { wide ->
                SideEffect { page.wide = wide }
                AgentInbox(page, if (wide) fleet::back else back, wide)
            },
            detail = { wide ->
                SideEffect { page.wide = wide }
                ReadAloud(page.destination) {
                    AgentConversation(fleet, page, if (wide) fleet::back else back, wide)
                }
            },
        )
    }
    AgentDialogs(fleet, page)
}

@Composable
private fun AgentInbox(page: AgentPage, back: () -> Unit, wide: Boolean) {
    val host = page.host
    val filter = page.filter.trim()
    val rows = page.rows.filter {
        filter.isEmpty() || it.agent.contains(filter, true) || it.answer.contains(filter, true) ||
            it.question.contains(filter, true) || it.terminal.toString() == filter.removePrefix("#")
    }.sortedBy { it.order() }
    val known = page.rows.mapTo(mutableSetOf()) { it.terminal }
    val other = host.sidebar.ordered.mapNotNull(host.sessions::get).filter {
        it.id !in known && it.facts.conversation &&
            (page.modern || host.sidebar.parents[it.id] == page.origin?.id) && it.facts.label.contains(filter, true)
    }
    Column(Modifier.fillMaxSize().background(ink.base)) {
        Top(t(R.string.inbox), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.RefreshCw, t(R.string.refresh), enabled = host.interactive && !page.loading && !page.busy, onClick = page::refresh)
            if (page.origin != null) Tool(G.SquarePen, t(R.string.agent_new), Modifier.testTag("agent-new")) { page.choose() }
        }
        if (!wide) AgentStatus(page)
        Field(page.filter, t(R.string.agent_filter), Modifier.padding(horizontal = 14.dp).testTag("inbox-search"),
            icon = G.Search) { if (it.length <= 160) page.filter = it }
        LazyColumn(
            Modifier.weight(1f).testTag("inbox-list"), contentPadding = PaddingValues(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (page.book.modern == false) item { CopyText(t(R.string.agent_older), Modifier.padding(4.dp)) }
            if (rows.isEmpty() && other.isEmpty() && !page.loading) item {
                Group {
                    Column(Modifier.padding(19.dp), verticalArrangement = Arrangement.spacedBy(11.dp)) {
                        Glyph(G.MessagesSquare, size = 30.dp)
                        Text(t(if (filter.isBlank()) R.string.agent_no_inbox else R.string.agent_empty_filter),
                            fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
                        if (filter.isBlank() && page.origin != null) {
                            CopyText(t(R.string.agent_inbox_hint))
                            Action(t(R.string.agent_new), icon = G.SquarePen) { page.choose() }
                        }
                    }
                }
            }
            items(rows, key = { it.id }) { turn ->
                val selected = wide && page.destination == turn.terminal
                val border = if (selected) ink.tint else ink.hairline
                val shape = RoundedCornerShape(19.dp)
                Column(
                    Modifier.fillMaxWidth().clip(shape).border(if (selected) 1.5.dp else 0.8.dp, border, shape)
                        .background(if (selected) ink.tint.copy(alpha = 0.09f) else ink.layer)
                        .clickable(role = Role.Button) { page.choose(turn.terminal, turn) }
                        .testTag("inbox-${turn.terminal}-${turn.number}").padding(15.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Glyph(G.Bot, tint = ink.tint, size = 19.dp)
                        Text(turn.agent.agentTitle(), Modifier.weight(1f).padding(horizontal = 8.dp), fontWeight = FontWeight.SemiBold)
                        TurnStatus(turn)
                    }
                    Text(turn.question.summaryLine(), maxLines = 2, lineHeight = 21.sp, fontSize = 15.sp, overflow = TextOverflow.Ellipsis)
                    if (turn.answer.isNotBlank()) Text(turn.answer.summaryLine(), fontSize = 14.sp, maxLines = 2, lineHeight = 20.sp,
                        color = if (turn.waiting) ink.warning else ink.muted, overflow = TextOverflow.Ellipsis)
                    val hasDraft = page.book.draft(turn.terminal).text.isNotBlank()
                    val suffix = if (hasDraft) t(R.string.agent_draft_notice) else t(R.string.agent_body_source, turn.parent)
                    Text("#${turn.terminal}  ·  $suffix", color = if (hasDraft) ink.tint else ink.muted, fontSize = 12.sp)
                }
            }
            items(other, key = { "other-${it.id}" }) { session ->
                Group {
                    Detail(session.facts.label, icon = G.MessagesSquare, subtitle = session.facts.summary()) {
                        page.choose(session.id)
                    }
                }
            }
        }
    }
}

@Composable
internal fun TurnStatus(turn: Turn) {
    val tone = when {
        turn.waiting || turn.state == Turn.State.Paused -> ink.warning
        turn.state == Turn.State.Failed -> ink.danger
        turn.state == Turn.State.Cancelled -> ink.muted
        turn.pending -> ink.tint
        else -> ink.good
    }
    Row(
        Modifier.clip(RoundedCornerShape(12.dp)).background(tone.copy(alpha = 0.1f)).padding(8.dp, 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (turn.pending) CircularProgressIndicator(Modifier.size(12.dp), color = tone, strokeWidth = 1.5.dp)
        Text(t(turn.statusLabel), fontSize = 12.sp, lineHeight = 17.sp, color = tone, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun AgentStatus(page: AgentPage) {
    if (page.loading || page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
    val host = page.host
    if (host.interactive && !page.sourceChanged && page.draft.editable && !page.options.signIn && page.missingModel) {
        Detail(t(R.string.prompt_review_model), Modifier.testTag("agent-missing-model"),
            subtitle = t(R.string.prompt_missing_model), icon = G.Bot, tone = ink.warning, enabled = !page.busy) {
            page.dialog = AgentDialog.Models
        }
        return
    }
    val issue = when {
        !host.interactive -> t(if (host.connecting) R.string.reconnecting else R.string.offline)
        page.sourceChanged -> t(R.string.prompt_reselect)
        page.problem != null -> page.problem?.let { t(it) }
        page.draft.uncertain -> t(R.string.agent_uncertain)
        page.book.modern == false && !page.isNew && page.waiting == null -> t(R.string.failure_unsupported)
        page.isNew && page.options.signIn -> t(R.string.agent_sign_in)
        else -> null
    }
    if (issue != null) ErrorNote(issue, when {
        !host.interactive || page.busy -> null
        page.sourceChanged -> { { page.dialog = AgentDialog.Folder } }
        else -> page::refresh
    })
}

@Composable
private fun AgentConversation(fleet: Fleet, page: AgentPage, back: () -> Unit, wide: Boolean) {
    val draft = page.draft
    val focus = LocalFocusManager.current
    fun send() {
        val envelope = page.envelope(start = draft.uncertain && draft.start) ?: return
        focus.clearFocus()
        if (envelope.message.task || envelope.start || draft.uncertain) page.delivery = envelope
        else page.submit(fleet, envelope)
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(ink.base).onPreviewKeyEvent {
        val event = it.nativeKeyEvent
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0 || !(event.isCtrlPressed || event.isMetaPressed)) false
        else when (event.keyCode) {
            KeyEvent.KEYCODE_ENTER -> { if (page.envelope() != null) send(); true }
            KeyEvent.KEYCODE_F -> { page.dialog = AgentDialog.Search; true }
            else -> false
        }
    }) {
        // A landscape keyboard can leave less than 100 dp in this pane.
        // Reflow in place so the IME keeps the same input connection.
        val keyboard = WindowInsets.ime.getBottom(LocalDensity.current) > 0
        val typing = keyboard &&
            maxHeight < if (largeText) 236.dp else 194.dp
        Column(Modifier.fillMaxSize()) {
            if (!typing && !page.embedded) AgentTitle(page, back, wide)
            BoxWithConstraints(Modifier.weight(1f)) {
                val short = maxHeight < 340.dp
                Column(Modifier.fillMaxSize()) {
                    if (!short) AgentStatus(page)
                    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.BottomCenter) {
                        if (keyboard && page.isNew && (typing || maxHeight < 64.dp)) {
                            val folder = page.launch?.folder ?: page.folder
                            val leaf = folder.trimEnd('/').substringAfterLast('/').ifBlank { "/" }
                            val identity = page.origin?.let { "#${it.id} · " }.orEmpty()
                            val message = when {
                                page.sourceChanged -> t(R.string.prompt_reselect)
                                page.missingModel -> t(R.string.prompt_missing_model)
                                draft.size > AgentMessage.MAX_BYTES -> t(R.string.agent_too_long)
                                !typing -> t(if (draft.task) R.string.prompt_compact_edit else R.string.prompt_compact_read)
                                else -> listOfNotNull("$leaf · $identity${page.host.profile.name}",
                                    page.modelSummary?.label()).joinToString("  ·  ")
                            }
                            if (maxHeight >= with(LocalDensity.current) { 17.sp.toDp() }) {
                                Text(message, color = ink.muted, fontSize = 13.sp, lineHeight = 17.sp,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        } else key(page.destination) { ConversationHistory(page, short) }
                    }
                    if (page.embedded && page.shown?.active != true) {
                        val session = page.shown
                        Detail(t(R.string.agent_reply), icon = G.MessagesSquare) {
                            if (session != null && page.host.sessions[session.id] === session) page.host.select(session.id)
                        }
                    } else if (page.isNew || page.shown != null || draft.text.isNotBlank()) {
                        MessageEditor(page, short, typing, ::send)
                    } else CopyText(t(R.string.agent_closed), Modifier.padding(16.dp))
                }
            }
        }
    }
}

@Composable
private fun AgentTitle(page: AgentPage, back: () -> Unit, wide: Boolean) {
    val host = page.host
    val title = when {
        page.isNew -> t(R.string.agent_new)
        page.program.isNotBlank() -> page.program.agentTitle()
        else -> t(R.string.agent_thread)
    }
    val owner = page.source?.let { "  ·  #$it" }.orEmpty()
    val focus = LocalFocusManager.current
    if (page.isNew && page.origin != null) {
        NewMessageHeader(page, back, wide)
    } else {
        Top(title, host.profile.name + owner, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            if (!wide) Tool(G.MessagesSquare, t(R.string.inbox), Modifier.testTag("agent-inbox")) {
                focus.clearFocus()
                page.inbox = true
            }
            Tool(G.Search, t(R.string.agent_search), Modifier.testTag("agent-search")) {
                focus.clearFocus()
                page.dialog = AgentDialog.Search
            }
            Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("agent-options")) { page.dialog = AgentDialog.More }
        }
    }
}

@Composable
private fun ConversationHistory(page: AgentPage, compact: Boolean) {
    val state = rememberLazyListState()
    val rows = page.history
    val scope = rememberCoroutineScope()
    val owner = page.origin?.takeIf { page.embedded && it === page.shown }
    var saved by remember(owner) { mutableStateOf(owner?.readingTurn) }
    var followed by remember(owner) { mutableStateOf(saved == null) }
    DisposableEffect(owner, state) {
        onDispose {
            if (owner != null && saved == null) {
                // The compact header and the number of loaded answers can
                // change between visits. Anchor to a receipt, never an index.
                val first = state.layoutInfo.visibleItemsInfo.firstOrNull { it.key is String }
                owner.readingTurn = if (!followed && first != null)
                    Session.ReadingTurn(first.key as String, (-first.offset).coerceAtLeast(0)) else null
            }
        }
    }
    val jump = page.jumping
    LaunchedEffect(state) {
        snapshotFlow {
            val layout = state.layoutInfo
            val last = layout.visibleItemsInfo.lastOrNull()?.takeIf { it.index == layout.totalItemsCount - 1 }
            Triple(state.isScrollInProgress, state.canScrollForward, last?.size)
        }.collect { (scrolling, more, measured) ->
            if (saved != null || state.layoutInfo.visibleItemsInfo.isEmpty()) return@collect
            if (scrolling || !more) followed = !more
            else if (followed && measured != null) {
                // Markdown is parsed off the main thread. The newest row may
                // grow after the first scroll. Keep its start visible until
                // the reader moves away, including when the keyboard opens.
                state.requestScrollToItem((state.layoutInfo.totalItemsCount - 1).coerceAtLeast(0))
            }
        }
    }
    LaunchedEffect(rows.lastOrNull(), jump, page.loading, compact) {
        if (rows.isEmpty() || page.loading) return@LaunchedEffect
        val position = saved
        saved = null
        val index = rows.indexOfFirst { it.id == (jump ?: position?.receipt) }
        if (index >= 0) {
            val offset = if (jump == null) position?.offset ?: 0 else 0
            state.requestScrollToItem(index + if (compact) 1 else 0, offset)
            page.jumping = null
            followed = jump != null && index == rows.lastIndex
        } else if (followed || position != null) {
            followed = true
            // Snap on the measure that contains the answer. A synchronous
            // scroll here can still see a much shorter pending turn.
            state.requestScrollToItem(rows.lastIndex + if (compact) 1 else 0)
        }
    }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("agent-messages"), state = state,
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = if (compact) 5.dp else 16.dp),
            verticalArrangement = Arrangement.spacedBy(23.dp),
        ) {
            if (compact) item { AgentStatus(page) }
            if (rows.isEmpty() && !page.loading) item {
                if (page.isNew) AgentIntro(page, compact) else CopyText(t(R.string.agent_no_history))
            }
            items(rows, key = { it.id }) { turn -> TurnView(page, turn) }
        }
        // The intro scrolls at large font sizes but has no recent turn.
        // A floating jump button here would intercept its final action.
        if (rows.isNotEmpty() && !followed && state.canScrollForward) {
            Tool(G.ArrowDown, t(R.string.agent_jump_recent),
                Modifier.align(Alignment.BottomCenter).padding(8.dp).clip(CircleShape).background(ink.layer)) {
                scope.launch {
                    state.animateScrollToItem((state.layoutInfo.totalItemsCount - 1).coerceAtLeast(0))
                    followed = true
                }
            }
        }
    }
}

@Composable
private fun TurnView(page: AgentPage, turn: Turn) {
    val context = LocalContext.current
    Column(Modifier.fillMaxWidth().testTag("turn-${turn.number}"), verticalArrangement = Arrangement.spacedBy(11.dp)) {
        Box(Modifier.fillMaxWidth().padding(start = 25.dp), contentAlignment = Alignment.CenterEnd) {
            SelectionContainer {
                Text(turn.question, Modifier.clip(RoundedCornerShape(20.dp, 20.dp, 6.dp, 20.dp))
                    .background(ink.tint.copy(alpha = 0.13f)).padding(horizontal = 16.dp, vertical = 13.dp),
                    fontSize = 16.sp, lineHeight = 23.sp)
            }
        }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Glyph(G.Bot, size = 21.dp)
            Text(turn.agent.agentTitle(), Modifier.weight(1f, false), fontWeight = FontWeight.SemiBold,
                fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            TurnStatus(turn)
            if (turn.task) Glyph(G.Pencil, size = 16.dp, tint = ink.warning)
        }
        if (turn.model.isNotBlank()) CopyText(turn.model, color = ink.quiet)
        if (turn.shortened || turn.number > 1 && page.history.firstOrNull()?.id == turn.id) {
            CopyText(t(R.string.agent_history_short), color = ink.warning)
        }
        if (turn.answer.isNotBlank()) {
            Answer(page.host, turn.answer)
            VoiceProblem(turn.id)
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
            if (turn.answer.isNotBlank()) {
                Tool(G.Copy, t(R.string.copy)) {
                    context.copy(turn.answer)
                    page.host.notice = R.string.copied
                }
                Speak(turn.id, turn.answer, turn.number)
                Tool(G.MessageSquarePlus, t(R.string.agent_quote), Modifier.testTag("agent-quote-${turn.number}"),
                    enabled = page.draft.editable && !page.draft.stale(page.address)) { page.quote = turn }
            }
            if (turn == page.firstPaused) TextButton(
                { page.plan(TurnAction.Resume, turn) }, Modifier.testTag("agent-resume-${turn.number}"), enabled = page.ready,
            ) { Text(t(R.string.agent_resume)) }
            if (turn.queued) Tool(G.Undo2, t(R.string.agent_recall), Modifier.testTag("agent-recall-${turn.number}"),
                enabled = page.ready && page.draft.recalled == null) { page.plan(TurnAction.Recall, turn) }
            if (turn.open && turn.state != Turn.State.Stopping) {
                Tool(G.CircleStop, t(R.string.stop), Modifier.testTag("agent-stop-${turn.number}"), enabled = page.ready,
                    color = ink.danger) { page.plan(TurnAction.Stop, turn) }
            } else if (!turn.open && turn.unread) {
                TextButton({ page.plan(TurnAction.Collect, turn) }, Modifier.testTag("agent-collect-${turn.number}"),
                    enabled = page.available) { Text(t(R.string.agent_collect)) }
            }
        }
    }
}
