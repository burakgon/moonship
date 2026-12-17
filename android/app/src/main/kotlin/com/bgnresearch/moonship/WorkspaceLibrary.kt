package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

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
    fun inspector(folder: String) = inspectors.getOrPut(folder) { WorkspaceInspector(folder) }
    var showProjects by mutableStateOf(true)
    var showContext by mutableStateOf<Boolean?>(null)

    private fun install(next: ProjectListing?) { snapshot = next }

    fun clear() {
        snapshot = null
        reset()
    }

    fun reset() {
        generation++
        legacy = false
        failure = null
        detail = null
        changing = false
        refreshPending = false
        inspectors.clear()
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
            WorkspaceInfo("", label, folder, label, folder, "", ids)
        }, saved?.agents.orEmpty(), saved?.sharedWorkspaces == true,
            saved?.workspaceTasks == true, saved?.taskAgents.orEmpty(),
            saved?.chatAgents.orEmpty(), saved?.sessions == true)
    }
    val active get() = host.selected?.let(listing::workspace)
    val tabs get() = if (host.profile.isBridge) active?.terminals ?: listOfNotNull(host.selected) else host.sidebar.ordered
    val documents by derivedStateOf {
        val workspace = active
        workspace?.terminals.orEmpty().flatMap { id -> host.sessions[id]?.documents.orEmpty() }
            .filter { it.root == workspace?.folder }
    }

    fun search(query: String?): List<WorkspaceInfo> {
        val value = query?.trim().orEmpty()
        val all = listing.workspaces
        if (value.isEmpty()) return all
        return all.filter { row -> row.matches(value) || row.terminals.any { matchesSession(it, value) } }
    }

    fun matchingTabs(row: WorkspaceInfo, query: String) =
        if (query.isEmpty() || row.matches(query)) row.terminals else row.terminals.filter { matchesSession(it, query) }

    private fun WorkspaceInfo.matches(value: String) = project.contains(value, true) || name.contains(value, true) ||
        folder.contains(value, true) || branch.contains(value, true)

    private fun matchesSession(id: Int, value: String): Boolean {
        val session = host.sessions[id] ?: return false
        val facts = session.facts
        val turn = session.latestTurn
        return session.documents.any { it.path.contains(value, true) } || session.tabTitle.contains(value, true) || facts.label.contains(value, true) ||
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
        if (!available || fleet.locked || host !in fleet.saved) return
        val original = fleet.selected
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
                if (opening?.current != false && fleet.panel === owner && fleet.selected === original && !fleet.locked &&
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

    fun create(fleet: Fleet, row: WorkspaceInfo, name: String) {
        if (row !in listing.workspaces) return
        submit(fleet, { create(row.id, name) }, opensTerminal = true) { id -> fleet.show(host, id) }
    }

    fun add(fleet: Fleet, path: String) = submit(fleet, { add(path) }) { fleet.back() }

    fun rename(fleet: Fleet, workspace: WorkspaceInfo, name: String) {
        if (workspace !in listing.workspaces || !listing.workspaceTasks) return
        submit(fleet, { rename(workspace.id, name) }) {}
    }

    fun forget(fleet: Fleet, workspace: WorkspaceInfo) {
        if (workspace.id.isEmpty() || workspace.terminals.isNotEmpty() || workspace !in listing.workspaces) return
        submit(fleet, { forget(workspace.id) }) { inspectors.remove(workspace.folder) }
    }

    private suspend fun awaitSession(id: Int): Int {
        // Layout and the opening receipt can arrive in either order.
        withTimeoutOrNull(5_000) {
            snapshotFlow { host.sessions[id] }.first { it != null }
        } ?: throw LinkException(Failure.Timeout)
        return id
    }

    fun open(fleet: Fleet, workspace: WorkspaceInfo, cwd: String? = null) {
        if (workspace.id.isEmpty() || workspace !in listing.workspaces) return
        val targetCwd = cwd?.takeIf { listing.sessions && it.isNotEmpty() }
        submit(fleet, {
            awaitSession(open(workspace.id, targetCwd))
        }, opensTerminal = true) { id ->
            fleet.show(host, id)
        }
    }

    /** Opens a new numbered Session anchored to the host's home folder, with
     * graceful fallbacks for pre-0.23 and pre-0.16 computers. */
    fun newSession(fleet: Fleet, cwd: String? = null) {
        if (fleet.locked || !host.interactive) return
        if (changing) {
            host.notice = R.string.project_busy
            return
        }
        val current = listing
        when {
            current.sessions -> submit(fleet, {
                awaitSession(session(cwd?.takeIf { it.isNotEmpty() }))
            }, opensTerminal = true) { id ->
                fleet.show(host, id)
            }
            current.sharedWorkspaces -> {
                val known = current.workspaces.mapTo(mutableSetOf()) { it.id }
                val existingHome = current.workspaces.firstOrNull { isHomeFolder(it.folder) && !it.additional }
                    ?: current.workspaces.firstOrNull { isHomeFolder(it.folder) }
                submit(fleet, {
                    val (home, catalog, created) = if (existingHome != null) {
                        Triple(existingHome, current.workspaces, false)
                    } else {
                        val added = add("~").workspaces
                        val found = added.firstOrNull { it.id !in known }
                            ?: added.firstOrNull { isHomeFolder(it.folder) && !it.additional }
                            ?: added.firstOrNull { isHomeFolder(it.folder) }
                            ?: throw LinkException(Failure.Remote, "Could not add this folder.")
                        Triple(found, added, found.id !in known)
                    }
                    val used = catalog.filter { it.folder == home.folder }.mapTo(mutableSetOf()) { it.name.lowercase() }
                    val id = if (home.terminals.isEmpty() && !home.git) {
                        if (created && current.workspaceTasks && "session 1" !in used) {
                            try {
                                rename(home.id, "Session 1")
                            } catch (cancelled: CancellationException) {
                                throw cancelled
                            } catch (_: Exception) {
                            }
                        }
                        open(home.id)
                    } else {
                        var opened: Int? = null
                        var lastError: LinkException? = null
                        for (title in (1..4096).asSequence().map { "Session $it" }.filter { it.lowercase() !in used }.take(20)) {
                            try {
                                opened = start(home.id, title, null, false, null, null).terminal
                                break
                            } catch (error: LinkException) {
                                if (error.failure == Failure.Remote && error.detail == "That name is already in use here. Choose another workspace name.") {
                                    lastError = error
                                } else throw error
                            }
                        }
                        opened ?: throw (lastError ?: LinkException(Failure.Remote, "That name is already in use here. Choose another workspace name."))
                    }
                    awaitSession(id)
                }, opensTerminal = true) { id ->
                    fleet.show(host, id)
                }
            }
            else -> host.newTerminal(cwd.orEmpty())
        }
    }

    /** New tabs inherit the workspace and the active shell's live working directory. */
    fun newTerminal(fleet: Fleet, source: Session? = host.selectedSession) {
        if (fleet.selected !== host || fleet.locked || !host.interactive) return
        if (source != null && host.sessions[source.id] !== source) return
        val workspace = source?.let { listing.workspace(it.id) }
        val liveCwd = source?.facts?.folder?.takeIf { it.isNotEmpty() }
        when {
            changing -> host.notice = R.string.project_busy
            workspace != null && workspace.id.isNotEmpty() -> open(fleet, workspace, liveCwd)
            else -> host.newTerminal(liveCwd ?: source?.workspaceFolder.orEmpty())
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
        if (host !in fleet.saved || fleet.locked || workspace !in listing.workspaces) return
        val destination = destination(workspace)
        if (destination != null) fleet.show(host, destination.id)
        else if (workspace.terminals.isEmpty()) open(fleet, workspace)
    }

    fun activateTab(fleet: Fleet, workspace: WorkspaceInfo, session: Session, chosen: () -> Unit = {}) {
        val current = listing.workspace(session.id)
        if (fleet.selected !== host || fleet.locked || host.sessions[session.id] !== session || session.closing ||
            current?.folder != workspace.folder || current.id != workspace.id
        ) return
        chosen()
        fleet.show(host, session.id)
    }
}
