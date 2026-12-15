package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ModelCatalog
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.open
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.queued
import com.bgnresearch.moonship.bridge.sameReceipt
import com.bgnresearch.moonship.bridge.waiting
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

internal data class ModelSummary(val title: String, val effort: String)

internal data class AgentDelivery(
    val message: AgentMessage,
    val link: Long,
    val folder: String,
    val start: Boolean,
    val draft: AgentDraft,
    val source: Session,
    val destination: Session?,
    val answering: Turn?,
    val modelSummary: ModelSummary?,
)

internal enum class TurnAction { Stop, Recall, Resume, Collect }
internal data class TurnCommand(val action: TurnAction, val turn: Turn, val link: Long)
internal enum class AgentDialog { Program, Models, Folder, More, Expand, Search, Insert, Voice, Discard, DiscardRecall, Readdress }

internal class AgentPage(
    val host: Computer,
    val origin: Session? = host.selectedSession,
    val fromInbox: Boolean = false,
    initial: Turn? = null,
    forceNew: Boolean = false,
    val launch: AgentFolder? = null,
    val embedded: Boolean = false,
    val openTab: Boolean = false,
) : TaskPanel() {
    val book = host.agents
    val selectedText = origin?.view?.selectedText
    val visibleScreen = origin?.view?.visibleText
    private val keeper = host.profile.greeting
    private val blank = AgentDraft()
    private val startDraft = origin?.agent ?: blank
    private val live get() = host.interactive && keeper != null && host.profile.greeting == keeper
    private val newParent get() = origin?.takeIf { host.sessions[it.id] === it }
    private val legacyParent get() = destination?.let { host.sidebar.parents[it] }
    var destination by mutableStateOf(initial?.terminal ?: origin?.id?.takeIf {
        !forceNew && origin.facts.conversation && !fromInbox
    })
        private set
    var inbox by mutableStateOf(fromInbox && initial == null)
    var wide by mutableStateOf(false)
    var currentOnly by mutableStateOf(false)
    var filter by mutableStateOf("")
    var jumping by mutableStateOf(initial?.id)
    var history by mutableStateOf<List<Turn>>(emptyList())
        private set
    var legacy by mutableStateOf<List<Turn>>(emptyList())
        private set
    var loading by mutableStateOf(false)
        private set
    var options by mutableStateOf(ModelCatalog(emptyList()))
        private set
    var fetching by mutableStateOf(false)
        private set
    var modelError by mutableStateOf(false)
        private set
    var dialog by mutableStateOf<AgentDialog?>(null)
    var quote by mutableStateOf<Turn?>(null)
    var command by mutableStateOf<TurnCommand?>(null)
    var delivery by mutableStateOf<AgentDelivery?>(null)
    private var requested = initial
    private var loaded by mutableStateOf<Revision?>(null)
    private var revision by mutableIntStateOf(0)
    private var modelsVersion by mutableIntStateOf(0)
    private var closing = false
    val isNew get() = destination == null
    val shown get() = destination?.let(host.sessions::get)
    val preview get() = destination?.let(book::preview)
    val draft get() = destination?.let(book::draft) ?: startDraft
    val sourceChanged get() = isNew && launch != null && !launch.selected
    val source get() = if (isNew) newParent?.id else history.firstOrNull()?.parent ?: preview?.parent ?: legacyParent
    val parent get() = source?.let(host.sessions::get)
    val folder get() = (if (isNew) newParent else shown)?.facts?.folder.orEmpty()
    val waiting get() = history.lastOrNull { it.waiting }
    val address get() = waiting ?: history.lastOrNull()
    val firstPaused get() = history.firstOrNull { it.state == Turn.State.Paused }
        ?.takeIf { waiting == null && history.none { it.pending } }
    val program get() = if (isNew) draft.program else history.firstOrNull()?.agent
        ?: preview?.agent ?: shown?.facts?.app.orEmpty()
    val model get() = options.models.firstOrNull { it.id == draft.model.id }
    val modelSummary get() = if (!isNew) null else model?.let { ModelSummary(it.title, draft.model.effort) }
    val missingModel get() = isNew && !fetching && draft.model.validate(options.models) != draft.model
    val modern get() = book.modern == true
    val rows get() = if (modern) book.previews else legacy
    val currentEditor get() = !closing && (!embedded || !host.openingTerminal && origin != null &&
        origin === shown && origin.active && origin.showChat)
    val available get() = currentEditor && live && book.fresh && loaded == stamp() && !loading && !busy
    val ready get() = available && !draft.sending && parent?.let { !it.closing && !it.ended && it.facts.exitStatus == null } == true &&
        (isNew || shown?.let { !it.closing && !it.ended && it.facts.exitStatus == null } == true)
    val canSend get() = !sourceChanged && ready && (isNew || address != null && (modern || waiting != null)) &&
        (draft.editable || draft.uncertain) && !draft.stale(address) &&
        (!isNew || !options.signIn && !fetching && program in host.programs && !missingModel) &&
        draft.text.isNotBlank() && draft.size <= AgentMessage.MAX_BYTES && '\u0000' !in draft.text

    init {
        // Reopening the composer never grants edits on behalf of an old draft.
        if (launch != null && startDraft.editable) startDraft.task = false
    }

    fun chooseFolder(fleet: Fleet, candidate: AgentFolder) {
        dialog = null
        if (!isNew || fleet.panel !== this || fleet.selected !== host || fleet.locked || busy ||
            !draft.editable || !live || !candidate.valid || candidate.session.host !== host
        ) {
            problem = R.string.agent_context_stale
            return
        }
        // Each terminal owns its own draft. A folder change must not move the previous text.
        if (!candidate.selected) host.select(candidate.session.id)
        if (!candidate.selected) {
            problem = R.string.agent_context_stale
            return
        }
        fleet.back()
        fleet.open(AgentPage(host, candidate.session, forceNew = true, launch = candidate))
    }

    private data class Revision(
        val link: Long, val version: Long, val to: Int?, val active: Boolean, val reload: Int,
        val legacyStatus: String?, val marks: Long?,
    )

    private fun stamp(): Revision {
        val old = if (book.modern == false) shown?.facts else null
        return Revision(host.connectionId, host.sidebar.inboxRevision, destination, live, revision, old?.status, old?.marks)
    }

    private data class CatalogKey(
        val link: Long, val active: Boolean, val program: String, val counter: Int,
    )

    /** Observation is tied to the visible screen. On current hosts the
     * sidebar carries a revision, so a quiet conversation has no timer. */
    suspend fun observe() {
        snapshotFlow { stamp() }.collectLatest { value ->
            if (!value.active) {
                loaded = null
                return@collectLatest
            }
            var checking = false
            do {
                if (!checking) loading = true
                try {
                    book.refresh()
                    if (!book.fresh || !live) return@collectLatest
                    val id = value.to
                    val oldParent = legacyParent ?: newParent?.id
                    if (!modern && oldParent != null) {
                        legacy = book.api.inbox(oldParent)
                        for (turn in legacy) book.remember(turn)
                    }
                    if (id != null) {
                        val key = requested?.takeIf { it.terminal == id }?.id ?: book.receipt(id)
                        val result = if (key != null) book.api.history(key, id) else emptyList()
                        if (destination != id || !live || host.connectionId != value.link) return@collectLatest
                        requested = null
                        history = result
                        result.firstOrNull()?.let { shown?.rememberTitle(it) }
                        result.lastOrNull()?.let(book::remember)
                    }
                    if (isNew && startDraft.program.isBlank() && startDraft.editable) {
                        startDraft.program = host.programs.firstOrNull().orEmpty()
                        startDraft.model = book.models[startDraft.program] ?: ModelPick()
                    }
                    loaded = value
                    checking = !modern && history.any { it.pending }
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    loaded = null
                    if (live) problem = error.agentMessage()
                    return@collectLatest
                } finally { loading = false }
                if (checking) delay(1_250)
            } while (checking)
        }
    }

    suspend fun observeModels() {
        snapshotFlow {
            val name = startDraft.program.ifBlank { host.programs.firstOrNull().orEmpty() }
            CatalogKey(host.connectionId, live && isNew && (!inbox || wide) && name in host.programs, name, modelsVersion)
        }.collectLatest { key ->
            if (!key.active) return@collectLatest
            if (startDraft.program.isBlank() && startDraft.editable) {
                startDraft.program = key.program
                startDraft.model = book.models[key.program] ?: ModelPick()
            }
            fetching = true
            modelError = false
            options = ModelCatalog(emptyList())
            try {
                val rows = book.api.models(key.program)
                if (!isNew || key.program != program || !live || host.connectionId != key.link) return@collectLatest
                // Keep an explicit choice even when a refresh no longer lists it.
                // The user can review a replacement before anything is sent.
                options = rows
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                modelError = true
            } finally { fetching = false }
        }
    }

    fun refresh() {
        if (busy || !live) return
        run(onError = { problem = it.agentMessage() }) {
            book.refresh(force = true)
            host.readPrograms()
            revision++
            modelsVersion++
        }
    }

    fun models() { modelsVersion++ }

    fun choose(id: Int? = null, turn: Turn? = null, provider: String? = null) {
        if (busy || draft.sending) return
        problem = null
        dialog = null
        inbox = false
        jumping = turn?.id
        requested = turn
        if (id != destination) history = emptyList()
        destination = id
        if (provider != null && startDraft.editable && startDraft.program != provider) {
            startDraft.program = provider
            startDraft.model = book.models[provider] ?: ModelPick()
            startDraft.task = false
        }
        revision++
    }

    fun selectModel(name: String, pick: ModelPick, catalog: ModelCatalog, link: Long, failed: Boolean) {
        if (!isNew || !draft.editable || name !in host.programs || !live || link != host.connectionId ||
            sourceChanged || catalog.signIn || pick.validate(catalog.models) != pick
        ) {
            dialog = null
            problem = R.string.agent_changed
            return
        }
        if (program != name) {
            // A different provider needs fresh consent and its own model list.
            draft.task = false
            draft.program = name
        }
        options = catalog
        modelError = failed
        draft.model = pick
        book.models[name] = draft.model
        dialog = null
    }

    fun back(fleet: Fleet) {
        when {
            dialog != null -> dialog = null
            quote != null -> quote = null
            fromInbox && !inbox -> inbox = true
            !fromInbox && inbox -> inbox = false
            else -> fleet.back()
        }
    }

    fun open(fleet: Fleet, session: Session?) {
        if (session != null && live && host.sessions[session.id] === session) {
            dialog = null
            if (session === shown) session.presentChat(false)
            fleet.show(host, session.id)
        }
        else problem = R.string.agent_closed
    }

    fun append(text: String) {
        try {
            draft.append(text, address)
            problem = null
            dialog = null
        } catch (_: LinkException) {
            problem = if (draft.stale(address)) R.string.agent_changed else R.string.agent_too_long
        }
    }

    fun envelope(start: Boolean = false): AgentDelivery? {
        val parent = source ?: return null
        if (!canSend || start && !isNew) return null
        val reply = waiting
        val selected = if (isNew) model?.selection(program, draft.model.effort).orEmpty() else ""
        val message = AgentMessage(
            parent, program, draft.text, task = reply?.task ?: draft.task, model = selected, target = destination,
            replyTo = draft.replyTo, after = draft.after, tab = isNew && (draft.tab || openTab && modern),
        )
        val attempt = draft.attempt
        if (!message.valid || !modern && message.tab ||
            attempt != null && (message != attempt.message || draft.start != start)
        ) return null
        return AgentDelivery(message, host.connectionId, address?.folder?.ifEmpty { folder } ?: folder, start, draft,
            this.parent ?: return null, shown, address, modelSummary)
    }

    fun submit(fleet: Fleet, requested: AgentDelivery) {
        delivery = null
        if (envelope(requested.start) != requested) {
            problem = R.string.agent_changed
            return
        }
        val note = requested.draft
        val message = requested.message
        val attempt = note.prepare(message, requested.start)
        val protocol = modern
        problem = null
        // A delivery outlives its sheet. Closing it never resends, redirects
        // the result, or leaves a submitted message marked editable.
        host.scope.launch {
            try {
                note.recovery?.beforeSend(note.savedBody())
                currentCoroutineContext().ensureActive()
                val answering = requested.answering
                val original = requested.source
                val receiver = requested.destination
                fun Session.closed() = closing || ended || facts.exitStatus != null
                if (host.connectionId != requested.link || !live || host.sessions[message.parent] !== original ||
                    original.closed() || message.target != null &&
                    (receiver == null || host.sessions[message.target] !== receiver || receiver.closed()) ||
                    message.target == null && (original.facts.folder != requested.folder ||
                        launch != null && !launch.selected) ||
                    protocol && answering?.waiting == true &&
                    (!book.fresh || book.previews.none { it.waiting && it.sameReceipt(answering) })
                ) {
                    note.failed(attempt, refused = true)
                    if (!closing) problem = R.string.agent_changed else host.notice = R.string.agent_changed
                    return@launch
                }
                if (requested.start) {
                    val terminal = book.api.start(attempt, protocol)
                    note.complete(attempt)
                    if (!closing && fleet.panel === this@AgentPage && host.connectionId == requested.link) {
                        fleet.show(host)
                        host.selectOpened(terminal)
                    }
                } else {
                    val sent = book.api.send(attempt, protocol, answering)
                    book.remember(sent)
                    // The sidebar can arrive after the receipt. Never select a
                    // late tab if the composer or the connection has changed.
                    if (openTab && message.tab && !closing && fleet.panel === this@AgentPage) {
                        val shown = withTimeoutOrNull(5_000) {
                            snapshotFlow {
                                host.sessions[sent.terminal]?.takeIf { it.facts.conversation && !it.closing }
                            }.first { it != null }
                        }
                        if (shown != null && !closing && fleet.panel === this@AgentPage && !fleet.locked &&
                            host.connectionId == requested.link && host.sessions[sent.terminal] === shown &&
                            launch?.selected == true && fleet.selected === host && isNew
                        ) {
                            note.complete(attempt)
                            fleet.show(host, shown.id)
                            return@launch
                        }
                    }
                    note.complete(attempt)
                    if (!closing && destination == message.target && host.connectionId == requested.link) {
                        if (isNew) {
                            requestedDestination(sent)
                        } else if (history.none { it.id == sent.id }) {
                            history = history + sent
                        }
                        revision++
                    }
                }
            } catch (cancelled: CancellationException) {
                note.failed(attempt, refused = false)
                throw cancelled
            } catch (error: Exception) {
                note.failed(attempt, refused = error is LinkException &&
                    (error.failure == Failure.Remote || error.failure == Failure.Unsupported))
                val warning = error.agentMessage(delivery = note.uncertain)
                if (!closing && (fleet.panel === this@AgentPage || embedded && shown?.active == true)) problem = warning
                else host.notice = warning
                revision++
            }
        }
    }

    private fun requestedDestination(turn: Turn) {
        destination = turn.terminal
        requested = turn
        history = listOf(turn)
    }

    fun plan(action: TurnAction, turn: Turn) {
        if (ready || action == TurnAction.Collect && available) command = TurnCommand(action, turn, host.connectionId)
    }

    fun apply(change: TurnCommand) {
        command = null
        val turn = change.turn
        if (!available || host.connectionId != change.link || turn !in history ||
            change.action != TurnAction.Collect && !ready ||
            change.action == TurnAction.Recall && (!turn.queued || draft.recalled != null) ||
            change.action == TurnAction.Resume && turn != firstPaused
        ) {
            problem = R.string.agent_changed
            return
        }
        val note = draft
        run(onError = {
            problem = it.agentMessage(delivery = true)
            revision++
        }) {
            when (change.action) {
                TurnAction.Collect -> book.api.collect(turn)
                TurnAction.Resume -> book.api.resume(turn)
                TurnAction.Stop -> book.api.cancel(turn)
                TurnAction.Recall -> {
                    val saved = book.api.cancel(turn)
                    note.recalled = saved
                    if (waiting == null) note.restore(saved)
                }
            }
            revision++
        }
    }

    override fun close() {
        closing = true
        history = emptyList()
        super.close()
    }
}
