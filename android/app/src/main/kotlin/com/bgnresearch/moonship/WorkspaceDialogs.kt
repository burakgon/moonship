package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.launch

internal class StartWorkspace(val host: Computer, val row: WorkspaceInfo) : Panel

internal fun Fleet.newWorkspace(computer: Computer? = null, row: WorkspaceInfo? = null) {
    val host = computer ?: saved.firstOrNull { it.projects.available }
    val current = row ?: host?.projects?.listing?.workspaces?.firstOrNull { it.git && it.id.isNotBlank() }
    if (host == null) open(Panel.Computers)
    else if (current == null) open(AddProject(host))
    else open(StartWorkspace(host, current))
}

@Composable
internal fun StartSheet(fleet: Fleet, page: StartWorkspace) {
    var name by remember { mutableStateOf("") }
    Sheet(t(R.string.new_space), fleet::back) {
        Field(name, t(R.string.space_name), focus = true) { name = it }
        Action(t(R.string.start), enabled = name.isNotBlank() && page.host.projects.available) {
            page.host.projects.create(fleet, page.row, name)
        }
    }
}

internal class DeleteWorkspace(val host: Computer, val row: WorkspaceInfo) : TaskPanel() {
    private val token = host.connectionId
    private val api = ProjectDirectory(host::request)
    var preview by mutableStateOf<Deletion?>(null)
    var answer by mutableStateOf<Kept?>(null)
    var error by mutableStateOf<String?>(null)
    val current get() = host.connectionId == token && host.interactive &&
        host.projects.listing.workspaces.any { it.id == row.id && it.folder == row.folder && it.deletable }

    init {
        run({ error = it.explanation() }) {
            if (current) preview = api.deletion(row.id) else problem = R.string.space_updated
        }
    }

    fun confirm(fleet: Fleet, seen: Deletion) {
        if (!current || preview !== seen || fleet.panel !== this || fleet.locked) return
        preview = null
        run({ error = it.explanation() }) {
            val result = api.delete(seen)
            answer = result
            host.scope.launch { host.projects.refresh(true) }
            if (result.branch.isEmpty() && result.stash.isEmpty() && fleet.panel === this) fleet.home()
        }
    }
}

internal fun Exception.explanation() = (this as? LinkException)?.detail?.takeIf { it.isNotBlank() }
    ?.take(512)?.let(::visibleText)

@Composable
internal fun DeleteSheet(fleet: Fleet, page: DeleteWorkspace) {
    fun done() { if (page.answer == null) fleet.back() else fleet.home() }
    Sheet(t(R.string.space_delete_question, page.row.displayName), ::done) {
        CopyText(page.host.profile.name + " · " + page.row.folder)
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.error ?: page.problem?.let { t(it) })
        page.preview?.let { seen ->
            Text(t(if (seen.folder == "deleted") R.string.space_delete_folder else R.string.space_keep_folder))
            CopyText(t(R.string.space_closing, seen.terminals))
            if (seen.uncommitted > 0) Text(t(R.string.space_stash, seen.uncommitted))
            if (seen.commits > 0) Text(t(R.string.space_branch, seen.branch, seen.commits))
            if (seen.lost.isNotEmpty()) {
                Text(t(R.string.space_lost), color = ink.danger)
                seen.lost.forEach { CopyText(visibleText(it)) }
                if (seen.more != 0) CopyText(t(R.string.space_more, seen.more))
            }
            if (!page.current) ErrorNote(t(R.string.space_updated))
            Button({ page.confirm(fleet, seen) }, Modifier.fillMaxWidth().testTag("delete-confirm"),
                enabled = page.current && !page.busy, colors = ButtonDefaults.buttonColors(containerColor = ink.danger)) {
                Text(t(R.string.space_delete))
            }
        }
        page.answer?.let { kept ->
            Text(t(R.string.space_kept))
            CopyText(listOf(kept.stash, kept.branch).filter { it.isNotBlank() }.joinToString("\n"))
            Action(t(R.string.close), onClick = ::done)
        }
    }
}

internal class ShareDraft(val target: Target) : Panel
internal fun Fleet.composeFor(terminal: Session) {
    if (terminal.active && terminal.host.interactive) open(ShareDraft(Target(terminal)))
}

@Composable
internal fun ShareDraftScreen(fleet: Fleet, page: ShareDraft) {
    val session = page.target.session
    val draft = session.agent
    Sheet(t(R.string.space_send), fleet::back) {
        CopyText(page.target.host.profile.name + " · " + session.tabTitle)
        Field(draft.text, t(R.string.compose_message), single = false, minLines = 5) { draft.change(it) }
        Action(t(R.string.compose_insert), enabled = page.target.selected && draft.text.isNotBlank()) {
            if (page.target.selected && session.paste(draft.text)) {
                draft.clear()
                fleet.show(session.host)
            } else fleet.notice = R.string.target_changed
        }
    }
}
