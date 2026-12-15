package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.maxLengthReject
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ModelCatalog
import kotlinx.coroutines.CancellationException

@Composable
internal fun AgentDialogs(fleet: Fleet, page: AgentPage) {
    val host = page.host
    val context = LocalContext.current
    val draft = page.draft
    val close = { page.dialog = null }
    when (page.dialog) {
        AgentDialog.Folder -> {
            val folders = host.sidebar.ordered.mapNotNull(host.sessions::get)
                .filter { it.usableForAgent() }.map(::AgentFolder)
            AgentFolderSheet(fleet, folders, page.launch ?: page.origin?.let(::AgentFolder), close) {
                page.chooseFolder(fleet, it)
            }
        }
        AgentDialog.Program -> Sheet(t(R.string.agent_choose), close) {
            CopyText(t(R.string.agent_choose_hint, host.profile.name))
            val available = host.programs
            if (available.isEmpty()) ErrorNote(t(R.string.agent_no_programs), page::refresh)
            if (page.origin != null) {
                Group {
                    for ((index, name) in available.withIndex()) {
                        if (index > 0) Rule()
                        val active = page.isNew && page.program == name
                        Detail(
                            name.agentTitle(), Modifier.testTag("agent-program-$name"), icon = G.Bot,
                            enabled = !draft.sending, end = { if (active) Glyph(G.Check) },
                        ) { page.choose(provider = name) }
                    }
                }
            }
            val threads = page.rows.distinctBy { it.terminal }
            if (threads.isNotEmpty()) {
                Section(t(R.string.continue_action))
                Group {
                    for ((index, item) in threads.withIndex()) {
                        if (index > 0) Rule()
                        Detail(item.agent.agentTitle() + " · #${item.terminal}", subtitle = item.question.take(112),
                            icon = G.MessagesSquare, enabled = !draft.sending) { page.choose(item.terminal, item) }
                    }
                }
            }
        }
        AgentDialog.More -> Sheet(t(R.string.options), close) {
            Group {
                if (page.embedded) {
                    Detail(t(R.string.agent_search), Modifier.testTag("agent-search"), icon = G.Search) {
                        page.dialog = AgentDialog.Search
                    }
                    Rule()
                }
                if (!page.isNew && page.origin != null) {
                    Detail(t(R.string.agent_new), icon = G.SquarePen, enabled = !draft.sending) {
                        if (page.embedded) {
                            close()
                            fleet.openAgents(host)
                        } else page.choose()
                    }
                    Rule()
                }
                Detail(t(R.string.agent_draft_full), icon = G.Expand, enabled = !draft.sending) { page.dialog = AgentDialog.Expand }
                if (page.isNew && page.modern && !page.openTab) {
                    Rule()
                    Toggle(t(R.string.prompt_layout), draft.tab, Modifier.testTag("agent-tab"),
                        icon = G.PanelsTopLeft, enabled = draft.editable) { draft.tab = it }
                }
                if (page.isNew) {
                    Rule()
                    val request = page.envelope(start = true)
                    Detail(t(R.string.agent_as_terminal), Modifier.testTag("agent-start"), t(R.string.agent_terminal_hint),
                        icon = G.SquareTerminal, enabled = request != null) {
                        close()
                        page.delivery = request
                    }
                }
                page.origin?.let {
                    Rule()
                    NewAgentTab(fleet, it, close)
                }
            }
            Group {
                page.shown?.let { thread ->
                    Detail(t(R.string.terminal) + " · #${thread.id}", icon = G.Terminal) { page.open(fleet, thread) }
                    Rule()
                }
                page.parent?.let { source ->
                    Detail(t(R.string.agent_show_owner), icon = G.CornerDownLeft, subtitle = source.facts.label) { page.open(fleet, source) }
                    Rule()
                }
                Detail(t(R.string.refresh), icon = G.RefreshCw, enabled = host.interactive && !page.busy) {
                    close()
                    page.refresh()
                }
            }
            Group {
                Detail(t(R.string.mail_all), icon = G.MessagesSquare) { close(); fleet.open(Mailbox(fleet)) }
                for (section in LibrarySection.entries) {
                    Rule()
                    Detail(t(section.title), icon = section.icon) { close(); fleet.open(AgentLibrary(host, section)) }
                }
            }
            if (draft.text.isNotBlank()) Action(t(R.string.agent_discard), icon = G.Trash, danger = true,
                enabled = !draft.sending) { page.dialog = AgentDialog.Discard }
        }
        AgentDialog.Voice -> VoiceDialog(remember(page) { DraftDestination.agent(page) }, close)
        AgentDialog.Insert -> AttachmentPicker(remember(page) { DraftDestination.agent(page) }, close) {
            val screen = page.visibleScreen ?: page.origin?.screen?.text
            Group {
                page.selectedText?.takeIf { it.isNotBlank() }?.let { selected ->
                    Detail(t(R.string.agent_attach_selection), icon = G.TextCursorInput) { close(); page.append(selected) }
                    Rule()
                }
                if (!screen.isNullOrBlank()) {
                    Detail(t(R.string.agent_attach_screen), Modifier.testTag("agent-use-screen"), icon = G.Terminal) {
                        close()
                        page.append(screen.trimEnd())
                    }
                    Rule()
                }
                Detail(t(R.string.agent_attach_clip), icon = G.Clipboard) {
                    close()
                    val value = context.pasted()
                    if (value.isNullOrEmpty()) host.notice = R.string.clipboard_empty else page.append(value)
                }
            }
        }
        AgentDialog.Discard, AgentDialog.DiscardRecall -> {
            val recall = page.dialog == AgentDialog.DiscardRecall
            Confirm(t(R.string.agent_discard), t(R.string.agent_discard_text), t(R.string.remove), close, danger = true) {
                if (recall) draft.recalled = null else draft.clear()
                page.problem = null
                close()
            }
        }
        AgentDialog.Readdress -> {
            val question = remember(page, draft) { page.address }
            Confirm(t(R.string.agent_readdress_title), t(R.string.agent_readdress_text), t(R.string.continue_action), close) {
                if (page.ready && page.address == question && (question != null || page.isNew)) draft.readdress(question)
                else page.problem = R.string.agent_changed
                close()
            }
        }
        AgentDialog.Models, AgentDialog.Search, AgentDialog.Expand, null -> Unit
    }
    page.command?.let { request ->
        val (title, detail, label) = when (request.action) {
            TurnAction.Collect -> Triple(R.string.agent_collect, R.string.agent_collect_hint, R.string.confirm)
            TurnAction.Stop -> Triple(R.string.agent_stop_title, R.string.agent_stop_hint, R.string.stop)
            TurnAction.Recall -> Triple(R.string.agent_recall_title, R.string.agent_recall_hint, R.string.agent_recall)
            TurnAction.Resume -> Triple(R.string.agent_resume, R.string.agent_resume_hint, R.string.agent_resume)
        }
        Confirm(t(title), t(detail), t(label), { page.command = null }, danger = request.action == TurnAction.Stop) {
            page.apply(request)
        }
    }
    page.delivery?.let { request ->
        val message = request.message
        val again = request.draft.uncertain
        val action = when {
            again -> R.string.agent_retry
            request.start -> R.string.agent_as_terminal
            message.task -> R.string.agent_send_task
            else -> R.string.agent_send
        }
        val cancel = { page.delivery = null }
        Sheet(t(if (request.start) R.string.agent_start_title else action), cancel) {
            Group {
                Detail(host.profile.name, subtitle = request.folder, icon = G.Laptop)
                Rule()
                val destination = message.target?.let { "#$it" } ?: t(if (message.tab) R.string.agent_tab else R.string.agent_helper)
                val model = request.modelSummary?.label() ?: t(R.string.prompt_default_model)
                val detail = if (message.target == null) "$model · $destination" else destination
                Detail(message.program.agentTitle(), Modifier.testTag("agent-confirm-target"), subtitle = detail, icon = G.Bot)
            }
            if (again) CopyText(t(R.string.agent_uncertain), color = ink.warning)
            if (message.task) CopyText(t(R.string.agent_task_hint), color = ink.warning)
            SelectionContainer { Text(message.body, Modifier.fillMaxWidth().heightIn(max = 240.dp).verticalScroll(rememberScrollState())) }
            if (page.envelope(request.start) != request) ErrorNote(t(R.string.agent_changed))
            Action(t(action), Modifier.testTag("agent-confirm-send"), icon = G.Send,
                enabled = page.envelope(request.start) == request) { page.submit(fleet, request) }
            Action(t(R.string.cancel), secondary = true, onClick = cancel)
        }
    }
}

/** Both picks are staged locally until Done. Backing out of the chooser
 * leaves the draft, previous model and edit permission untouched. */
@Composable
internal fun AgentModels(fleet: Fleet, page: AgentPage, back: () -> Unit) {
    BackHandler(onBack = back)
    val host = page.host
    val link = remember(page) { host.connectionId }
    var program by remember(page) { mutableStateOf(page.program) }
    var query by remember(program) { mutableStateOf("") }
    var choice by remember(program) {
        mutableStateOf(if (program == page.program) page.draft.model else page.book.models[program] ?: ModelPick())
    }
    var rows by remember(program) { mutableStateOf<ModelCatalog?>(null) }
    var failed by remember(program) { mutableStateOf(false) }
    var attempts by remember(program) { mutableIntStateOf(0) }
    val current = host.interactive && page.isNew && host.connectionId == link &&
        !page.sourceChanged && page.draft.editable && program in host.programs
    LaunchedEffect(program, attempts, current) {
        if (!current) return@LaunchedEffect
        if (program == page.program && attempts == 0 && !page.fetching && !page.modelError) {
            rows = page.options
        } else {
            failed = false
            rows = null
            try {
                rows = page.book.api.models(program)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                failed = true
                rows = ModelCatalog(emptyList())
            }
        }
        choice = choice.validate(rows?.models.orEmpty())
    }
    val options = rows?.models.orEmpty()
    val active = options.firstOrNull { it.id == choice.id }
    val filter = query.trim()
    val filtered = options.filter { it.title.contains(filter, true) || it.id.contains(filter, true) }
    Column(Modifier.fillMaxSize().background(ink.base)) {
        Top(t(R.string.prompt_agent), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.Check, t(R.string.done), Modifier.testTag("agent-model-save"),
                enabled = current && rows != null && rows?.signIn != true) {
                rows?.let { page.selectModel(program, choice, it, link, failed) }
            }
        }
        LazyColumn(Modifier.weight(1f).testTag("agent-models-list"), contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            item {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (name in host.programs) {
                        FilterChip(name == program, { program = name }, { Text(name.agentTitle()) },
                            Modifier.testTag("agent-program-$name"), enabled = host.interactive && link == host.connectionId,
                            leadingIcon = if (name == program) { { Glyph(G.Check, size = 16.dp) } } else null)
                    }
                }
            }
            if (program != page.program && page.draft.task) item {
                CopyText(t(R.string.prompt_change_provider), Modifier.testTag("agent-edit-reset"), color = ink.warning)
            }
            if (host.programs.isEmpty()) item { CopyText(t(R.string.agent_no_programs)) }
            else if (!current) item { ErrorNote(t(R.string.agent_changed)) }
            else if (rows == null) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
            else if (rows?.signIn == true) item { ErrorNote(t(R.string.agent_sign_in)) { attempts++ } }
            else if (failed) item { ErrorNote(t(R.string.agent_model_missing)) { attempts++ } }
            else if (options.isEmpty()) item { CopyText(t(R.string.prompt_no_models)) }
            else {
                item { Section(t(R.string.agent_model, program.agentTitle())) }
                if (options.size > 6) item {
                    Field(query, t(R.string.agent_model_search), icon = G.Search) { query = it.take(180) }
                }
                if (filter.isEmpty()) item {
                    Detail(t(R.string.agent_default), Modifier.testTag("agent-default"), icon = G.Bot,
                        end = { if (choice.id.isEmpty()) Glyph(G.Check) }) { choice = ModelPick() }
                }
                items(filtered, key = { it.id }) { model ->
                    Column {
                        Detail(model.title, Modifier.testTag("agent-choice-${model.id}"), model.id.takeIf { it != model.title },
                            end = { if (choice.id == model.id) Glyph(G.Check) }) {
                            if (choice.id != model.id) choice = ModelPick(model.id)
                            query = ""
                        }
                        if (active == model && active.efforts.isNotEmpty() && filter.isBlank()) {
                            Section(t(R.string.agent_reasoning))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                                for (level in listOf("") + active.efforts) {
                                    val label = when {
                                        level.isNotEmpty() -> effortLabel(level)
                                        active.standard.isNotEmpty() -> t(R.string.prompt_model_default_effort, effortLabel(active.standard))
                                        else -> t(R.string.agent_default)
                                    }
                                    FilterChip(choice.effort == level, { choice = choice.copy(effort = level) }, { Text(label) },
                                        Modifier.testTag("agent-effort-$level"))
                                }
                            }
                        }
                        Rule()
                    }
                }
                if (filtered.isEmpty() && filter.isNotEmpty()) item { CopyText(t(R.string.no_matches)) }
            }
            item {
                Detail(t(R.string.prompt_setup), Modifier.testTag("agent-model-setup"), icon = G.Settings) {
                    back()
                    fleet.open(AgentLibrary(host, LibrarySection.Setup))
                }
            }
        }
    }
}

@Composable
internal fun ExpandedMessage(page: AgentPage, back: () -> Unit) {
    BackHandler(onBack = back)
    val draft = page.draft
    Column(Modifier.fillMaxSize().background(ink.base)) {
        Top(t(R.string.agent_draft), page.program.agentTitle()) {
            Tool(G.Check, t(R.string.done), Modifier.testTag("agent-collapse"), onClick = back)
        }
        if (draft.size > AgentMessage.MAX_BYTES) ErrorNote(t(R.string.agent_too_long))
        OutlinedTextField(
            draft.input, Modifier.fillMaxWidth().weight(1f).padding(14.dp).testTag("agent-expanded"),
            inputTransformation = InputTransformation.maxLengthReject(AgentMessage.MAX_BYTES * 2),
            readOnly = !draft.editable || draft.stale(page.address),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
        )
    }
}
