package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.bridge.AgentAttempt
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.Consultations
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.open
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.queued
import com.bgnresearch.moonship.bridge.waiting
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

internal data class ModelPick(val id: String = "", val effort: String = "") {
    fun validate(models: List<AgentModel>): ModelPick {
        val option = models.firstOrNull { it.id == id } ?: return ModelPick()
        return ModelPick(id, effort.takeIf { it in option.efforts }.orEmpty())
    }
}

/** A draft belongs to the question or last turn the author actually saw.
 * A new message or clarification requires a new review before sending. */
internal class AgentDraft(val recovery: DraftWriter? = null) {
    var input by mutableStateOf(TextFieldState())
        private set
    val text get() = input.text.toString()
    var program by mutableStateOf("")
    var model by mutableStateOf(ModelPick())
    var tab by mutableStateOf(false)
    var task by mutableStateOf(false)
    var sending by mutableStateOf(false)
    var recalled by mutableStateOf<Turn?>(null)
    var attempt by mutableStateOf<AgentAttempt?>(null)
        private set
    private var prior: AgentAttempt? = null
    private var priorStart = false
    var start by mutableStateOf(false)
        private set
    var replyTo by mutableStateOf<String?>(null)
        private set
    var after by mutableStateOf<String?>(null)
        private set
    val uncertain get() = !sending && attempt != null
    val editable get() = !sending && attempt == null
    val size get() = text.toByteArray().size

    fun savedBody(): DraftBody {
        val previous = attempt ?: prior?.takeIf { it.message.body == text }
        return DraftBody(text, replyTo, previous, if (attempt != null) start else priorStart, after)
    }

    fun review(body: DraftBody) {
        if (!editable || text.isNotEmpty()) return
        task = false
        prior = body.attempt?.takeIf { it.message.body == body.text }
        priorStart = body.start
        replyTo = body.replyTo
        after = body.after
        input.setTextAndPlaceCursorAtEnd(body.text)
    }

    private fun bind(turn: Turn?) {
        replyTo = turn?.takeIf { it.waiting }?.id
        after = turn?.takeUnless { it.waiting }?.id
    }

    fun arm(turn: Turn?) {
        if (editable && text.isBlank()) bind(turn)
    }

    fun change(value: String, turn: Turn? = null) {
        if (!editable) return
        if (text.isBlank() || value.isBlank()) bind(turn)
        input.setTextAndPlaceCursorAtEnd(value)
        recovery?.schedule(savedBody())
    }

    fun stale(turn: Turn?) = text.isNotBlank() &&
        ((replyTo ?: after) != turn?.id || (replyTo != null) != (turn?.waiting == true))

    fun readdress(turn: Turn?) {
        if (!editable) return
        task = false
        bind(turn)
    }

    fun append(value: String, turn: Turn? = null) {
        if (!editable || stale(turn)) throw LinkException(Failure.Conflict)
        if (value.isNotEmpty()) change(appendReview(text, value), turn)
    }

    fun prepare(message: AgentMessage, launch: Boolean): AgentAttempt {
        val previous = attempt
        if (sending || message.body != text || message.replyTo != replyTo || message.after != after ||
            previous != null && (previous.message != message || launch != start)
        ) {
            throw LinkException(Failure.Conflict)
        }
        val next = message.attempt(previous ?: prior?.takeIf { priorStart == launch })
        start = launch
        attempt = next
        sending = true
        return next
    }

    fun failed(sent: AgentAttempt, refused: Boolean) {
        if (attempt !== sent) return
        sending = false
        if (refused) attempt = null
    }

    fun complete(sent: AgentAttempt) {
        if (attempt !== sent) return
        sending = false
        clear()
    }

    fun clear() {
        if (sending) return
        attempt = null
        prior = null
        priorStart = false
        start = false
        task = false
        input = TextFieldState()
        bind(null)
        recovery?.schedule(DraftBody(""), immediate = true)
    }

    fun restore(turn: Turn) {
        if (!editable || text.isNotEmpty() || recalled !== turn) return
        task = false
        input.setTextAndPlaceCursorAtEnd(turn.question)
        bind(turn)
        recalled = null
    }
}

/** One overview per link and advertised revision. The shared book contains
 * previews only. The full transcript lives in the open conversation page. */
internal class AgentBook(private val host: Computer) {
    val api = Consultations(host::request)
    private val lock = Mutex()
    private val drafts = mutableMapOf<Int, AgentDraft>()
    val models = mutableMapOf<String, ModelPick>()
    var previews by mutableStateOf<List<Turn>>(emptyList())
        private set
    private var connection by mutableLongStateOf(-1L)
    private var revision by mutableLongStateOf(0L)
    private var support by mutableStateOf<Boolean?>(null)
    val modern: Boolean? get() = support.takeIf { host.connectionId == connection }
    val fresh get() = host.interactive && connection == host.connectionId &&
        (support == false || revision == host.sidebar.inboxRevision)
    private val latest = mutableMapOf<Int, String>()

    fun draft(id: Int): AgentDraft = drafts.getOrPut(id) {
        val keeper = host.profile.greeting
        AgentDraft(DraftWriter(host.app.drafts) {
            if (keeper != host.profile.greeting) null else DraftScope.of(host.profile, id, DraftKind.Conversation)
        })
    }
    private val byTerminal by derivedStateOf {
        buildMap<Int, Turn> {
            for (turn in previews) if ((get(turn.terminal)?.number ?: 0) < turn.number) put(turn.terminal, turn)
        }
    }
    fun preview(id: Int) = byTerminal[id]
    fun receipt(id: Int) = preview(id)?.id ?: latest[id] ?: host.profile.receipts[id]

    suspend fun refresh(force: Boolean = false) = lock.withLock {
        if ((!force && fresh) || !host.interactive) return@withLock
        val expected = host.connectionId
        val version = host.sidebar.inboxRevision
        if (!force && modern == false) return@withLock
        val rows = api.overview()
        if (!host.interactive || host.connectionId != expected) throw LinkException(Failure.Offline)
        if (version != host.sidebar.inboxRevision) return@withLock
        support = rows != null
        previews = rows.orEmpty()
        for (row in previews) host.sessions[row.terminal]?.rememberTitle(row)
        connection = expected
        revision = version
        val active = rows.orEmpty().mapTo(mutableSetOf()) { it.terminal }
        drafts.entries.removeAll { (id, draft) ->
            id !in active && id !in host.sessions && draft.text.isEmpty() && !draft.sending && draft.recalled == null
        }
        latest.keys.retainAll(active + host.sessions.keys)
    }

    fun remember(turn: Turn) {
        host.sessions[turn.terminal]?.rememberTitle(turn)
        latest[turn.terminal] = turn.id
        host.rememberReceipt(turn)
    }

    fun clear() {
        drafts.clear()
        models.clear()
        previews = emptyList()
        latest.clear()
        connection = -1
        support = null
    }
}

internal val Session.latestTurn: Turn?
    get() = if (facts.conversation && host.agents.modern == true) host.agents.preview(id) else null

/** The names a shell goes by alone: a tab of one is called by its folder too (0.31), "orbit · zsh", never "sh" twice. */
private val SHELLS = setOf("sh", "zsh", "bash", "fish", "dash", "ksh", "tcsh", "nu", "pwsh", "-sh", "-zsh", "-bash")

/** What a tab is called: the one name of what is in it, which its row in the list has too ([called]). */
internal val Session.tabTitle: String get() = called(facts)

/** What it is called while nobody gave it a name: by its conversation, or by its program. */
internal val Session.ownTitle: String get() = called(facts.copy(name = ""))

private fun Session.called(facts: Facts): String {
    val words = if (facts.conversation) conversationTitle.ifBlank { latestTurn?.question?.summaryLine().orEmpty() } else ""
    return facts.called(facts.programTitle, host.projects.firsts[id], words, host.sidebar.profiles[id]?.let { of -> host.projects.listing.profiles?.firstOrNull { it.id == of }?.title })
}

/** What its program calls it, and a shell its folder too, whatever name a person gave it. */
internal val Facts.programTitle: String
    get() {
        val label = copy(name = "").label
        val place = folder.trimEnd('/').substringAfterLast('/')
        return if (label.trim() in SHELLS && place.isNotEmpty()) "$place · ${label.trim().removePrefix("-")}" else label
    }

internal val Turn.statusLabel: Int
    get() = when (state) {
        Turn.State.Running -> R.string.working
        Turn.State.Answered -> R.string.agent_answered
        Turn.State.Failed -> R.string.agent_failed
        Turn.State.Cancelled -> R.string.agent_stopped
        Turn.State.Queued -> R.string.agent_queued
        Turn.State.NeedsInput -> R.string.list_answer
        Turn.State.Paused -> R.string.paused
        Turn.State.Clarified -> R.string.agent_clarified
        Turn.State.Stopping -> R.string.agent_stopping
    }

internal fun Turn.order() = when {
    waiting -> 0
    state == Turn.State.Paused -> 1
    pending || queued -> 2
    unread && !open -> 3
    else -> 4
}

internal fun String.summaryLine() = take(384).lineSequence().map { line ->
    line.trim().trimStart('#', '>', ' ').replace("**", "").replace("__", "")
}.filter { it.isNotBlank() }.joinToString(" ")

internal fun String.agentTitle() = when (this) {
    "claude" -> "Claude Code"
    "codex" -> "Codex"
    "pi" -> "Pi"
    "opencode" -> "OpenCode"
    "agy" -> "Antigravity"
    else -> this
}

internal fun Exception.agentMessage(delivery: Boolean = false): Int {
    if (this is LinkException && failure == Failure.Remote) return when (detail) {
        "malformed request" -> R.string.failure_unsupported
        "the opening Terminal is no longer running", "the Helper is closed" -> R.string.agent_closed
        "that question is no longer waiting for input", "that turn has already ended",
        "these questions have changed", "this message is no longer queued", "the conversation has changed" -> R.string.agent_changed
        "unknown or expired receipt", "unknown receipt" -> R.string.agent_expired
        "too many concurrent tasks, wait for a reply" -> R.string.agent_limit
        "request key already used for a different turn" -> R.string.agent_key_used
        else -> R.string.agent_refused
    }
    return if (delivery) R.string.agent_uncertain else failure().message()
}
