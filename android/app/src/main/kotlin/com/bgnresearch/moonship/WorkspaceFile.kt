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

/** Open tabs keep paths only. An inactive editor returns any unsaved buffer
 * to its original terminal's draft list, with the original revision intact. */
internal class WorkspaceFile(val owner: Session, val root: String, val path: String) {
    val name = path.substringAfterLast('/')
    val absolute = root.trimEnd('/') + "/" + path
    val initial get() = ExactFile(root, root, path, line)
    private var line: Int? = null
    private var catalog: ProjectCatalog? = null
    private var link = 0L
    var leaving by mutableStateOf(false)
    var dirty by mutableStateOf(false)
    var saving by mutableStateOf(false)

    fun rememberPosition(editor: ProjectEditor) {
        // A retained draft already has its exact caret and selection. Only
        // a fresh file open needs a line when the editor returns.
        line = if (editor.retain) null else editor.current.span.first
    }

    fun title(tabs: List<WorkspaceFile>): String {
        var at = path.length - name.length
        while (at > 0) {
            val suffix = path.substring(at - 1)
            if (tabs.none { it !== this && ("/" + it.path).endsWith(suffix) }) break
            at = path.lastIndexOf('/', at - 2) + 1
        }
        return path.substring(at)
    }

    fun takeCatalog(): ProjectCatalog? {
        val entry = catalog
        catalog = null
        return entry?.takeIf { owner.host.connectionId == link && owner.facts.folder == root }
    }

    fun select(listing: ProjectCatalog? = null, at: Int? = null) {
        val host = owner.host
        if (host.sessions[owner.id] !== owner || owner.workspaceFolder != root || owner.closing) return
        if (!owner.active) host.select(owner.id)
        if (!owner.active) return
        host.leaveOpening()
        owner.view?.hideKeyboard()
        owner.cancelInput()
        owner.keyboard = false
        leaving = false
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

internal val Session.canFindFiles get() = !raw && active && !closing && !ended && host.interactive &&
    host.sessions[id] === this && facts.folder.startsWith('/') && facts.folder == workspaceFolder

internal fun Session.openFileTab(path: String, listing: ProjectCatalog? = null, line: Int? = null) {
    if (!canFindFiles || path.isBlank() || path.startsWith('/') || ".." in path.split('/')) return
    val root = workspaceFolder
    if (listing != null && listing.root == root && path in listing) host.projects.inspector(root).reveal(path)
    val existing = host.projects.documents.firstOrNull { it.path == path }
    val tab = existing ?: WorkspaceFile(this, root, path).also { documents.add(it) }
    tab.select(listing?.takeIf { tab.owner === this }, line)
}

@Composable
internal fun WorkspaceEditor(fleet: Fleet, tab: WorkspaceFile) {
    val session = tab.owner
    val page = remember(tab) { ProjectFilesPage(session, tab.initial, tab) }
    DisposableEffect(page) {
        onDispose {
            tab.saving = false
            page.editor?.let(tab::rememberPosition)
            page.close()
        }
    }
    val focus = LocalFocusManager.current
    val editor = page.editor
    fun back() {
        focus.clearFocus()
        if (page.operation != DocumentJob.Save) {
            if (editor?.retain == true) tab.leaving = true else tab.close()
        }
    }
    BackHandler { back() }
    if (editor != null) {
        // Both are read here, as this is composed: what only an effect reads does not run it again. So the tab says from the first letter
        // on that something in it is not saved, and is asked about before it closes.
        val dirty = remember(editor) { derivedStateOf { editor.dirty } }.value
        val saving = page.operation == DocumentJob.Save
        SideEffect {
            tab.dirty = dirty
            tab.saving = saving
        }
        ProjectEditorScreen(fleet, page, editor, true, ::back)
        if (tab.leaving && !page.busy) {
            if (editor.retain) DocumentLeave(page, editor, onLeave = tab::close) { tab.leaving = false }
            else SideEffect { tab.close() }
        }
    } else {
        if (tab.leaving) SideEffect { tab.close() }
        Column(Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            CopyText(visibleText(tab.path))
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
