package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal enum class MailGroup(val title: Int) {
    Attention(R.string.mail_attention), Working(R.string.working), Results(R.string.mail_results)
}
internal enum class MailAction { Reply, Resume, Stop, Dismiss, Discard }

/** A reconnect can restore an unsent reply. A new account, installation,
 * Keeper, terminal or receipt can never inherit one. */
internal data class MailKey(
    val host: String, val account: String, val keeper: String?, val terminal: Int, val receipt: String?,
) {
    override fun toString() = "MailKey(terminal=$terminal)"
}

internal class MailEntry(
    val host: Computer, val id: Int, val preview: Turn? = null, val unsent: Boolean = false,
) {
    val key = MailKey(host.id, host.accountKey, host.profile.keeper, id, preview?.id)
    val link = host.connectionId
    val facts = host.facts[id]
    val terminal = host.sessions[id]
    val parent = preview?.parent?.let(host.sessions::get)
    val group: MailGroup get() = when {
        unsent -> MailGroup.Attention
        preview != null -> when (preview.state) {
            Turn.State.NeedsInput, Turn.State.Paused, Turn.State.Failed -> MailGroup.Attention
            Turn.State.Running, Turn.State.Queued, Turn.State.Stopping -> MailGroup.Working
            else -> MailGroup.Results
        }
        (facts?.openAsyncQuestions ?: 0) > 0 || facts?.status in listOf("blocked", "error") -> MailGroup.Attention
        facts?.status == "working" -> MailGroup.Working
        else -> MailGroup.Results
    }
    val title: String get() {
        val turn = preview
        if (turn == null) return facts?.label ?: "#$id"
        val content = if (turn.waiting) turn.answer else turn.question
        return content.summaryLine().ifBlank { turn.agent.agentTitle() }
    }
    val description: String get() {
        val turn = preview ?: return facts?.message.orEmpty()
        return (if (turn.waiting) turn.question else turn.answer).summaryLine()
    }

    fun contains(query: List<String>): Boolean {
        if (query.isEmpty()) return true
        val text = listOf(title, description, host.profile.name, "#$id", preview?.agent.orEmpty(),
            preview?.model.orEmpty(), preview?.folder.orEmpty(), facts?.searchable().orEmpty()).joinToString(" ")
        return query.all { text.contains(it, ignoreCase = true) }
    }

    fun connected(fleet: Fleet) = !unsent && !fleet.locked && host in fleet.saved && host.profile.isBridge &&
        host.interactive && host.connectionId == link && host.accountKey == key.account && host.profile.keeper == key.keeper

    fun live(fleet: Fleet, opener: Boolean = false): Session? {
        if (!connected(fleet)) return null
        val value = (if (opener) parent else terminal) ?: return null
        if (host.sessions[value.id] !== value || value.closing || value.ended || value.facts.exitStatus != null) return null
        if (!opener && preview != null && !value.facts.conversation) return null
        return value
    }

    fun canChange(fleet: Fleet, full: Turn?): Boolean {
        if (live(fleet) == null || key in host.agents.changing) return false
        if (preview == null) {
            val revision = facts?.questionRevision ?: return false
            return full == null && facts.openAsyncQuestions > 0 && revision != 0L &&
                host.facts[id]?.questionRevision == revision
        }
        if (full == null || !preview.sameReceipt(full) || live(fleet, true) == null) return false
        val book = host.agents
        return book.modern == true && book.fresh && host.sidebar.inboxRevision != 0L &&
            book.previews.any { it.sameReceipt(full) && it.state == full.state }
    }
}

internal class MailDraft(val original: MailEntry) {
    val input = TextFieldState()
    val value get() = input.text.toString()
    var previous by mutableStateOf<AgentAttempt?>(null)
    val valid get() = value.let { text ->
        text.isNotBlank() && '\u0000' !in text &&
            text.toByteArray().let { it.size <= AgentMessage.MAX_BYTES && it.decodeToString() == text }
    }
}

internal fun Fleet.mailEntries(): List<MailEntry> {
    if (locked) return emptyList()
    val result = mutableListOf<MailEntry>()
    for (host in saved) {
        if (!host.profile.isBridge) continue
        val book = host.agents
        val keys = mutableSetOf<MailKey>()
        if (host.interactive) {
            val turns = if (book.fresh && host.sidebar.inboxRevision != 0L) book.previews else emptyList()
            val managed = turns.mapTo(mutableSetOf()) { it.terminal }
            for (turn in turns) {
                val row = MailEntry(host, turn.terminal, turn)
                keys += row.key
                result += row
            }
            for (id in host.sidebar.ordered) {
                if (id in managed) continue
                val facts = host.facts[id] ?: continue
                if (facts.exitStatus == null && (facts.needsAttention || facts.status == "working" || facts.conversation)) {
                    result += MailEntry(host, id)
                }
            }
        }
        for ((key, draft) in book.replies) {
            if (key !in keys && key !in book.changing && key.account == host.accountKey && key.keeper == host.profile.keeper &&
                draft.value.isNotEmpty()) result += MailEntry(host, key.terminal, draft.original.preview, unsent = true)
        }
    }
    return result.sortedBy { it.group.ordinal }
}

internal data class MailReview(
    val action: MailAction, val item: MailEntry, val turn: Turn?, val draft: MailDraft?, val body: String,
) {
    override fun toString() = "MailReview($action)"
}

internal class Mailbox(val fleet: Fleet) : TaskPanel() {
    var item by mutableStateOf<MailEntry?>(null)
        private set
    var full by mutableStateOf<Turn?>(null)
        private set
    var confirmation by mutableStateOf<MailReview?>(null)
    var query by mutableStateOf("")
    var group by mutableStateOf<MailGroup?>(null)
    var reload by mutableIntStateOf(0)
    val issues = mutableStateMapOf<String, Int>()
    private var closed = false
    val note get() = item?.let { it.host.agents.replies[it.key] }
    val sending get() = item?.let { it.key in it.host.agents.changing } == true
    val writable get() = !busy && !sending && item?.canChange(fleet, full) == true

    fun back() {
        if (confirmation != null) confirmation = null
        else if (item != null) clear()
        else fleet.back()
    }

    private fun clear() {
        cancelTask()
        val old = item
        if (old != null && !sending && note?.value?.isEmpty() == true) old.host.agents.replies.remove(old.key)
        item = null
        full = null
        confirmation = null
        problem = null
    }

    override fun close() {
        closed = true
        clear()
        super.close()
    }

    fun show(row: MailEntry) {
        if (busy || confirmation != null) return
        clear()
        item = row
        if (row.unsent || row.preview == null) return
        if (!row.connected(fleet)) {
            problem = R.string.agent_changed
            return
        }
        run(onError = { if (item === row) problem = it.agentMessage() }) {
            val detail = row.host.agents.api.detail(row.preview)
            if (item !== row || !row.connected(fleet)) throw LinkException(Failure.Offline)
            full = detail
            if (detail.waiting && row.key !in row.host.agents.replies) {
                row.host.agents.replies[row.key] = MailDraft(row)
            }
        }
    }

    /** Only follow a transition for this receipt. If another device
     * answered, keep the exact question and the unsent reply in place. */
    fun follow(row: MailEntry, preview: Turn?) {
        val previous = full ?: return
        if (item !== row || preview == null || busy || sending || confirmation != null ||
            !row.connected(fleet) || !previous.sameReceipt(preview) ||
            previous.state == preview.state || !note?.value.isNullOrEmpty()
        ) return
        show(MailEntry(row.host, row.id, preview))
    }

    fun refresh(row: MailEntry) {
        if (item !== row || busy || sending || confirmation != null) return
        reload++
        val head = fleet.mailEntries().firstOrNull { it.key == row.key && !it.unsent }
        if (head != null && (row.preview == null || head.preview?.sameReceipt(row.preview) == true)) show(head)
        else if (row.connected(fleet)) show(row)
        else problem = R.string.agent_changed
    }

    fun jump(opener: Boolean) {
        val row = item ?: return
        val target = row.live(fleet, opener)
        if (target == null) problem = R.string.agent_changed
        else fleet.show(row.host, target.id)
    }

    fun conversation() {
        val row = item ?: return
        val turn = full ?: return
        if (!row.connected(fleet)) {
            problem = R.string.agent_changed
            return
        }
        fleet.open(AgentPage(row.host, row.parent, fromInbox = true, initial = turn))
    }

    fun prepare(action: MailAction) {
        val row = item ?: return
        val draft = note
        val turn = full
        val allowed = when (action) {
            MailAction.Discard -> !sending && !draft?.value.isNullOrEmpty()
            MailAction.Reply -> writable && turn?.waiting == true && draft?.valid == true &&
                draft.original.preview?.sameReceipt(turn) == true
            MailAction.Dismiss -> writable && turn == null
            MailAction.Resume -> writable && turn?.state == Turn.State.Paused
            MailAction.Stop -> writable && turn?.open == true && turn.state != Turn.State.Stopping
        }
        if (allowed) confirmation = MailReview(action, row, turn, draft, draft?.value.orEmpty())
    }

    fun confirm(review: MailReview) {
        if (confirmation !== review) return
        confirmation = null
        val row = review.item
        val turn = review.turn
        val draft = review.draft
        val host = row.host
        val book = host.agents
        if (row !== item || turn !== full || sending || draft !== note || draft?.value.orEmpty() != review.body) {
            problem = R.string.agent_changed
            return
        }
        if (review.action == MailAction.Discard) {
            book.replies.remove(row.key)
            if (row.unsent || turn?.waiting != true) clear() else book.replies[row.key] = MailDraft(row)
            return
        }
        if (!writable) {
            problem = R.string.agent_changed
            return
        }
        val attempt = if (review.action == MailAction.Reply) {
            if (draft == null || !draft.valid || turn?.waiting != true || draft.original.preview?.sameReceipt(turn) != true) return
            val message = AgentMessage(turn.parent, turn.agent, review.body, task = turn.task,
                target = turn.terminal, replyTo = turn.id)
            message.attempt(draft.previous).also { draft.previous = it }
        } else null
        problem = null
        book.changing += row.key
        host.scope.launch {
            try {
                val received = when (review.action) {
                    MailAction.Reply -> book.api.send(checkNotNull(attempt), modern = true, answering = turn)
                    MailAction.Resume -> book.api.resume(checkNotNull(turn))
                    MailAction.Stop -> book.api.cancel(checkNotNull(turn))
                    MailAction.Dismiss -> { book.api.dismiss(checkNotNull(row.facts)); null }
                    MailAction.Discard -> return@launch
                }
                if (!row.connected(fleet)) throw LinkException(Failure.Offline)
                if (attempt != null && received != null) {
                    book.remember(received)
                    if (book.replies[row.key] === draft && draft?.value == review.body) book.replies.remove(row.key)
                }
                if (!closed && item === row) {
                    if (received == null) clear() else {
                        full = received
                        item = MailEntry(host, received.terminal, received)
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val warning = error.agentMessage(delivery = error.failure() != Failure.Remote)
                if (!closed && item === row) problem = warning else host.notice = warning
            } finally {
                book.changing -= row.key
                if (!closed) reload++
            }
        }
    }
}
