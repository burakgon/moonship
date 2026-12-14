package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.WorkspaceBase
import com.bgnresearch.moonship.bridge.WorkspaceFolders
import com.bgnresearch.moonship.bridge.WorkspaceLocation
import com.bgnresearch.moonship.bridge.WorkspaceProject
import com.bgnresearch.moonship.bridge.WorkspaceResult
import com.bgnresearch.moonship.bridge.WorkspaceTree
import com.bgnresearch.moonship.bridge.create
import com.bgnresearch.moonship.bridge.folders
import com.bgnresearch.moonship.bridge.open
import com.bgnresearch.moonship.bridge.workspaces
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal fun Exception.projectMessage(): Int = if (this !is ProjectException) failure().message() else when (reason) {
    ProjectIssue.NotRepo -> R.string.project_no_repo
    ProjectIssue.NoAccess -> R.string.project_no_access
    ProjectIssue.Changed -> R.string.project_changed
    ProjectIssue.Missing -> R.string.project_missing
    ProjectIssue.NoHistory -> R.string.project_no_history
    ProjectIssue.Conflict -> R.string.project_conflict
    ProjectIssue.Invalid -> R.string.project_invalid
    ProjectIssue.Unavailable -> R.string.project_agent_gone
    ProjectIssue.Launch -> R.string.project_launch
    ProjectIssue.Check -> R.string.project_check
    ProjectIssue.Busy -> R.string.project_busy
    ProjectIssue.Old -> R.string.project_old
    ProjectIssue.Offline -> R.string.project_offline
    ProjectIssue.TooMany -> R.string.project_many
    ProjectIssue.InProject -> R.string.project_inside
    ProjectIssue.Broken -> R.string.project_broken
    ProjectIssue.Access -> R.string.project_access
    ProjectIssue.Moved -> R.string.project_moved
    ProjectIssue.Unrelated -> R.string.project_unrelated
    ProjectIssue.Stale -> R.string.project_stale
    ProjectIssue.Large -> R.string.project_large
    ProjectIssue.Unsupported -> R.string.project_binary
    ProjectIssue.MergeConflict -> R.string.project_merge
    ProjectIssue.FolderChanged -> R.string.project_folder_changed
    ProjectIssue.UpdateFailed -> R.string.project_update_failed
    ProjectIssue.Unconfirmed -> R.string.project_unconfirmed
}

internal fun visibleText(value: String) = buildString {
    value.forEach {
        append(if (it.isISOControl() || it in '\u2028'..'\u202e' || it in '\u2066'..'\u2069') '�' else it)
    }
}

internal class ProjectAnchor(val terminal: Session) {
    val target = Target(terminal)
    val folder = terminal.facts.folder
    val valid get() = target.valid && terminal.facts.folder == folder
    val project by lazy {
        if (!folder.startsWith('/')) throw ProjectException(ProjectIssue.FolderChanged)
        Project(terminal.id, folder) { command ->
            check()
            target.host.request(command)
        }
    }

    fun check() {
        if (!target.valid) throw LinkException(Failure.Offline)
        if (folder != terminal.facts.folder) throw ProjectException(ProjectIssue.FolderChanged)
    }
}

internal enum class WorkspaceStep { List, Folders, Create, Bases, Sessions }

internal class WorkspacePage(val terminal: Session) : TaskPanel() {
    val host = terminal.host
    private var anchor by mutableStateOf(ProjectAnchor(terminal))
    var project by mutableStateOf<WorkspaceProject?>(null)
        private set
    var folders by mutableStateOf<WorkspaceFolders?>(null)
        private set
    var workspace by mutableStateOf<WorkspaceTree?>(null)
        private set
    var step by mutableStateOf(WorkspaceStep.List)
    var query by mutableStateOf("")
    var name by mutableStateOf("")
    var agent by mutableStateOf<AgentProgram?>(null)
    var base by mutableStateOf<WorkspaceBase?>(null)
    var choosingHost by mutableStateOf(false)
    private var refreshRequired by mutableStateOf(false)
    val available get() = !busy && !host.workspaceOpening && !refreshRequired && anchor.valid
    val status get() = when {
        !host.interactive -> R.string.project_offline
        !anchor.valid -> R.string.project_changed
        else -> problem
    }

    init { refresh() }

    fun refresh() {
        if (busy || host.workspaceOpening) return
        anchor = ProjectAnchor(terminal)
        project = null
        workspace = null
        folders = null
        step = WorkspaceStep.List
        refreshRequired = false
        run(onError = { problem = it.projectMessage() }) {
            val result = anchor.project.workspaces()
            anchor.check()
            project = result
            base = result.bases.firstOrNull { it.key == base?.key } ?: result.bases.firstOrNull()
            if (agent !in result.agents) agent = null
        }
    }

    fun previous(fleet: Fleet) {
        if (host.workspaceOpening) { fleet.back(); return }
        if (busy) cancelTask()
        problem = null
        when (step) {
            WorkspaceStep.List -> fleet.back()
            WorkspaceStep.Bases -> step = WorkspaceStep.Create
            WorkspaceStep.Create, WorkspaceStep.Sessions, WorkspaceStep.Folders -> {
                step = WorkspaceStep.List
                if (project == null || refreshRequired) refresh()
            }
        }
    }

    fun browse(where: WorkspaceLocation = WorkspaceLocation()) {
        if (!available) return
        step = WorkspaceStep.Folders
        run(onError = { problem = it.projectMessage() }) {
            val values = anchor.project.folders(where)
            anchor.check()
            folders = values
        }
    }

    fun details(tree: WorkspaceTree) {
        if (!available || tree.missing || project?.workspaces?.contains(tree) != true) return
        workspace = tree
        step = WorkspaceStep.Sessions
    }

    fun grouped(value: WorkspaceProject): Map<WorkspaceTree, List<Session>> {
        val live = host.sidebar.ordered.mapNotNull { host.sessions[it] }
            .filter { !it.closing && !it.ended && it.facts.exitStatus == null }
        return live.mapNotNull { session ->
            value.owner(session.facts.folder)?.let { it to session }
        }.groupBy({ it.first }, { it.second })
    }

    fun choose(fleet: Fleet, session: Session) {
        if (!available || host.sessions[session.id] !== session || session.closing || session.ended) {
            problem = R.string.project_changed
            return
        }
        fleet.show(host, session.id)
    }

    fun launch(fleet: Fleet, tree: WorkspaceTree, program: AgentProgram?) {
        val value = project ?: return
        submit(fleet) { open(value, tree, program) }
    }

    fun create(fleet: Fleet) {
        val value = project ?: return
        val start = base ?: return
        val slug = WorkspaceProject.slug(name)
        val program = agent
        submit(fleet) { create(value, start, slug, program) }
    }

    fun open(fleet: Fleet) {
        val folder = folders ?: return
        submit(fleet) { open(folder) }
    }

    /** A single launch may finish while the person continues elsewhere.
     * Opening the resulting terminal is reserved for the still-visible origin. */
    private fun submit(fleet: Fleet, action: suspend Project.() -> WorkspaceResult) {
        if (!available) return
        val original = anchor
        host.workspaceOpening = true
        problem = null
        host.scope.launch {
            try {
                original.check()
                val result = original.project.action()
                if (result is WorkspaceResult.Created) {
                    host.notice = R.string.project_created
                    refreshRequired = true
                } else if (result is WorkspaceResult.Opened) {
                    if (fleet.panel === this@WorkspacePage && fleet.selected === host && original.target.selected) {
                        fleet.reset()
                        host.selectOpened(result.id)
                    } else host.notice = R.string.project_opened
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val simple = (error as? ProjectException)?.reason in
                    listOf(ProjectIssue.Conflict, ProjectIssue.Busy, ProjectIssue.Invalid)
                if (fleet.panel === this@WorkspacePage) {
                    problem = error.projectMessage()
                    refreshRequired = !simple
                } else host.notice = error.projectMessage()
            } finally {
                host.workspaceOpening = false
                if (fleet.panel === this@WorkspacePage && refreshRequired && problem == null) refresh()
            }
        }
    }
}
