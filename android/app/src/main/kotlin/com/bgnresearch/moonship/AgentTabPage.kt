package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentTab
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** This opens the program itself, separately from Ask / Task. No text or
 * existing draft may be interpreted as a prompt for the new terminal. */
internal class AgentTabPage(private val source: Session) : TaskPanel(), PrivatePanel {
    private val target = Target(source)
    private val host get() = source.host
    val profile = host.profile
    private val account = host.accountKey
    val folder = source.facts.folder
    val id = source.id
    private val live get() = target.selected && profile.sameTarget(host.profile) &&
        host.accountKey == account && profile.isBridge && source.facts.folder == folder &&
        folder.isNotBlank() && source.facts.exitStatus == null

    private var stale by mutableStateOf(!live)
    val current get() = !stale && live
    val installed get() = AgentProgram.entries.filter { it.command in host.programs }
    var tab by mutableStateOf(installed.firstOrNull()?.let { AgentTab(id, folder, it) })
        private set
    private var customBrowser by mutableStateOf(false)
    private var customReview by mutableStateOf(false)
    val browser get() = tab?.browser ?: customBrowser
    val gitReview get() = tab?.gitReview ?: customReview
    val command get() = buildString {
        append("moonship mcp")
        if (browser) append(" --browser")
        if (gitReview) append(" --review")
    }
    var review by mutableStateOf<AgentTab?>(null)
        private set
    var sent by mutableStateOf(false)
        private set

    val editable get() = current && !busy && !sent && review == null

    init {
        scope.launch {
            snapshotFlow { live }.first { !it }
            stale = true
            hide()
        }
        if (tab == null) refresh()
    }

    fun refresh() {
        if (!editable) return
        tab = null
        customBrowser = false
        customReview = false
        run {
            host.readPrograms()
            if (current) tab = installed.firstOrNull()?.let { AgentTab(id, folder, it) }
        }
    }

    fun select(program: AgentProgram?) {
        if (!editable || program == tab?.program || (program != null && program !in installed)) return
        customBrowser = false
        customReview = false
        tab = program?.let { AgentTab(id, folder, it) }
        problem = null
    }

    fun grants(browser: Boolean, questions: Boolean, gitReview: Boolean) {
        if (!editable) return
        val next = tab?.copy(browser = browser, questions = questions, gitReview = gitReview)
        if (next == null) {
            customBrowser = browser
            customReview = gitReview
        } else if (next.valid) {
            tab = next
            problem = null
        }
    }

    fun prepare() {
        if (editable) review = tab?.takeIf { it.valid && it.program in installed }
    }

    fun cancel() { review = null }

    override fun hide() {
        cancel()
        customBrowser = false
        customReview = false
        tab = tab?.copy(browser = false, questions = false, gitReview = false)
        if (sent && busy) {
            problem = R.string.agent_tab_uncertain
            cancelTask()
        }
    }

    /** Never use Computer.perform here. Its automatic selection could
     * outlive the reviewed session or pull the user back after Back. */
    fun confirm(fleet: Fleet, snapshot: AgentTab) {
        if (review !== snapshot || tab !== snapshot || busy || sent) return
        cancel()
        fun active() = current && fleet.panel === this && !fleet.locked &&
            fleet.lookup(host.id) === host && tab === snapshot
        if (!active() || !snapshot.valid || snapshot.program !in installed) {
            problem = R.string.target_changed
            return
        }
        val attempt = snapshot.attempt()
        val existing = host.sessions.keys.toSet()
        sent = true
        run(onError = { error ->
            problem = when ((error as? LinkException)?.failure) {
                Failure.Unsupported -> {
                    // The computer explicitly rejected the frame. A user can
                    // change the grants and review a new request themselves.
                    if (snapshot.gitReview && active()) sent = false
                    if (snapshot.gitReview) R.string.agent_tab_git_upgrade else R.string.agent_tab_upgrade
                }
                Failure.Ended -> if (snapshot.gitReview) R.string.agent_tab_git_upgrade else R.string.agent_tab_upgrade
                Failure.Remote -> R.string.agent_tab_declined
                else -> R.string.agent_tab_uncertain
            }
        }) {
            val opened = attempt.open(host::request)
            if (!active() || opened in existing) throw LinkException(Failure.Conflict)
            // A reply can beat the sidebar update. Do not carry a pending
            // focus request over to another link or a recycled terminal ID.
            val destination = withTimeoutOrNull(6000) {
                snapshotFlow {
                    host.sessions[opened]?.takeIf { opened in host.facts }
                }.first { it != null }
            }
            if (destination == null || !active() || host.sessions[opened] !== destination ||
                destination.closing || destination.facts.exitStatus != null
            ) throw LinkException(Failure.Conflict)
            fleet.show(host, opened)
        }
    }

    fun showList(fleet: Fleet) {
        if (fleet.panel !== this || fleet.lookup(host.id) !== host) return
        fleet.back()
        fleet.open(Panel.Terminals(host))
    }
}
