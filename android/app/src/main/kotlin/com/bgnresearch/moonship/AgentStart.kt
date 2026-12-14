package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

internal enum class AgentStart { Chat, Tab }

internal fun Session.usableForAgent() = !raw && !ended && !closing && facts.exitStatus == null &&
    facts.folder.startsWith('/') && host.sessions[id] === this

internal class AgentFolder(val session: Session) {
    val target = Target(session)
    val folder = session.facts.folder
    val valid get() = target.valid && session.usableForAgent() && session.facts.folder == folder
    val selected get() = valid && target.selected
}

internal class FirstTerminalChoice(val intent: AgentStart, val link: Long, val previous: Session?)

/** Asking to write a message never starts a provider. With no open terminal,
 * the user can explicitly create an empty one. Only the replied-to terminal
 * on the same verified connection can become the new agent's source. */
internal class AgentCenter(val host: Computer) : TaskPanel(), PrivatePanel {
    private val initial = host.profile
    private val account = host.accountKey
    private val link = host.connectionId
    private val sessions get() = host.sidebar.ordered.mapNotNull(host.sessions::get)
    val folders get() = sessions.filter { it.usableForAgent() }.map(::AgentFolder)
    var folder by mutableStateOf(host.selectedSession?.takeIf { it.usableForAgent() }?.let(::AgentFolder))
        private set
    var choice by mutableStateOf<FirstTerminalChoice?>(null)
        private set
    var selecting by mutableStateOf(false)
    var uncertain by mutableStateOf(false)
        private set
    val current get() = host.profile.isBridge && initial.sameTarget(host.profile) &&
        account == host.accountKey && host.interactive && link == host.connectionId
    val canChoose get() = current && !busy && !uncertain && choice == null &&
        (folder?.selected ?: sessions.none { !it.ended && !it.closing && it.facts.exitStatus == null })
    val waitingForFolder get() = current && folder == null && !canChoose && !busy && !uncertain && choice == null

    init {
        // Layout can arrive a few frames before the selected terminal's cwd.
        val first = host.selectedSession
        if (folder == null && first != null && first.facts.folder.isEmpty()) scope.launch {
            snapshotFlow { !current || first !== host.selectedSession || first.usableForAgent() }.first { it }
            if (current && first === host.selectedSession && first.usableForAgent() && folder == null && !uncertain)
                folder = AgentFolder(first)
        }
    }

    private fun active(fleet: Fleet) = current && fleet.panel === this && !fleet.locked &&
        fleet.lookup(host.id) === host && fleet.selected === host

    fun choose(fleet: Fleet, value: AgentFolder) {
        selecting = false
        if (!active(fleet) || busy || value.session.host !== host || !value.valid) {
            problem = R.string.agent_context_stale
            return
        }
        if (!value.selected) host.select(value.session.id)
        folder = value
        problem = null
    }

    fun start(fleet: Fleet, intent: AgentStart, source: AgentFolder?) {
        if (!active(fleet) || !canChoose || source !== folder) {
            problem = R.string.agent_context_stale
            return
        }
        if (source == null) {
            choice = FirstTerminalChoice(intent, link, host.selectedSession)
        } else show(fleet, source, intent)
    }

    private fun show(fleet: Fleet, source: AgentFolder, intent: AgentStart) {
        if (!active(fleet) || !source.selected || source !== folder) {
            problem = R.string.agent_context_stale
            return
        }
        val origin = source.session
        when (intent) {
            AgentStart.Chat -> {
                fleet.back()
                fleet.open(AgentPage(host, origin, forceNew = true, launch = source))
            }
            AgentStart.Tab -> fleet.open(AgentTabPage(origin))
        }
    }

    fun cancel() { choice = null }

    fun open(fleet: Fleet, request: FirstTerminalChoice) {
        if (request !== choice || busy || uncertain) return
        choice = null
        if (!active(fleet) || !canChoose || folder != null || request.link != host.connectionId ||
            request.previous !== host.selectedSession
        ) {
            problem = R.string.agent_context_stale
            return
        }
        val prior = host.sessions.keys.toSet()
        uncertain = true
        run(onError = { problem = R.string.agent_context_uncertain }) {
            val response = host.request(Request.open()) as? Reply.Opened ?: throw LinkException(Failure.Invalid)
            if (!active(fleet) || response.id in prior) throw LinkException(Failure.Conflict)
            val opened = withTimeoutOrNull(6_000) {
                snapshotFlow { host.sessions[response.id]?.takeIf { it.usableForAgent() } }.first { it != null }
            } ?: throw LinkException(Failure.Timeout)
            if (!active(fleet) || host.sessions[response.id] !== opened ||
                (host.selectedSession !== request.previous && host.selectedSession !== opened)
            ) throw LinkException(Failure.Conflict)
            val source = AgentFolder(opened)
            if (!source.selected) host.select(opened.id)
            if (!source.selected) throw LinkException(Failure.Conflict)
            uncertain = false
            folder = source
            show(fleet, source, request.intent)
        }
    }

    override fun hide() {
        cancel()
        selecting = false
        if (uncertain) {
            problem = R.string.agent_context_uncertain
            cancelTask()
        }
    }
}

internal fun Fleet.openAgents(host: Computer) {
    if (locked || lookup(host.id) !== host || !host.profile.isBridge) return
    if (selected !== host) show(host)
    val origin = host.selectedSession?.takeIf { host.interactive && it.usableForAgent() }
    if (origin != null) open(AgentPage(host, origin, forceNew = true, launch = AgentFolder(origin)))
    else open(AgentCenter(host))
}
