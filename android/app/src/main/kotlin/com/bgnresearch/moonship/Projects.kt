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
import com.bgnresearch.moonship.bridge.WorkspaceInfo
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
    ProjectIssue.RepositoryChanged -> R.string.workspace_repo_changed
    ProjectIssue.SaveFailed -> R.string.workspace_save_failed
    ProjectIssue.Full -> R.string.workspace_full
    ProjectIssue.Moved -> R.string.project_moved
    ProjectIssue.Unrelated -> R.string.project_unrelated
    ProjectIssue.Stale -> R.string.project_stale
    ProjectIssue.Large -> R.string.project_large
    ProjectIssue.Unsupported -> R.string.project_binary
    ProjectIssue.MergeConflict -> R.string.project_merge
    ProjectIssue.FolderChanged -> R.string.project_folder_changed
    ProjectIssue.UpdateFailed -> R.string.project_update_failed
    ProjectIssue.Unconfirmed -> R.string.project_unconfirmed
    ProjectIssue.Gone -> R.string.project_gone
    ProjectIssue.PictureLarge -> R.string.changed_picture_large
}

internal fun visibleText(value: String) = buildString {
    value.forEach {
        append(if (it.isISOControl() || it in '\u2028'..'\u202e' || it in '\u2066'..'\u2069') '�' else it)
    }
}

internal interface WorktreeSource {
    val project: Project
    val valid: Boolean
    val selected: Boolean
    fun check()
}

internal class ProjectAnchor(val terminal: Session) : WorktreeSource {
    val target = Target(terminal)
    val folder = terminal.facts.folder
    override val valid get() = target.valid && terminal.facts.folder == folder
    override val selected get() = valid && target.selected
    override val project by lazy {
        if (!folder.startsWith('/')) throw ProjectException(ProjectIssue.FolderChanged)
        Project(terminal.id, folder) { command ->
            check()
            target.host.request(command)
        }
    }

    override fun check() {
        if (!target.valid) throw LinkException(Failure.Offline)
        if (folder != terminal.facts.folder) throw ProjectException(ProjectIssue.FolderChanged)
    }
}
