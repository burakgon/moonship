package com.bgnresearch.moonship.bridge

import java.util.UUID

internal val agentName = Regex("[a-z][a-z0-9_-]{0,47}")
private val keyName = Regex("[a-zA-Z0-9._-]{1,96}")

fun installedAgents(text: String): List<String> = text.lineSequence().mapNotNull { row ->
    val name = row.substringBefore('\t')
    name.takeIf { row.substringAfter('\t', "") == "available" && agentName.matches(name) }
}.distinct().take(1024).toList()

private fun validModel(value: String, size: Int) = !value.startsWith('-') &&
    value.toByteArray().size <= size && value.none { it.isWhitespace() || it.isISOControl() }

data class AgentModel(val id: String, val title: String, val standard: String, val efforts: List<String>) {
    fun selection(program: String, effort: String): String = when {
        effort !in efforts -> id
        program == "agy" -> "$id-$effort@$effort"
        else -> "$id@$effort"
    }
}

data class ModelCatalog(val models: List<AgentModel>, val signIn: Boolean = false) {
    companion object {
        fun parse(text: String): ModelCatalog {
            if (text.trim() == "sign-in") return ModelCatalog(emptyList(), signIn = true)
            val seen = HashSet<String>()
            val rows = text.lineSequence().take(1024).mapNotNull { row ->
                if (row.length > 800) return@mapNotNull null
                val parts = row.split('\t')
                if (parts.size != 4) return@mapNotNull null
                val (id, title, standard, levels) = parts
                val efforts = levels.split(',').filter { it.isNotEmpty() }.distinct()
                if (id.isEmpty() || !validModel(id, 160) || !title.safeLabel(160) ||
                    efforts.size > 10 || efforts.any { it.length > 16 || !agentName.matches(it) } ||
                    standard.isNotEmpty() && standard !in efforts || !seen.add(id)
                ) return@mapNotNull null
                AgentModel(id, title, standard, efforts)
            }.toList()
            return ModelCatalog(rows)
        }
    }
}

/** The exact destination and permissions are part of the idempotency key.
 * Never switch a clarification to a follow-up if the question was answered. */
data class AgentMessage(
    val parent: Int,
    val program: String,
    val body: String,
    val task: Boolean = false,
    val model: String = "",
    val target: Int? = null,
    val replyTo: String? = null,
    val tab: Boolean = false,
    val after: String? = null,
) {
    val valid get() = parent > 0 && body.isNotBlank() && body.toByteArray().let { it.size <= MAX_BYTES && it.decodeToString() == body } &&
        !body.contains('\u0000') && validModel(model, 192) &&
        agentName.matches(program) && (if (target == null) replyTo == null && after == null
        else target > 0 && !tab && model.isEmpty() && (replyTo == null || after == null) &&
            keyName.matches(replyTo ?: after.orEmpty()))

    fun attempt(previous: AgentAttempt?): AgentAttempt {
        verify(valid)
        return previous?.takeIf { it.message == this } ?: AgentAttempt(this, UUID.randomUUID().toString())
    }

    override fun toString() = "AgentMessage(parent=$parent, target=$target, task=$task)"

    companion object {
        const val MAX_BYTES = 16_384
    }
}

data class AgentAttempt(val message: AgentMessage, val key: String) {
    init { verify(message.valid && keyName.matches(key)) }
    override fun toString() = "AgentAttempt($message)"
}

fun Turn.sameReceipt(other: Turn) =
    id == other.id && terminal == other.terminal && number == other.number && depth == other.depth &&
        parent == other.parent && isUser == other.isUser && task == other.task && agent == other.agent &&
        model == other.model && folder == other.folder

val Turn.pending get() = state == Turn.State.Running || state == Turn.State.Queued || state == Turn.State.Stopping
val Turn.waiting get() = state == Turn.State.NeedsInput
val Turn.queued get() = state == Turn.State.Queued || state == Turn.State.Paused
val Turn.open get() = pending || waiting || state == Turn.State.Paused

/** The caller supplies a request function bound to one verified Keeper.
 * Reading a result is independent of collecting it for its opener. */
class Consultations(private val exchange: suspend (Request) -> Reply) {
    private suspend fun turns(request: Request): List<Turn> {
        val rows = (exchange(request) as? Reply.Turns)?.items ?: throw LinkException(Failure.Invalid)
        val ids = HashSet<String>()
        verify(rows.size <= 64 && rows.all {
            it.parent > 0 && it.terminal > 0 && it.number > 0 && it.depth in 1..4 &&
                keyName.matches(it.id) && ids.add(it.id) && agentName.matches(it.agent)
        })
        return rows
    }

    /** Old bridges close just the unsupported request's substream. Never
     * follow a failed mutation with a different command on an older Core. */
    suspend fun overview(): List<Turn>? = try {
        turns(Request.overview()).also { rows -> verify(rows.all { it.key.isEmpty() }) }
    } catch (error: LinkException) {
        if (error.failure == Failure.Ended || error.failure == Failure.Unsupported ||
            (error.failure == Failure.Remote && error.detail == "malformed request")
        ) null else throw error
    }

    suspend fun inbox(parent: Int): List<Turn> = turns(Request.inbox(parent)).also { rows ->
        verify(rows.all { it.parent == parent })
    }

    suspend fun detail(original: Turn): Turn {
        verify(keyName.matches(original.id))
        val full = turns(Request.turn(original.id)).singleOrNull() ?: throw LinkException(Failure.Invalid)
        verify(original.sameReceipt(full), Failure.Conflict)
        return full
    }

    suspend fun history(id: String, target: Int? = null): List<Turn> {
        verify(keyName.matches(id))
        val rows = turns(Request.history(id))
        val original = rows.firstOrNull { it.id == id } ?: throw LinkException(Failure.Invalid)
        verify(target == null || original.terminal == target, Failure.Conflict)
        var previous = 0
        for (turn in rows) {
            verify(turn.terminal == original.terminal && turn.number > previous &&
                turn.parent == original.parent && turn.agent == original.agent)
            previous = turn.number
        }
        return rows
    }

    suspend fun models(program: String): ModelCatalog {
        verify(agentName.matches(program))
        val body = (exchange(Request.models(program)) as? Reply.Text)?.text ?: throw LinkException(Failure.Invalid)
        return ModelCatalog.parse(body)
    }

    /** Exactly one delivery attempt. The caller keeps [attempt] across a
     * lost receipt and can reuse it only on an explicit user retry. */
    suspend fun send(attempt: AgentAttempt, modern: Boolean, answering: Turn? = null): Turn {
        val m = attempt.message
        verify(modern || !m.tab && m.after == null, Failure.Unsupported)
        if (answering != null) verify(answering.parent == m.parent && answering.terminal == m.target &&
            answering.agent == m.program && if (answering.waiting) {
                answering.id == m.replyTo && answering.task == m.task
            } else {
                answering.id == m.after
            }, Failure.Conflict)
        val command = when {
            m.after != null -> Request.followUp(m.parent, m.after, m.task, m.body, attempt.key)
            m.replyTo != null -> Request.reply(m.parent, m.replyTo, m.body, attempt.key, human = modern)
            else -> Request.ask(m.parent, m.program, m.model, m.task, m.body, attempt.key, tab = m.tab)
        }
        val turn = turns(command).singleOrNull() ?: throw LinkException(Failure.Invalid)
        verify(turn.key == attempt.key && turn.parent == m.parent && turn.question == m.body &&
            turn.task == m.task && turn.agent == m.program && (m.target == null || turn.terminal == m.target))
        if (m.target != null) verify(turn.id != (m.replyTo ?: m.after) && (!modern || turn.isUser))
        if (answering != null) verify(turn.number > answering.number && turn.depth == answering.depth &&
            turn.agent == answering.agent && turn.model == answering.model && turn.folder == answering.folder)
        return turn
    }

    /** Start in the visible terminal as the user. The Core returns only
     * the opened terminal number for this explicit shortcut. */
    suspend fun start(attempt: AgentAttempt, modern: Boolean): Int {
        val m = attempt.message
        verify(m.target == null && (modern || !m.tab))
        val request = Request.ask(m.parent, m.program, m.model, m.task, m.body, attempt.key, tab = m.tab, start = true)
        return (exchange(request) as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
    }

    private suspend fun update(request: Request, original: Turn): Turn {
        val received = turns(request).singleOrNull() ?: throw LinkException(Failure.Invalid)
        verify(received.sameReceipt(original))
        return received
    }

    suspend fun cancel(turn: Turn): Turn {
        verify(turn.open && turn.state != Turn.State.Stopping, Failure.Conflict)
        val stopped = update(Request.cancel(turn.parent, turn.id, turn.queued), turn)
        verify(stopped.state == Turn.State.Cancelled || stopped.state == Turn.State.Stopping)
        if (turn.queued) verify(!stopped.ran && stopped.state == Turn.State.Cancelled)
        return stopped
    }

    suspend fun resume(turn: Turn): Turn {
        verify(turn.state == Turn.State.Paused, Failure.Conflict)
        return update(Request.resume(turn.parent, turn.id), turn)
    }

    suspend fun collect(turn: Turn) {
        verify(!turn.open && turn.unread, Failure.Conflict)
        verify(turns(Request.collected(turn.id)).isEmpty())
    }

    suspend fun dismiss(facts: Facts) {
        verify(facts.openAsyncQuestions > 0 && facts.questionRevision != 0L, Failure.Conflict)
        verify(exchange(Request.dismissQuestions(facts.id, facts.questionRevision)) == Reply.Done)
    }
}
