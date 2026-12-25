package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Removal
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.launch

/** Whether taking this row away takes the whole project out of Moonship: the row is its own folder's, and the computer can. */
internal fun Computer.removesProject(ws: WorkspaceInfo) =
    projects.listing.actions && !ws.deletable && ws.folder == ws.root && projects.listing.projects[ws.root]?.firstOrNull { it.folder == it.root }?.id == ws.id

/** Takes a project out of Moonship once the person has seen what goes with it: one question and one act, wherever it is asked from. Exactly what
 * was told for the question is done; where something changed there since, it is told and asked anew. */
internal class RemoveProject(val host: Computer, val root: String, val name: String) : TaskPanel(), Overlay {
    private val token = host.connectionId
    private val api = ProjectDirectory(host::request)
    var plan by mutableStateOf<Removal?>(null)
        private set
    /** Something had changed there since it was looked at, and nothing was done. */
    var changed by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    val current get() = host.connectionId == token && host.interactive

    init {
        // A tab whose close can still be undone closes now: the question names what is left.
        host.finishClose()
        run(::refused) { look() }
    }

    private suspend fun look() {
        if (current) plan = api.removal(root, host.projects.listing) else problem = R.string.space_updated
    }

    /** It is never tried again by itself: what is there now has to be looked at first. */
    private fun refused(why: Exception) {
        plan = null
        error = why.explanation()
        if (error == null) problem = why.failure().message()
        host.scope.launch { host.projects.refresh(true) }
    }

    fun confirm(fleet: Fleet, seen: Removal) {
        if (!current || plan !== seen || seen.waits || fleet.panel !== this || fleet.locked) return
        val front = fleet.selected === host && (host.selected in seen.tabs || host.projects.active?.id in seen.rows)
        val chats = host.chatsOf(seen.tabs)
        run(::refused) {
            try {
                api.remove(seen)
            } catch (why: LinkException) {
                if (why.remoteWords() != Removal.CHANGED) throw why
                plan = null
                changed = true
                return@run look()
            }
            // The question said that what was not sent there goes.
            host.lost(chats)
            host.scope.launch { host.projects.refresh(true) }
            if (fleet.close(this) && front) fleet.leave()
        }
    }
}

/** How much a line of a question weighs. */
internal enum class Weight { Lost, Warns, Plain }

/** What the question says, each line a sentence of its own, in the order of what matters most: what is lost, who still works there, what closes, what
 * goes, and what stays. [names] and [rows] are what the person knows the tabs and the rows by, [folders] how many the rows have between them, and [files] those with
 * something not saved. */
internal fun Removal.lines(changed: Boolean, words: Boolean, files: List<String>, working: List<String>, names: List<String>, rows: List<String>, folders: Int, computer: String): List<Pair<Say, Weight>> {
    if (waits) return listOf(Say.some(R.plurals.remove_close_first, tabs.size, computer) to Weight.Plain)
    return buildList {
        if (changed) add(Say.of(R.string.remove_changed) to Weight.Warns)
        if (words) add(Say.of(R.string.session_close_words) to Weight.Lost)
        if (files.isNotEmpty()) add(Say.of(R.string.session_close_files, files.joinToString()) to Weight.Lost)
        if (working.size == 1) add(Say.of(R.string.delete_working_one, working.first()) to Weight.Warns)
        else if (working.isNotEmpty()) add(Say.some(R.plurals.home_still_working, working.size) to Weight.Warns)
        if (tabs.isNotEmpty()) add(Say.some(R.plurals.remove_tabs, tabs.size, listed(names, tabs.size)) to Weight.Plain)
        add(Say.some(R.plurals.remove_rows, this@lines.rows.size.coerceAtLeast(1), listed(rows, this@lines.rows.size)) to Weight.Plain)
        val pages = settings.mapNotNull { page(it) }
        if (pages.isNotEmpty()) add(Say.of(R.string.remove_settings_of, joined(pages)) to Weight.Plain)
        else if (older || settings.isNotEmpty()) add(Say.of(R.string.remove_settings) to Weight.Plain)
        add(Say.of(if (folders > 1) R.string.remove_folders_stay else R.string.delete_kept) to Weight.Plain)
    }
}

/** What was set for a project, as its settings call it there; none for what only a newer computer knows. */
private fun Removal.page(name: String): Say? = when (name) {
    "new-work" -> Say.of(R.string.new_work)
    "copied" -> Say.of(R.string.remove_copied)
    "variables" -> Say.some(R.plurals.remove_variables, variables)
    "cleanup" -> Say.of(R.string.remove_cleanup)
    "name-and-mark" -> Say.of(R.string.remove_name_mark)
    else -> null
}

private fun joined(all: List<Say>): Say = all.reduce { before, one -> Say.of(R.string.remove_and_on, before, one) }

/** "zsh, Fix login and npm run dev": four names at most, then how many more there are of the [count]. */
internal fun listed(names: List<String>, count: Int): Any {
    val shown = names.take(4)
    return when {
        shown.isEmpty() -> count.toString()
        count > shown.size -> Say.of(R.string.remove_and_more, shown.joinToString(), count - shown.size)
        shown.size == 1 -> shown.first()
        else -> Say.of(R.string.task_and, shown.dropLast(1).joinToString(), shown.last())
    }
}

/** What is known here of what goes, in lines. */
private fun RemoveProject.lines(plan: Removal, untitled: String): List<Pair<Say, Weight>> {
    val sessions = plan.tabs.mapNotNull(host.sessions::get)
    val rows = plan.rows.mapNotNull { id -> host.projects.listing.workspaces.firstOrNull { it.id == id } }
    return plan.lines(changed, words = sessions.any { it.holdsWords }, files = sessions.flatMap { it.unwrittenFiles(untitled) }.distinct().map(::visibleText),
        working = sessions.filter { it.signal == Signal.Working }.map { visibleText(it.tabTitle) }, names = sessions.map { visibleText(it.tabTitle) },
        rows = rows.mapIndexed { at, row -> visibleText(if (at == 0 && row.folder == row.root) row.project else row.displayName) }, folders = rows.distinctBy { it.folder }.size,
        computer = visibleText(host.profile.name))
}

@Composable
internal fun RemoveSheet(fleet: Fleet, page: RemoveProject) {
    val plan = page.plan
    val untitled = t(R.string.file_new)
    // As it was when it was told: its tabs leave the list one by one while they close.
    val lines = remember(plan) { plan?.let { page.lines(it, untitled) } }.orEmpty().map { (line, weight) ->
        said(line) to when (weight) { Weight.Lost -> ink.danger; Weight.Warns -> ink.warning; Weight.Plain -> ink.muted }
    }
    val problem = page.error?.let { saidSentences(it) } ?: page.problem?.let { t(it) } ?: if (plan != null && !page.current) t(R.string.space_updated) else null
    LossQuestion(t(R.string.remove_project_title, visibleText(page.name)), t(R.string.remove_looking), plan, lines, problem,
        if (plan?.waits == true) null else t(R.string.remove), ready = page.current && !page.busy, goes = plan != null && page.busy, fleet::back) { page.confirm(fleet, it) }
}
