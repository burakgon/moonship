package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.BotProfile
import com.bgnresearch.moonship.bridge.BotSchedule
import com.bgnresearch.moonship.bridge.BotStatus
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GitHubTask
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.SavedBot
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.WorkspaceStage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private data class BotDraftKey(
    val account: String, val keeper: String?, val workspace: String, val bot: String, val agent: String,
) {
    override fun toString() = "BotDraftKey"
}

private class BotDraft(val recipient: SavedBot, val text: String)

/** One computer's saved workspaces. The live Sidebar owns order, split membership
 * and focus. A directory response can never create or replace a Session. */
internal class WorkspaceLibrary(private val host: Computer) {
    private var snapshot by mutableStateOf<ProjectListing?>(null)
    private var generation = 0
    var legacy by mutableStateOf(false)
        private set
    var failure by mutableStateOf<Int?>(null)
        private set
    var detail by mutableStateOf<String?>(null)
        private set
    var changing by mutableStateOf(false)
        private set
    private var refreshPending = false
    val available get() = host.interactive && snapshot != null && !changing
    private val inspectors = mutableMapOf<String, WorkspaceInspector>()
    private val drafts = mutableStateMapOf<BotDraftKey, BotDraft>()
    fun inspector(folder: String) = inspectors.getOrPut(folder) { WorkspaceInspector(folder) }
    var showProjects by mutableStateOf(true)
    val folded = mutableStateSetOf<String>()
    val foldedProjects = mutableStateSetOf<String>()
    var showContext by mutableStateOf<Boolean?>(null)

    // Drafts stay in memory across page changes and reconnects to the
    // same account. Replacing the bot or its agent starts an empty field.
    private fun draftKey(bot: SavedBot) =
        BotDraftKey(host.accountKey, host.profile.keeper, bot.workspace, bot.id, bot.profile.agent)

    fun draft(bot: SavedBot) = drafts[draftKey(bot)]?.text.orEmpty()
    fun needsReview(bot: SavedBot) = drafts[draftKey(bot)]?.let { it.recipient != bot } == true

    fun changeDraft(bot: SavedBot, value: String) {
        val key = draftKey(bot)
        // A second client can edit the bot or answer a question while the
        // keyboard is open. Further typing must not approve that change.
        if (value.isEmpty()) drafts.remove(key) else drafts[key] = BotDraft(drafts[key]?.recipient ?: bot, value)
    }

    fun reviewDraft(bot: SavedBot) {
        if (bot !in listing.bots) return
        val key = draftKey(bot)
        val draft = drafts[key] ?: return
        drafts[key] = BotDraft(bot, draft.text)
    }

    fun clearDrafts() = drafts.clear()

    private fun install(next: ProjectListing?) {
        snapshot = next
        if (next != null && drafts.isNotEmpty()) {
            val current = next.bots.mapTo(mutableSetOf(), ::draftKey)
            drafts.keys.retainAll(current)
        }
    }

    fun reset() {
        generation++
        snapshot = null
        legacy = false
        failure = null
        detail = null
        changing = false
        refreshPending = false
        inspectors.clear()
        folded.clear()
        foldedProjects.clear()
    }

    suspend fun refresh(explicit: Boolean = false) {
        if (legacy && !explicit || !host.interactive) return
        if (changing) {
            refreshPending = true
            return
        }
        val bridge = host.bridge ?: return
        val serial = ++generation
        try {
            val next = ProjectDirectory(host::request).list()
            if (serial != generation || host.bridge !== bridge) return
            legacy = next == null
            install(next)
            failure = null
            detail = null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (serial == generation && host.bridge === bridge) failure = error.projectMessage()
        }
    }

    // Focus, activity and inbox updates don't change the visible tab membership.
    private val layout by derivedStateOf(structuralEqualityPolicy()) {
        host.sidebar.let { it.ordered to it.parents }
    }

    // Older computers report only the current folder. Remember the first
    // one per Session and keep helpers with their opener even after a cd.
    val listing by derivedStateOf {
        val saved = snapshot
        val members = mutableMapOf<String, MutableList<Int>>()
        val pending = linkedMapOf<String, MutableList<Int>>()
        val folders = mutableMapOf<Int, String>()
        val (ordered, parents) = layout
        for (id in ordered) {
            val workspace = saved?.workspace(id)
            if (workspace != null) {
                members.getOrPut(workspace.id) { mutableListOf() }.add(id)
            } else {
                val folder = folders[parents[id]] ?: host.sessions[id]?.firstFolder.orEmpty()
                folders[id] = folder
                pending.getOrPut(folder) { mutableListOf() }.add(id)
            }
        }
        val rows = saved?.workspaces.orEmpty().map {
            val terminals = members[it.id].orEmpty()
            if (terminals == it.terminals) it else it.copy(terminals = terminals)
        }
        if (saved != null && pending.isEmpty() && saved.workspaces == rows) return@derivedStateOf saved
        ProjectListing(rows + pending.map { (folder, ids) ->
            val label = folder.substringAfterLast('/').ifBlank { folder.ifBlank { host.profile.name } }
            WorkspaceInfo("", label, folder, label, folder, "", WorkspaceStage.Doing, ids, "")
        }, saved?.bots.orEmpty(), saved?.agents.orEmpty())
    }
    val active get() = host.selected?.let(listing::workspace)
    val tabs get() = if (host.profile.isBridge) active?.terminals ?: listOfNotNull(host.selected) else host.sidebar.ordered
    val documents by derivedStateOf {
        val workspace = active
        workspace?.terminals.orEmpty().flatMap { id -> host.sessions[id]?.documents.orEmpty() }
            .filter { it.root == workspace?.folder }
    }
    val botWaiting get() = listing.bots.any { it.status == BotStatus.Waiting }

    fun search(query: String?): List<WorkspaceInfo> {
        val value = query?.trim().orEmpty()
        val all = listing.workspaces
        if (value.isEmpty()) return all
        return all.filter { row -> row.matches(value) || row.terminals.any { matchesSession(it, value) } }
    }

    fun matchingTabs(row: WorkspaceInfo, query: String) =
        if (query.isEmpty() || row.matches(query)) row.terminals else row.terminals.filter { matchesSession(it, query) }

    private fun WorkspaceInfo.matches(value: String) = project.contains(value, true) || name.contains(value, true) ||
        folder.contains(value, true) || branch.contains(value, true) || issue.contains(value, true)

    private fun matchesSession(id: Int, value: String): Boolean {
        val session = host.sessions[id] ?: return false
        val facts = session.facts
        val turn = session.latestTurn
        return session.tabTitle.contains(value, true) || facts.label.contains(value, true) ||
            facts.app.contains(value, true) || facts.folder.contains(value, true) ||
            facts.message.contains(value, true) || turn?.let {
                it.agent.contains(value, true) || it.question.contains(value, true) || it.answer.contains(value, true)
            } == true
    }

    /** Keep the single delivery attempt alive when leaving its page. A reply
     * may update this computer, but only the initiating view may take focus. */
    private fun <T> submit(
        fleet: Fleet, request: suspend ProjectDirectory.() -> T, opensTerminal: Boolean = false, completed: (T) -> Unit,
    ) {
        val bridge = host.bridge ?: return
        if (!available || fleet.locked || fleet.selected !== host) return
        val owner = fleet.panel
        val selected = host.selectedSession
        val opening = if (opensTerminal) host.beginOpening() ?: return else null
        generation++
        changing = true
        failure = null
        detail = null
        host.scope.launch {
            try {
                val result = ProjectDirectory(host::request).request()
                if (host.bridge !== bridge || !host.interactive) return@launch
                if (result is ProjectListing) install(result)
                if (opening?.current != false && fleet.panel === owner && fleet.selected === host && !fleet.locked &&
                    (selected === host.selectedSession || selected == null && result == host.selected)
                ) completed(result)
                else if (result is Int) host.notice = R.string.project_opened
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val message = if ((error as? LinkException)?.failure == Failure.Remote) error.detail else null
                if (host.bridge === bridge) {
                    detail = message?.take(512)?.let(::visibleText)
                    failure = R.string.projects_check
                }
                // The phone canvas and the collapsed sidebar have no inline error row.
                if (owner == null || host.bridge !== bridge || fleet.panel !== owner) host.notice = R.string.projects_check
            } finally {
                opening?.finish()
                if (host.bridge === bridge) {
                    changing = false
                    if (refreshPending) {
                        refreshPending = false
                        refresh()
                    }
                }
            }
        }
    }

    fun add(fleet: Fleet, path: String) = submit(fleet, { add(path) }) { fleet.back() }

    fun saveBot(fleet: Fleet, workspace: WorkspaceInfo, profile: BotProfile, previous: SavedBot?) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces || profile.agent !in listing.agents) return
        if (previous != null && (previous !in listing.bots || previous.workspace != workspace.id || !previous.editable)) return
        submit(fleet, {
            if (previous == null) addBot(workspace.id, profile) else editBot(previous, profile)
        }) { fleet.back() }
    }

    fun runBot(fleet: Fleet, bot: SavedBot, sent: (Int) -> Unit) {
        val key = draftKey(bot)
        val draft = drafts[key]
        val message = draft?.text.orEmpty()
        val recipient = draft?.recipient ?: bot
        if (recipient != bot || bot !in listing.bots || !bot.accepts(message)) return
        val bridge = host.bridge
        submit(fleet, {
            val terminal = runBot(recipient, message)
            // A receipt can arrive after the user has opened another bot.
            if (host.bridge === bridge && drafts[key] === draft) drafts.remove(key)
            terminal
        }) {
            refreshPending = true
            sent(it)
        }
    }

    fun schedule(fleet: Fleet, bot: SavedBot, interval: BotSchedule) {
        if (bot !in listing.bots || bot.schedule == interval) return
        submit(fleet, { schedule(bot, interval) }) {}
    }

    fun removeBot(fleet: Fleet, bot: SavedBot) {
        if (bot !in listing.bots || !bot.editable) return
        submit(fleet, { removeBot(bot) }) { fleet.back() }
    }

    fun stopBot(fleet: Fleet, bot: SavedBot) {
        if (bot !in listing.bots || !bot.canStop) return
        submit(fleet, { stopBot(bot) }) {}
    }

    fun move(fleet: Fleet, workspace: WorkspaceInfo, stage: WorkspaceStage, moved: () -> Unit) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces || workspace.stage == stage) return
        submit(fleet, { move(workspace.id, stage) }) { moved() }
    }

    fun forget(fleet: Fleet, workspace: WorkspaceInfo) {
        if (workspace.id.isEmpty() || workspace.terminals.isNotEmpty() || workspace !in listing.workspaces) return
        submit(fleet, { forget(workspace.id) }) { inspectors.remove(workspace.folder) }
    }

    fun link(fleet: Fleet, workspace: WorkspaceInfo, task: GitHubTask?) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces) return
        submit(fleet, { link(workspace.id, task) }) {}
    }

    fun changeIssue(fleet: Fleet, workspace: WorkspaceInfo, task: GitHubTask, refresh: () -> Unit) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces || task.kind != GitHubTask.Kind.Issue) return
        submit(fleet, { changeConfirmedIssue(workspace.id, task) }) { refresh() }
    }

    fun open(fleet: Fleet, workspace: WorkspaceInfo) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces) return
        submit(fleet, {
            val id = open(workspace.id)
            // Layout and the opening receipt can arrive in either order.
            withTimeoutOrNull(5_000) {
                snapshotFlow { host.sessions[id] }.first { it != null }
            } ?: throw LinkException(Failure.Timeout)
            id
        }, opensTerminal = true) { id ->
            fleet.show(host, id)
        }
    }

    /** New tabs inherit the workspace, even if an interactive shell moved.
     * File, Git and explicit "open here" actions keep using their own anchors. */
    fun newTerminal(fleet: Fleet, source: Session? = host.selectedSession) {
        if (fleet.selected !== host || fleet.locked || !host.interactive) return
        if (source != null && host.sessions[source.id] !== source) return
        val workspace = source?.let { listing.workspace(it.id) }
        when {
            changing -> host.notice = R.string.project_busy
            workspace != null && workspace.id.isNotEmpty() -> open(fleet, workspace)
            else -> host.newTerminal(source?.workspaceFolder.orEmpty())
        }
    }

    fun split(fleet: Fleet, target: Target, side: Side) {
        val bridge = host.bridge ?: return
        fun current() = fleet.panel == null && fleet.selected === host && !fleet.locked &&
            target.selected && target.host === host && host.bridge === bridge
        if (!current()) {
            host.notice = R.string.target_changed
            return
        }
        val folder = target.session.workspaceFolder
        if (host.sidebar.projectsRevision != 0L || folder.isEmpty() || target.session.facts.folder == folder) {
            host.perform(Request.beside(target.id, side, folder))
            return
        }
        // Legacy Beside ignores its folder argument for a live process.
        // Join the newly opened shell only while the original target is still
        // selected. A lost receipt leaves the tab available in Terminals.
        val opening = host.beginOpening() ?: return
        host.scope.launch {
            try {
                val reply = host.request(Request.open(cwd = folder)) as? Reply.Opened
                if (reply == null || !opening.current || !current()) throw LinkException(Failure.Conflict)
                host.request(Request.join(reply.id, target.id, side))
                if (current()) host.selectOpened(reply.id, opening) else opening.finish()
            } catch (cancelled: CancellationException) {
                opening.finish()
                throw cancelled
            } catch (_: Exception) {
                opening.finish()
                host.notice = R.string.project_split_check
            }
        }
    }

    fun destination(workspace: WorkspaceInfo): Session? {
        val live = workspace.terminals.mapNotNull(host.sessions::get).filterNot { it.closing }
        return live.firstOrNull { it.active } ?: live.maxByOrNull { it.lastUsed }
    }

    fun activate(fleet: Fleet, workspace: WorkspaceInfo) {
        if (fleet.selected !== host || fleet.locked || workspace !in listing.workspaces) return
        foldedProjects.remove(workspace.root)
        val destination = destination(workspace)
        if (destination != null) fleet.show(host, destination.id)
        else if (workspace.terminals.isEmpty()) open(fleet, workspace)
    }

    fun activateTab(fleet: Fleet, workspace: WorkspaceInfo, session: Session, chosen: () -> Unit = {}) {
        val current = listing.workspace(session.id)
        if (fleet.selected !== host || fleet.locked || host.sessions[session.id] !== session || session.closing ||
            current?.folder != workspace.folder || current.id != workspace.id
        ) return
        foldedProjects.remove(workspace.root)
        folded.remove(workspace.id.ifEmpty { "folder/" + workspace.folder })
        chosen()
        fleet.show(host, session.id)
    }
}
