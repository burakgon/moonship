package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ProjectCatalog
import com.bgnresearch.moonship.bridge.ProjectRepository

/** Open tabs keep paths only. What is written in a file is a draft of its computer's, the same for every tab and page that shows it.
 * [repository]: the one it is asked for by, as one of the project that is not in the workspace's own folder; none for a file of its Terminal's folder. */
internal class WorkspaceFile(val owner: Session, val root: String, val path: String, val repository: ProjectRepository? = null) {
    val name = path.substringAfterLast('/')
    val absolute = root.trimEnd('/') + "/" + path
    val initial get() = ExactFile(root, root, path, line)
    private var line: Int? = null
    private var catalog: ProjectCatalog? = null
    private var link = 0L
    val dirty get() = owner.host.shelf.drafts.any { it.whole == absolute }
    val saving get() = owner.host.shelf.draft(absolute)?.saving == true

    fun rememberPosition(editor: ProjectEditor) {
        // A draft has its own caret. Only a file that is read anew needs a line when the editor returns.
        line = if (editor.changed) null else editor.current.span.first
    }

    /** Its path after the name of its repository, where that is another one. */
    val shown = repository.named(path)

    fun title(tabs: List<WorkspaceFile>): String = shortest(shown, tabs.filter { it !== this }.map { it.shown })

    /** It is still a file of its Terminal's workspace. */
    private val stands get() = if (repository == null) owner.workspaceFolder == root else owner.reaches(repository)

    /** The way it was opened leads to it still: by an id always does, by its Terminal only while that is in its folder. */
    val leads get() = repository != null || owner.facts.folder == root

    fun takeCatalog(): ProjectCatalog? {
        val entry = catalog
        catalog = null
        return entry?.takeIf { owner.host.connectionId == link && leads }
    }

    fun select(listing: ProjectCatalog? = null, at: Int? = null) {
        val host = owner.host
        if (host.sessions[owner.id] !== owner || !stands || owner.closing) return
        if (!owner.active) host.select(owner.id)
        if (!owner.active) return
        host.leaveOpening()
        owner.view?.hideKeyboard()
        owner.cancelInput()
        owner.keyboard = false
        if (at != null) line = at
        catalog = listing
        link = host.connectionId
        owner.document = this
    }

    fun close() {
        if (owner.document === this) owner.document = null
        owner.documents.remove(this)
    }
}

/** A file's name with as many of its folders before it as tell it from [others]. */
internal fun shortest(path: String, others: List<String>): String {
    var at = path.lastIndexOf('/') + 1
    while (at > 0) {
        val suffix = path.substring(at - 1)
        if (others.none { "/$it".endsWith(suffix) }) break
        at = path.lastIndexOf('/', at - 2) + 1
    }
    return path.substring(at)
}

private val Session.opensFiles get() = !raw && active && !closing && !ended && host.interactive && host.sessions[id] === this

internal val Session.canFindFiles get() = opensFiles && facts.folder.startsWith('/') && facts.folder == workspaceFolder

/** Opens a file of the workspace's folder in a tab of its own, or one of another [repository] of its project; also while the Terminal is elsewhere, where the
 * computer takes the id of either. Says whether it did. */
internal fun Session.openFileTab(path: String, listing: ProjectCatalog? = null, line: Int? = null, repository: ProjectRepository? = null): Boolean {
    if (!opensFiles || path.isBlank() || path.startsWith('/') || ".." in path.split('/')) return false
    val root = repository?.folder ?: workspaceFolder
    val open = host.projects.documents.firstOrNull { it.path == path && it.root == root }
    val tab = open?.takeIf { it.dirty || it.leads } ?: run {
        val by = asks(repository)
        if (by == null && !canFindFiles) return false
        val at = documents.indexOf(open)
        open?.close()
        WorkspaceFile(this, root, path, by).also { documents.add(if (at < 0) documents.size else at, it) }
    }
    if (listing != null && listing.root == root && path in listing) host.projects.inspector(workspaceFolder).reveal(path, repositories.firstOrNull { it.folder == root })
    tab.select(listing?.takeIf { tab.owner === this }, line)
    return true
}

@Composable
internal fun WorkspaceEditor(fleet: Fleet, tab: WorkspaceFile) {
    val session = tab.owner
    val page = remember(tab) { ProjectFilesPage(session, tab.initial, tab, repository = tab.repository) }
    DisposableEffect(page) {
        onDispose {
            page.editor?.let(tab::rememberPosition)
            page.close()
        }
    }
    val focus = LocalFocusManager.current
    val editor = page.editor
    fun back() {
        focus.clearFocus()
        tab.close()
    }
    BackHandler { back() }
    if (editor != null) ProjectEditorScreen(fleet, page, editor, true, gone = tab::close, ::back)
    else {
        Column(Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            CopyText(visibleText(tab.shown))
            if (page.busy || page.message == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            page.message?.let { issue ->
                ErrorNote(t(issue))
                Detail(t(R.string.files), Modifier.testTag("tab-preview"), icon = G.File,
                    enabled = session.host.canUseFiles && session.host.interactive) {
                    if (session.document === tab && session.active)
                        fleet.open(FileBrowser(session.host, session, tab.absolute.substringBeforeLast('/').ifEmpty { "/" }))
                }
            }
        }
    }
}
