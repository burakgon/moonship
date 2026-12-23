package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Deletion
import com.bgnresearch.moonship.bridge.Kept
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.QUIET
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Takes a workspace away once the person has seen what goes with it. What was read for the question is what is deleted: where anything changed since, the computer
 * refuses. */
internal class DeleteWorkspace(val host: Computer, val row: WorkspaceInfo) : TaskPanel(), Overlay {
    private val token = host.connectionId
    private val api = ProjectDirectory(host::request)
    var preview by mutableStateOf<Deletion?>(null)
    var error by mutableStateOf<String?>(null)
    val current get() = host.connectionId == token && host.interactive && host.projects.listing.same(row)?.folder == row.folder

    init {
        run(::refused) { if (current) preview = api.deletion(row.id) else problem = R.string.space_updated }
    }

    private fun refused(why: Exception) {
        error = why.explanation()
        // The computer said nothing: it was not reached.
        if (error == null) problem = why.failure().message()
    }

    fun confirm(fleet: Fleet, seen: Deletion) {
        if (!current || preview !== seen || fleet.panel !== this || fleet.locked) return
        run({
            // It is never tried again by itself. What is there now has to be looked at first.
            preview = null
            refused(it)
            host.scope.launch { host.projects.refresh(true) }
        }) {
            val kept = api.delete(seen)
            // A folder that is only taken off the list stays as it is, and is found with its words once it is added again.
            if (seen.folder != "kept") host.ships.forget(row.id)
            host.scope.launch { host.projects.refresh(true) }
            kept.words()?.let { ListFoot.say(host.app.getString(R.string.home_kept, it), null) }
            // Leaving a workspace that is gone: back to the list, in whatever place it was asked for.
            if (fleet.close(this) && fleet.selected === host && host.projects.active?.id == row.id) fleet.leave()
        }
    }
}

/** What the computer kept of a workspace that was deleted, by its names there; null where nothing of it is left. */
internal fun Kept.words(): String? = listOf(stash, branch).filter { it.isNotEmpty() }.joinToString(", ") { visibleText(it) }.ifEmpty { null }

internal fun Exception.explanation() = (this as? LinkException)?.detail?.takeIf { it.isNotBlank() }?.take(512)?.let(::visibleText)

/** The question before a workspace goes, as the window asks it: what is lost for good, what still works there, then what goes and what stays. */
@Composable
internal fun DeleteSheet(fleet: Fleet, page: DeleteWorkspace) {
    val row = page.row
    val seen = page.preview
    val problem = page.error?.let { said(it) } ?: page.problem?.let { t(it) } ?: if (seen != null && !page.current) t(R.string.space_updated) else null
    LossQuestion(t(if (row.deletable) R.string.delete_title else R.string.remove_title, visibleText(row.displayName)), t(R.string.delete_looking), seen,
        if (seen == null) emptyList() else lines(page.host, row, seen), problem, t(if (row.deletable) R.string.home_delete else R.string.remove),
        ready = page.current && !page.busy, goes = seen != null && page.busy, fleet::back) { page.confirm(fleet, it) }
}

/** A question before something goes: a line for each thing the person should know of. It comes once that is known ([seen]), so that nothing in it moves
 * under the finger; where the computer takes its time it says so by what [looks] says. [act] does it, where it can be done now. */
@Composable
internal fun <T : Any> LossQuestion(title: String, looks: String, seen: T?, lines: List<Pair<String, Color>>, problem: String?, act: String?, ready: Boolean, goes: Boolean,
    leave: () -> Unit, confirm: (T) -> Unit) {
    var looking by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(QUIET)
        looking = true
    }
    // It comes, or its answer does, whenever the computer has looked, and that can be under the second of two taps: a press on what was not there yet is not meant.
    val since = remember(seen) { SystemClock.uptimeMillis() }
    if (seen == null && problem == null && !looking) return
    AlertDialog({ if (!goes) leave() }, title = { NameText(title, style = Type.title) },
        text = {
            Column(Modifier.testTag("delete-question").verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (seen == null && problem == null) NameText(looks, color = ink.muted)
                if (seen != null) for ((words, tint) in lines) NameText(words, color = tint)
                if (problem != null) NameText(problem, color = ink.danger)
            }
        },
        confirmButton = {
            if (goes) Box(Modifier.heightIn(min = Measure.target).widthIn(min = 64.dp).padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                TurningRing(tint = ink.danger)
            } else if (act != null) DialogAnswer(act, "delete-confirm", ink.danger, enabled = seen != null && ready) {
                if (seen != null && SystemClock.uptimeMillis() - since >= 350) confirm(seen)
            }
        },
        dismissButton = { DialogAnswer(t(R.string.cancel), "delete-cancel", enabled = !goes, onClick = leave) })
}

/** What a deletion takes away and what it leaves, in the order of what matters most, each line in its colour. */
@Composable
private fun lines(host: Computer, row: WorkspaceInfo, seen: Deletion): List<Pair<String, Color>> {
    val sessions = row.terminals.mapNotNull(host.sessions::get)
    val working = sessions.filter { it.signal == Signal.Working }.map { visibleText(it.tabTitle) }
    val unsaved = sessions.sumOf { session -> session.documents.count { it.dirty } }
    return buildList {
        if (seen.lost.isNotEmpty()) {
            val shown = seen.lost.take(4).joinToString(", ") { visibleText(it) }
            val rest = (seen.lost.size - 4).coerceAtLeast(0) + seen.more
            add((if (rest > 0) pluralStringResource(R.plurals.home_lost_more, rest, shown, rest) else t(R.string.home_lost, shown)) to ink.danger)
        }
        // Where the folder stays, what is not saved can still be saved there.
        if (unsaved > 0 && seen.folder == "deleted") add(pluralStringResource(R.plurals.home_unsaved, unsaved, unsaved) to ink.danger)
        if (seen.folder != "kept" && WorkShelf.of(host.app).holds(host.id, row.id)) add(t(R.string.changes_words_go) to ink.danger)
        if (working.size == 1) add(t(R.string.delete_working_one, working.first()) to ink.warning)
        else if (working.isNotEmpty()) add(pluralStringResource(R.plurals.home_still_working, working.size, working.size) to ink.warning)
        add(when {
            seen.folder == "deleted" && seen.branch.isEmpty() -> t(R.string.home_folder_goes)
            seen.folder == "deleted" && seen.commits > 0 -> pluralStringResource(R.plurals.home_branch_stays, seen.commits, visibleText(seen.branch), seen.commits)
            seen.folder == "deleted" -> t(R.string.home_both_go)
            seen.folder == "missing" -> t(R.string.delete_missing)
            seen.folder == "shared" -> t(R.string.delete_shared)
            else -> t(R.string.delete_kept)
        } to ink.muted)
        if (seen.uncommitted > 0) add(pluralStringResource(R.plurals.delete_stash, seen.uncommitted, seen.uncommitted) to ink.muted)
        if (seen.terminals > 0) add(pluralStringResource(R.plurals.delete_tabs, seen.terminals, seen.terminals) to ink.muted)
    }
}
