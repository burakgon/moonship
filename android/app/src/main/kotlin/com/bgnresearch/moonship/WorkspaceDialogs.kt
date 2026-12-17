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
import androidx.compose.ui.res.pluralStringResource

internal class DeleteWorkspace(val host: Computer, val row: WorkspaceInfo) : TaskPanel(), Overlay {
    private val token = host.connectionId
    private val api = ProjectDirectory(host::request)
    var preview by mutableStateOf<Deletion?>(null)
    var answer by mutableStateOf<Kept?>(null)
    var error by mutableStateOf<String?>(null)
    val current get() = host.connectionId == token && host.interactive &&
        host.projects.listing.workspaces.any { it.id == row.id && it.folder == row.folder }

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
            if (fleet.panel === this) {
                fleet.back()
                // Leaving a workspace that is gone: back to the list.
                if (fleet.selected === host && host.projects.active?.id == row.id) fleet.home()
            }
        }
    }
}

internal fun Exception.explanation() = (this as? LinkException)?.detail?.takeIf { it.isNotBlank() }
    ?.take(512)?.let(::visibleText)

/** The question before a workspace goes, as the desktop asks it: what is
 * lost for good, what still works there, then what goes and what stays. */
@Composable
internal fun DeleteSheet(fleet: Fleet, page: DeleteWorkspace) {
    val row = page.row
    val name = visibleText(row.displayName(page.host.projects.listing.sessions))
    val sessions = row.terminals.mapNotNull(page.host.sessions::get)
    val working = sessions.filter { it.signal == Signal.Working }.map { visibleText(it.stripTitle) }
    val unsaved = sessions.sumOf { session -> session.documents.count { it.dirty } }
    AlertDialog(onDismissRequest = { if (!page.busy) fleet.back() },
        title = { Text(t(if (row.deletable) R.string.delete_title else R.string.remove_title, name)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("delete-question")) {
                val seen = page.preview
                val problem = page.error ?: page.problem?.let { t(it) }
                if (seen == null && problem == null) Text(t(R.string.delete_looking), color = ink.muted)
                if (seen != null) {
                    if (seen.lost.isNotEmpty()) {
                        val shown = seen.lost.take(4).joinToString(", ") { visibleText(it) }
                        val rest = (seen.lost.size - 4).coerceAtLeast(0) + seen.more
                        Text(if (rest > 0) pluralStringResource(R.plurals.delete_lost_more, rest, shown, rest) else t(R.string.delete_lost, shown), color = ink.danger)
                    }
                    if (unsaved > 0) Text(pluralStringResource(R.plurals.delete_unsaved, unsaved, unsaved), color = ink.danger)
                    when (working.size) {
                        0 -> Unit
                        1 -> Text(t(R.string.delete_working_one, working.first()), color = ink.warning)
                        else -> Text(pluralStringResource(R.plurals.delete_working_many, working.size, working.size), color = ink.warning)
                    }
                    Text(when {
                        seen.folder == "deleted" && seen.branch.isEmpty() -> t(R.string.delete_folder_goes)
                        seen.folder == "deleted" && seen.commits > 0 ->
                            pluralStringResource(R.plurals.delete_branch_stays, seen.commits, visibleText(seen.branch), seen.commits)
                        seen.folder == "deleted" -> t(R.string.delete_both_go)
                        seen.folder == "missing" -> t(R.string.delete_missing)
                        seen.folder == "shared" -> t(R.string.delete_shared)
                        else -> t(R.string.delete_kept)
                    }, color = ink.muted)
                    if (seen.uncommitted > 0) Text(pluralStringResource(R.plurals.delete_stash, seen.uncommitted, seen.uncommitted), color = ink.muted)
                    if (seen.terminals > 0) Text(pluralStringResource(R.plurals.delete_tabs, seen.terminals, seen.terminals), color = ink.muted)
                    if (!page.current) Text(t(R.string.space_updated), color = ink.danger)
                }
                if (problem != null) Text(problem, color = ink.danger)
            }
        },
        confirmButton = {
            val seen = page.preview
            Button({ if (seen != null) page.confirm(fleet, seen) }, Modifier.testTag("delete-confirm"),
                enabled = seen != null && page.current && !page.busy,
                colors = ButtonDefaults.buttonColors(containerColor = ink.danger, contentColor = Color.White)) {
                Text(t(if (row.deletable) R.string.space_delete else R.string.remove))
            }
        },
        dismissButton = { TextButton({ fleet.back() }, enabled = !page.busy) { Text(t(R.string.cancel)) } })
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
