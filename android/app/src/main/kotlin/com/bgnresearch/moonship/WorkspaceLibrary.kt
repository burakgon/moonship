package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.ByItself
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
    /** Whether the computer has told its workspaces, or that it keeps none; a break of the link takes nothing of that back. Until then the
     * folders of its Terminals stand for them, under other names and in another order. */
    var read by mutableStateOf(false)
        private set
    val available get() = host.interactive && snapshot != null && !changing
    /** The computer has told its projects, on this connection or before it. */
    val known get() = snapshot != null
    /** They are on their way: neither come nor refused. */
    val awaited get() = snapshot == null && !legacy && failure == null
    /** Counts how often it told them. */
    var told by mutableIntStateOf(0)
        private set
    private val inspectors = mutableMapOf<String, WorkspaceInspector>()
    fun inspector(folder: String) = inspectors.getOrPut(folder) { WorkspaceInspector(folder) }
    val opened = OpenedFiles()
    var showProjects by mutableStateOf(true)
    var showContext by mutableStateOf<Boolean?>(null)

    private fun install(next: ProjectListing?) {
        snapshot = next
        read = true
        host.neighbours.listed(next?.network)
        if (next == null) return
        told++
        host.app.starts.listed(host.id, next)
        host.ships.listed()
    }

    /** The list as something else asked of the computer told it: newer than any that is on its way. */
    fun take(next: ProjectListing) {
        generation++
        install(next)
    }

    /** The computer's profiles as it told them anew (`profiles`, tag 62); only where its list has them. */
    fun profilesRead(profiles: List<AgentProfile>) {
        val saved = snapshot ?: return
        if (saved.profiles != null && saved.profiles != profiles) snapshot = saved.with(profiles = profiles)
    }

    /** What the computer does of itself about newer versions, and how what Moonship gives to its agents stands: as its list told it, or as it answered since. */
    val byItself get() = snapshot?.byItself
    val setup get() = snapshot?.setup
    /** It keeps a list of MCP servers for its agents. */
    val hasServers get() = snapshot?.servers == true
    fun answered(byItself: ByItself) { snapshot = snapshot?.with(byItself = byItself) }
    fun answered(setup: AgentSetup) { snapshot = snapshot?.with(setup = setup) }

    fun clear() {
        snapshot = null
        read = false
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
        (saved ?: ProjectListing(emptyList())).with(rows + pending.map { (folder, ids) ->
            val label = folder.substringAfterLast('/').ifBlank { folder.ifBlank { host.profile.name } }
            WorkspaceInfo("", label, folder, label, folder, "", ids)
        })
    }
    val active get() = host.selected?.let(listing::workspace)
    val tabs get() = if (host.profile.isBridge) active?.terminals ?: listOfNotNull(host.selected) else host.sidebar.ordered
    val documents by derivedStateOf {
        val workspace = active
        workspace?.terminals.orEmpty().flatMap { id -> host.sessions[id]?.documents.orEmpty() }
            .filter { tab -> if (tab.repository == null) tab.root == workspace?.folder else tab.repository.isOf(workspace) }
    }

    fun matchingTabs(row: WorkspaceInfo, query: String) =
        if (query.isEmpty() || row.matches(query)) row.terminals else row.terminals.filter { matchesSession(it, query) }

    private fun WorkspaceInfo.matches(value: String) = project.contains(value, true) || name.contains(value, true) ||
        folder.contains(value, true) || branches.any { it.contains(value, true) }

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
        val spot = fleet.spot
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
                if (opening?.current != false && fleet.spot == spot && !fleet.locked &&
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
                if (spot.page == null || host.bridge !== bridge || fleet.spot != spot) host.notice = R.string.projects_check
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

    private val turns = ListTurns({ host.bridge.takeIf { host.interactive } }, { snapshot }, { if (changing) host.app.getString(R.string.project_busy) else null }) { words ->
        val bridge = host.bridge
        generation++
        changing = true
        // Where it is refused, what it was asked of may have changed meanwhile.
        var stale = true
        try {
            val next = ProjectDirectory(host::request).arrange(words)
            if (host.bridge === bridge) install(next)
            stale = false
        } finally {
            if (host.bridge === bridge) {
                changing = false
                if (stale || refreshPending) host.scope.launch { refresh() }
                refreshPending = false
            }
        }
    }

    /** Changes the order of the computer's list or its groups in its turn ([ListTurns.take]), and gives back why it did not. */
    suspend fun arrange(words: () -> List<String>?): Unarranged? = turns.take(words)

    fun create(fleet: Fleet, row: WorkspaceInfo, name: String) {
        if (row !in listing.workspaces) return
        submit(fleet, { create(row.id, name) }, opensTerminal = true) { id -> fleet.show(host, id) }
    }

    /** [page] goes as its folder comes into the list, also where the person has left it by then: only who is still there goes on to the folder's own page. */
    fun add(fleet: Fleet, page: AddProject) {
        val path = page.path
        val under = fleet.pages(fleet.tab).let { it.getOrNull(it.indexOf(page) - 1) } as? NewWork
        submit(fleet, {
            val before = listing.workspaces.mapTo(HashSet()) { it.id }
            add(path).also { next ->
                if (!fleet.close(page)) return@also
                take(next)
                opened(next, before, path)?.let { fleet.added(host, it, waits = under) }
            }
        }) {}
    }

    /** The workspace may have changed while its name was typed: another tab was opened there, its agent went to another branch. It is
     * still the one that is meant; where it is gone, or its computer is, the person hears that nothing was renamed. */
    fun rename(fleet: Fleet, workspace: WorkspaceInfo, name: String) {
        if (listing.same(workspace) == null || !listing.workspaceTasks) {
            ListFoot.say(host.app.getString(R.string.home_not_renamed, visibleText(workspace.name)), null, failed = true)
            return
        }
        if (!available) {
            host.notice = if (host.interactive) R.string.project_busy else R.string.project_offline
            return
        }
        submit(fleet, { rename(workspace.id, name) }) {}
    }

    fun forget(fleet: Fleet, workspace: WorkspaceInfo) {
        if (workspace.id.isEmpty() || workspace.terminals.isNotEmpty() || workspace !in listing.workspaces) return
        submit(fleet, { forget(workspace.id) }) { inspectors.remove(workspace.folder) }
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
        fun current() = fleet.inFront(host) &&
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
        // No press in a list opens a Terminal by itself: where none is there, the project's page shows this folder to begin in.
        if (destination != null) fleet.show(host, destination.id)
        else if (workspace.id.isNotEmpty()) fleet.openFolder(host, workspace)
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

/** [workspace] as the list has it now, whatever else of it changed; null once it is gone. */
internal fun ProjectListing.same(workspace: WorkspaceInfo): WorkspaceInfo? = workspaces.firstOrNull { it.id.isNotEmpty() && it.id == workspace.id }

/** The project that the folder typed as [path] became: a row that was not there [before]; or where it was one already, the row whose folder ends as was typed, the shortest
 * of several. */
internal fun opened(listing: ProjectListing, before: Set<String>, path: String): WorkspaceInfo? {
    val rows = listing.workspaces.filter { it.id.isNotEmpty() }
    rows.firstOrNull { it.id !in before }?.let { return it }
    // A home folder is known there alone: what stands behind its sign is the end of the folder.
    val typed = path.trim().trimEnd('/').removePrefix("~").ifEmpty { "/" }
    return rows.filter { (it.folder.trimEnd('/') + "/").endsWith(typed.trimEnd('/') + "/") }.minByOrNull { it.folder.length }
}
