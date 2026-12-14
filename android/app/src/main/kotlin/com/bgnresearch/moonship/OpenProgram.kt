package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Commands are user-authored. Never render a folder, label or suggested
 * program as part of the shell command. The folder has its own wire field. */
internal data class ProgramLaunch(
    val command: String, val folder: String, val helper: Boolean, val installed: Boolean,
) {
    val folderValid get() = folder.isEmpty() || (folder.startsWith('/') && folder.none(Char::isISOControl) &&
        folder.toByteArray().size <= 4096 && folder.toByteArray().decodeToString() == folder)
    val commandValid get() = (command.isEmpty() || command.isNotBlank()) &&
        command.none { it.isISOControl() && it != '\t' && it != '\n' } &&
        command.toByteArray().size <= 65_536 && command.toByteArray().decodeToString() == command
    val valid get() = folderValid && commandValid
    val arguments get() = when {
        command.isEmpty() -> emptyList()
        helper && installed -> listOf(command)
        else -> listOf("/bin/sh", "-lc", command)
    }

    fun request(parent: Int): Request {
        if (!valid) throw LinkException(Failure.Invalid)
        return if (helper) Request.helper(parent, arguments, folder) else Request.open(arguments, folder)
    }

    override fun toString() = "ProgramLaunch(helper=$helper)"
}

internal class OpenProgram(source: Session) : TaskPanel(), PrivatePanel {
    val target = Target(source)
    val host = source.host
    private val origin = host.profile
    private val cwd = source.facts.folder
    private var stale by mutableStateOf(false)
    private val live get() = target.selected && !target.session.ended && target.session.facts.exitStatus == null &&
        host.profile.isBridge && origin.sameTarget(host.profile) && target.session.facts.folder == cwd
    val current get() = !stale && live
    val editable get() = current && !busy && !sent && review == null
    var command by mutableStateOf("")
        private set
    var folder by mutableStateOf(cwd)
        private set
    var helper by mutableStateOf(false)
        private set
    var review by mutableStateOf<ProgramLaunch?>(null)
        private set
    var sent by mutableStateOf(false)
        private set
    val plan get() = ProgramLaunch(command, folder, helper, command in host.programs)

    init {
        scope.launch {
            snapshotFlow { live }.first { !it }
            stale = true
            hide()
        }
    }

    fun change(command: String = this.command, folder: String = this.folder, helper: Boolean = this.helper) {
        if (!editable) return
        this.command = command
        this.folder = folder
        this.helper = helper
        problem = null
    }

    fun prepare() {
        if (editable) review = plan.takeIf { it.valid }
    }

    fun cancel() { review = null }

    override fun hide() {
        cancel()
        if (sent && busy) {
            cancelTask()
            problem = R.string.program_uncertain
        }
    }

    override fun close() {
        cancel()
        command = ""
        super.close()
    }

    /** Open and Helper have no idempotency key. Losing the receipt means
     * the user must inspect Sessions. Never reconnect and resubmit. */
    fun confirm(fleet: Fleet, approved: ProgramLaunch) {
        if (review !== approved || busy || sent) return
        cancel()
        fun active() = current && !fleet.locked && fleet.panel === this && fleet.lookup(host.id) === host &&
            approved == plan
        if (!active() || !approved.valid) {
            problem = R.string.target_changed
            return
        }
        val request = approved.request(target.id)
        val existing = host.sessions.keys.toSet()
        sent = true
        run(onError = {
            problem = if (it.failure() == Failure.Remote) R.string.program_declined else R.string.program_uncertain
        }) {
            val id = (host.request(request) as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
            if (id in existing || !active()) throw LinkException(Failure.Conflict)
            val destination = withTimeoutOrNull(6_000) {
                snapshotFlow {
                    host.sessions[id]?.takeIf { id in host.facts &&
                        (!approved.helper || host.sidebar.parents[id] == target.id) }
                }.first { it != null }
            }
            if (destination == null || !active() || destination.closing || host.sessions[id] !== destination)
                throw LinkException(Failure.Conflict)
            fleet.show(host, id)
        }
    }
}
