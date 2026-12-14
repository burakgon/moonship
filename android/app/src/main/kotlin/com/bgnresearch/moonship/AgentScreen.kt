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
import androidx.compose.foundation.text.BasicTextField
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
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
internal fun AgentScreen(fleet: Fleet, page: AgentPage) {
    LaunchedEffect(page) { page.observe() }
    LaunchedEffect(page) { page.observeModels() }
    val back = { page.back(fleet) }
    BackHandler(onBack = back)
    val quote = page.quote
    val draft = page.draft
    val waiting = page.waiting
    if (draft.text.isBlank()) SideEffect { draft.arm(waiting) }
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
            if (!draft.editable || draft.stale(page.waiting) ||
                page.history.none { it.id == quote.id && it.answer == quote.answer }
            ) page.problem = R.string.agent_changed
            else draft.change(value, page.waiting)
            page.quote = null
        }
        page.dialog == AgentDialog.Search -> {
            val entries = remember(page.history) {
                page.history.map { ConversationItem(it.id, it.question, it.answer) }
            }
            ConversationSearch(entries, back) { page.jumping = it; back() }
        }
        page.dialog == AgentDialog.Models -> AgentModels(page, back)
        page.dialog == AgentDialog.Expand -> ExpandedMessage(page, back)
        else -> TwoPanes(
            showDetail = !page.inbox,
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
    val issue = when {
        !host.interactive -> t(if (host.connecting) R.string.reconnecting else R.string.offline)
        page.problem != null -> page.problem?.let { t(it) }
        page.draft.uncertain -> t(R.string.agent_uncertain)
        page.isNew && page.options.signIn -> t(R.string.agent_sign_in)
        else -> null
    }
    if (issue != null) ErrorNote(issue, if (host.interactive && !page.busy) page::refresh else null)
}

@Composable
private fun AgentConversation(fleet: Fleet, page: AgentPage, back: () -> Unit, wide: Boolean) {
    val host = page.host
    val title = when {
        page.isNew -> t(R.string.agent_new)
        page.program.isNotBlank() -> page.program.agentTitle()
        else -> t(R.string.agent_thread)
    }
    val owner = page.source?.let { "  ·  #$it" }.orEmpty()
    val draft = page.draft
    val focus = LocalFocusManager.current
    fun send() {
        val envelope = page.envelope(start = draft.uncertain && draft.start) ?: return
        focus.clearFocus()
        if (envelope.message.task || envelope.start || draft.uncertain) page.delivery = envelope
        else page.submit(fleet, envelope)
    }
    Column(Modifier.fillMaxSize().background(ink.base).onPreviewKeyEvent {
        val event = it.nativeKeyEvent
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0 || !(event.isCtrlPressed || event.isMetaPressed)) false
        else when (event.keyCode) {
            KeyEvent.KEYCODE_ENTER -> { if (page.envelope() != null) send(); true }
            KeyEvent.KEYCODE_F -> { page.dialog = AgentDialog.Search; true }
            else -> false
        }
    }) {
        Top(title, host.profile.name + owner, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            if (!wide) Tool(G.MessagesSquare, t(R.string.inbox), Modifier.testTag("agent-inbox")) {
                focus.clearFocus()
                page.inbox = true
            }
            if (!page.isNew) Tool(G.Search, t(R.string.agent_search), Modifier.testTag("agent-search")) {
                focus.clearFocus()
                page.dialog = AgentDialog.Search
            }
            Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("agent-options")) { page.dialog = AgentDialog.More }
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            val short = maxHeight < 340.dp
            Column(Modifier.fillMaxSize()) {
                if (!short) AgentStatus(page)
                Box(Modifier.weight(1f)) {
                    key(page.destination) { ConversationHistory(page, short) }
                }
                if (page.isNew || page.shown != null || draft.text.isNotBlank()) {
                    MessageEditor(page, short, ::send)
                } else CopyText(t(R.string.agent_closed), Modifier.padding(16.dp))
            }
        }
    }
}

@Composable
private fun ConversationHistory(page: AgentPage, compact: Boolean) {
    val state = rememberLazyListState()
    val rows = page.history
    val scope = rememberCoroutineScope()
    var followed by remember { mutableStateOf(true) }
    val jump = page.jumping
    LaunchedEffect(state) {
        snapshotFlow { state.isScrollInProgress to state.canScrollForward }.collect { (scrolling, more) ->
            if (scrolling || !more) followed = !more
        }
    }
    LaunchedEffect(rows.lastOrNull(), jump, page.loading, compact) {
        if (rows.isEmpty() || page.loading) return@LaunchedEffect
        val index = rows.indexOfFirst { it.id == jump }
        if (index >= 0) {
            state.scrollToItem(index + if (compact) 1 else 0)
            page.jumping = null
            followed = index == rows.lastIndex
        } else if (followed) state.scrollToItem(rows.lastIndex + if (compact) 1 else 0)
    }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("agent-messages"), state = state,
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = if (compact) 5.dp else 16.dp),
            verticalArrangement = Arrangement.spacedBy(23.dp),
        ) {
            if (compact) item { AgentStatus(page) }
            if (rows.isEmpty() && !page.loading) item {
                if (page.isNew) AgentIntro(page) else CopyText(t(R.string.agent_no_history))
            }
            items(rows, key = { it.id }) { turn -> TurnView(page, turn) }
        }
        if (!followed && state.canScrollForward) {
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
                    enabled = page.draft.editable && !page.draft.stale(page.waiting)) { page.quote = turn }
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

@Composable
private fun AgentIntro(page: AgentPage) {
    val draft = page.draft
    val folder = page.folder
    var showPath by remember(folder) { mutableStateOf(false) }
    Column(
        Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 22.dp),
        verticalArrangement = Arrangement.spacedBy(13.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Image(painterResource(R.drawable.moonship_mark), null, Modifier.size(73.dp, 46.dp).wrapContentSize(unbounded = true).requiredSize(73.dp))
            if (folder.isNotEmpty()) TextButton({ showPath = !showPath }, Modifier.weight(1f, false)) {
                Text(folder.trimEnd('/').substringAfterLast('/').ifEmpty { "/" }, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Glyph(if (showPath) G.ChevronUp else G.ChevronDown, size = 16.dp)
            }
        }
        if (showPath) SelectionContainer { CopyText(folder) }
        Text(t(if (draft.task) R.string.agent_task_title else R.string.agent_ask_title),
            Modifier.semantics { heading() }, fontSize = 24.sp, lineHeight = 30.sp, fontWeight = FontWeight.Bold)
        CopyText(t(if (draft.task) R.string.agent_task_hint else R.string.agent_ask_hint))
        if (page.program.isNotBlank() && page.program !in listOf("claude", "codex", "opencode", "pi", "agy")) {
            CopyText(t(R.string.agent_custom_hint), color = ink.warning)
        }
        if (page.host.programs.isEmpty()) {
            ErrorNote(t(R.string.agent_no_programs), page::refresh)
        }
        if (page.modelError) Detail(t(R.string.agent_models_retry), icon = G.RefreshCw, subtitle = t(R.string.agent_model_missing),
            onClick = page::models)
        if (!draft.task && draft.text.isEmpty()) Group {
            for ((index, entry) in listOf(
                Triple(G.GitPullRequest, R.string.agent_hint_review, R.string.agent_prompt_review),
                Triple(G.BookOpen, R.string.agent_hint_explain, R.string.agent_prompt_explain),
                Triple(G.ListChecks, R.string.agent_hint_test, R.string.agent_prompt_test),
            ).withIndex()) {
                val prompt = t(entry.third)
                if (index > 0) Rule()
                Detail(t(entry.second), icon = entry.first, hint = false, end = { Glyph(G.ArrowUpRight, size = 17.dp) }) {
                    draft.change(prompt)
                }
            }
        }
    }
}

@Composable
private fun MessageEditor(page: AgentPage, short: Boolean, send: () -> Unit) {
    val draft = page.draft
    val waiting = page.waiting
    val stale = draft.stale(waiting)
    val editable = draft.editable && !page.busy && !stale
    val task = waiting?.task ?: draft.task
    val title = t(when {
        waiting != null && task -> R.string.agent_reply_task
        waiting != null -> R.string.agent_reply
        task -> R.string.agent_task
        else -> R.string.agent_ask
    })
    val prompt = t(if (waiting == null) R.string.agent_message else R.string.agent_reply)
    val allowed = page.envelope(start = draft.uncertain && draft.start) != null
    Column(Modifier.fillMaxWidth().background(ink.layer).padding(horizontal = 11.dp, vertical = 7.dp)) {
        if (draft.uncertain || stale) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                if (stale && !short) CopyText(t(R.string.agent_reply_stale), Modifier.weight(1f), color = ink.warning)
                TextButton({ page.dialog = if (draft.uncertain) AgentDialog.Discard else AgentDialog.Readdress }) {
                    Text(t(if (draft.uncertain) R.string.agent_discard else R.string.agent_readdress))
                }
            }
        } else if (draft.recalled != null) Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton({ draft.recalled?.let(draft::restore) }, Modifier.weight(1f),
                enabled = draft.text.isEmpty() && waiting == null && editable) { Text(t(R.string.agent_recalled)) }
            Tool(G.Trash, t(R.string.agent_discard), color = ink.danger) { page.dialog = AgentDialog.DiscardRecall }
        }
        @Composable fun AgentPermissions() {
            fun select(task: Boolean) {
                if (page.draft === draft && draft.editable && !page.busy && page.waiting == null && !draft.stale(null)) {
                    draft.task = task
                }
            }
            if (waiting != null) {
                FilterChip(task, {}, { Text(title) }, enabled = false,
                    leadingIcon = { Glyph(if (task) G.Pencil else G.CircleQuestionMark,
                        tint = if (task) ink.warning else ink.tint, size = 16.dp) })
            } else {
                FilterChip(!task, { select(false) }, { Text(t(R.string.agent_ask)) },
                    Modifier.testTag("agent-ask"), enabled = editable,
                    leadingIcon = { Glyph(G.CircleQuestionMark, size = 16.dp) })
                FilterChip(task, { select(true) }, { Text(t(R.string.agent_task)) },
                    Modifier.testTag("agent-mode"), enabled = editable,
                    leadingIcon = { Glyph(G.Pencil, tint = if (task) ink.warning else ink.tint, size = 16.dp) })
            }
            if (page.isNew && page.modern) FilterChip(draft.tab, { draft.tab = !draft.tab },
                { Text(t(R.string.agent_tab)) }, Modifier.testTag("agent-tab"), enabled = editable,
                leadingIcon = { Glyph(G.PanelsTopLeft, size = 15.dp) })
        }
        @Composable fun ProviderChoice() {
            if (page.isNew) {
                AssistChip({ page.dialog = AgentDialog.Program }, { Text(page.program.agentTitle().ifEmpty { t(R.string.agent_choose) }) },
                    Modifier.testTag("agent-program"), enabled = editable, trailingIcon = { Glyph(G.ChevronDown, size = 15.dp) })
                if (page.fetching) CircularProgressIndicator(Modifier.size(15.dp), strokeWidth = 2.dp)
                else if (page.options.models.isNotEmpty()) {
                    val model = page.model?.title ?: t(R.string.agent_model)
                    val label = listOf(model, draft.model.effort).filter(String::isNotEmpty).joinToString(" · ")
                    AssistChip({ page.dialog = AgentDialog.Models }, { Text(label) }, Modifier.testTag("agent-model"),
                        enabled = editable, trailingIcon = { Glyph(G.ChevronDown, size = 15.dp) })
                }
            } else {
                AssistChip({ page.dialog = AgentDialog.Program }, { Text(page.program.agentTitle() + " · #${page.destination}") },
                    Modifier.testTag("agent-program"), enabled = !draft.sending, trailingIcon = { Glyph(G.ChevronDown, size = 15.dp) })
            }
        }
        if (!short || !page.isNew || !page.wide) {
            val split = page.isNew && !short
            if (split) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                ProviderChoice()
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                AgentPermissions()
                if (!split) ProviderChoice()
            }
        }
        References(draft.references, draft.text, editable) { draft.change(it, page.waiting) }
        val size = draft.size
        if (size > AgentMessage.MAX_BYTES) CopyText(t(R.string.agent_too_long), color = ink.danger)
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
            DraftReview(draft.recovery, draft.text.isEmpty() && page.ready) {
                if (draft === page.draft && draft.editable && draft.text.isEmpty() && page.ready) {
                    draft.review(it)
                    true
                } else false
            }
            Tool(G.Paperclip, t(R.string.agent_attach), Modifier.testTag("agent-add"), enabled = editable) { page.dialog = AgentDialog.Insert }
            if (!short || draft.text.isEmpty()) Tool(G.Mic, t(R.string.voice), Modifier.testTag("agent-voice"),
                enabled = editable && page.ready) { page.dialog = AgentDialog.Voice }
            Box(Modifier.weight(1f).clip(RoundedCornerShape(20.dp)).background(ink.base).padding(13.dp, 12.dp)) {
                if (draft.text.isEmpty()) Text(prompt, maxLines = 1, color = ink.quiet, fontSize = 16.sp)
                BasicTextField(
                    draft.input, Modifier.fillMaxWidth().testTag("agent-text").semantics { contentDescription = prompt },
                    readOnly = !editable, inputTransformation = InputTransformation.maxLengthReject(AgentMessage.MAX_BYTES * 2),
                    lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = if (short) 2 else 6), cursorBrush = SolidColor(ink.tint),
                    textStyle = LocalTextStyle.current.copy(color = ink.text, fontSize = 16.sp, lineHeight = 22.sp),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
                )
            }
            if (draft.text.contains('\n') || draft.text.length > 80) Tool(G.Expand, t(R.string.agent_draft_full),
                enabled = !draft.sending) { page.dialog = AgentDialog.Expand }
            val label = t(if (draft.uncertain) R.string.agent_retry else R.string.agent_send)
            IconButton(
                send, Modifier.size(48.dp).testTag("agent-send").semantics { contentDescription = label }, enabled = allowed,
            ) {
                val tone = if (allowed) ink.tint else ink.raised
                Box(Modifier.size(38.dp).clip(CircleShape).background(tone), contentAlignment = Alignment.Center) {
                    if (draft.sending) CircularProgressIndicator(Modifier.size(17.dp), strokeWidth = 2.dp)
                    else Glyph(if (draft.uncertain) G.RefreshCw else G.ArrowUp, tint = if (allowed) ink.onTint else ink.quiet, size = 21.dp)
                }
            }
        }
    }
}
