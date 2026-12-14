package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.MessageRole
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.SavedChat
import com.bgnresearch.moonship.bridge.SetupAction
import com.bgnresearch.moonship.bridge.SetupStatus
import com.bgnresearch.moonship.bridge.Transcript
import com.bgnresearch.moonship.bridge.UsageReport
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.drop

internal interface PrivatePanel {
    fun hide()
}

internal enum class LibrarySection { Chats, Usage, Setup }

/** These views hold requested private data only while visible. Neither
 * opening a computer nor restoring an Activity requests its local history. */
internal class AgentLibrary(val host: Computer, val section: LibrarySection) : TaskPanel(), PrivatePanel {
    private val account = host.accountKey
    private var revision = 0L
    private var reader: Job? = null
    private var readingVersion = 0L
    private var committed = false
    private var source: SSH? = null
    private var link by mutableLongStateOf(host.connectionId)
    val available get() = host.canUseSSH && account == host.accountKey && host.interactive
    val current get() = available && link == host.connectionId

    var program by mutableStateOf(AgentProgram.Codex)
        private set
    var statuses by mutableStateOf<List<SetupStatus>?>(null)
        private set
    var configuring by mutableStateOf<SetupStatus?>(null)
        private set
    var action by mutableStateOf(SetupAction.Setup)
        private set
    var plan by mutableStateOf<AgentSetup.Plan?>(null)
        private set
    var confirming by mutableStateOf(false)
    var changed by mutableStateOf<String?>(null)
        private set
    var uncertain by mutableStateOf(false)
        private set

    var report by mutableStateOf<UsageReport?>(null)
        private set
    var chats by mutableStateOf<List<SavedChat>?>(null)
        private set
    var opened by mutableStateOf<SavedChat?>(null)
        private set
    var transcript by mutableStateOf<Transcript?>(null)
        private set
    var searching by mutableStateOf(false)
    var jump by mutableStateOf<String?>(null)
    var following by mutableStateOf(false)
        private set
    var reading by mutableStateOf(false)
        private set
    var review by mutableStateOf<Transcript?>(null)
        private set

    init {
        scope.launch {
            snapshotFlow { host.connectionId to available }.drop(1).collect { (id, online) ->
                if (!online || id != link) hide()
            }
        }
    }

    override fun hide() {
        ++revision
        if (committed) uncertain = true
        cancelTask()
        closeDetails()
        chats = null
        report = null
        statuses = null
        source = null
    }

    override fun close() {
        hide()
        super.close()
    }

    fun choose(value: AgentProgram) {
        if (busy || value == program) return
        hide()
        program = value
    }

    private fun closeDetails() {
        stop()
        opened = null
        transcript = null
        review = null
        searching = false
        jump = null
        configuring = null
        action = SetupAction.Setup
        plan = null
        confirming = false
        changed = null
        problem = null
    }

    fun back(fleet: Fleet) {
        when {
            review != null -> review = null
            searching -> searching = false
            confirming -> confirming = false
            busy && committed -> return
            opened != null || configuring != null -> {
                val reload = changed != null
                cancelTask()
                closeDetails()
                if (reload) load()
            }
            else -> fleet.back()
        }
    }

    private fun valid(stamp: Long) = stamp == revision && current
    private fun check(stamp: Long) {
        if (!valid(stamp)) throw LinkException(Failure.Offline)
    }

    private suspend fun connection(stamp: Long): SSH {
        check(stamp)
        val ssh = host.service()
        check(stamp)
        if (source?.let { it !== ssh } == true || !ssh.active) throw LinkException(Failure.Offline)
        return ssh
    }

    fun load() {
        if (!available || busy) return
        hide()
        link = host.connectionId
        val stamp = revision
        val provider = program
        run(onError = {
            if (valid(stamp)) problem = when (section) {
                LibrarySection.Chats -> R.string.saved_failed
                LibrarySection.Usage -> R.string.usage_failed
                LibrarySection.Setup -> R.string.setup_failed
            }
        }) {
            val ssh = connection(stamp)
            source = ssh
            when (section) {
                LibrarySection.Chats -> chats = SavedChat.recent(ssh, provider).also { check(stamp) }
                LibrarySection.Usage -> report = UsageReport.read(ssh, provider).also { check(stamp) }
                LibrarySection.Setup -> statuses = AgentSetup(ssh).status().also { check(stamp) }
            }
            uncertain = false
        }
    }

    fun inspect(status: SetupStatus, option: SetupAction = SetupAction.Setup) {
        if (!current || busy || statuses?.contains(status) != true) return
        configuring = status
        action = option
        changed = null
        plan = null
        confirming = false
        val stamp = revision
        run(onError = { if (valid(stamp)) problem = R.string.setup_failed }) {
            val ssh = connection(stamp)
            val result = AgentSetup(ssh).preview(status.program, option)
            check(stamp)
            if (configuring == status && action == option) plan = result
        }
    }

    fun apply(reviewed: AgentSetup.Plan) {
        if (!current || busy || !confirming || plan !== reviewed || !reviewed.modifies) return
        confirming = false
        plan = null
        val stamp = revision
        run(onError = {
            if (valid(stamp)) problem = when {
                uncertain -> R.string.setup_uncertain
                it.failure() == Failure.Conflict -> R.string.setup_changed
                else -> it.failure().message()
            }
        }) {
            val ssh = connection(stamp)
            try {
                val result = reviewed.apply(
                    active = { valid(stamp) && ssh.active && ssh === source && configuring?.program == reviewed.program },
                    dispatched = { committed = true },
                )
                check(stamp)
                changed = result
                uncertain = false
            } catch (error: Exception) {
                if (committed) uncertain = true
                throw error
            } finally { committed = false }
        }
    }

    fun stop() {
        ++readingVersion
        reader?.cancel()
        reader = null
        reading = false
        following = false
    }

    fun read(item: SavedChat, follow: Boolean = false) {
        if (!current || busy || chats?.contains(item) != true) return
        if (opened !== item) closeDetails() else stop()
        opened = item
        reading = true
        following = follow
        problem = null
        review = null
        val stamp = revision
        val token = readingVersion
        fun active() = token == readingVersion && valid(stamp) && opened === item
        reader = scope.launch {
            try {
                val ssh = connection(stamp)
                item.read(ssh, follow) { value ->
                    if (active()) {
                        transcript = value
                        reading = false
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (active()) {
                    transcript = null
                    problem = R.string.saved_failed
                }
            } finally {
                if (active()) {
                    reading = false
                    following = false
                }
            }
        }
    }

    fun review() {
        if (problem != null || busy || !current || !host.profile.isBridge || reading || transcript == null) return
        stop()
        review = transcript
    }

    fun resume(fleet: Fleet, snapshot: Transcript) {
        if (busy || !current || review !== snapshot || snapshot !== transcript || !host.profile.isBridge) return
        val item = opened ?: return
        review = null
        val stamp = revision
        fun allowed() = valid(stamp) && opened === item && transcript === snapshot &&
            fleet.panel === this && fleet.selected === host && !fleet.locked
        run(onError = {
            if (valid(stamp)) problem = if (uncertain) R.string.saved_uncertain else R.string.saved_verify_failed
        }) {
            val ssh = connection(stamp)
            val request = item.resume(ssh, snapshot)
            currentCoroutineContext().ensureActive()
            if (!allowed() || !ssh.active) throw LinkException(Failure.Offline)
            committed = true
            try {
                val result = host.request(request) as? Reply.Opened ?: throw LinkException(Failure.Incompatible)
                committed = false
                if (allowed()) {
                    fleet.show(host)
                    host.selectOpened(result.id)
                }
            } catch (error: Exception) {
                uncertain = true
                throw error
            } finally { committed = false }
        }
    }
}

internal fun Transcript.entries(): List<ConversationItem> {
    val rows = mutableListOf<ConversationItem>()
    var question = ""
    val answer = StringBuilder()
    fun finish() {
        if (question.isEmpty() && answer.isEmpty()) return
        rows.add(ConversationItem("${rows.size}", question, answer.toString()))
        question = ""
        answer.clear()
    }
    for (message in messages) {
        if (message.role == MessageRole.User) {
            finish()
            question = message.text
        } else {
            if (answer.isNotEmpty()) answer.append("\n\n")
            answer.append(message.text)
        }
    }
    finish()
    return rows
}
