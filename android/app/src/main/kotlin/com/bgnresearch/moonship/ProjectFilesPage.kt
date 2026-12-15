package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import com.bgnresearch.moonship.bridge.DocumentException
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectCatalog
import com.bgnresearch.moonship.bridge.ProjectDocument
import com.bgnresearch.moonship.bridge.ProjectDocuments
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal val DocumentIssue.message: Int get() = when (this) {
    DocumentIssue.Changed -> R.string.doc_changed
    DocumentIssue.Unsupported -> R.string.doc_unsupported
    DocumentIssue.Large -> R.string.doc_large
    DocumentIssue.ProjectSize -> R.string.doc_project_size
    DocumentIssue.Access -> R.string.doc_access
    DocumentIssue.Conflict -> R.string.doc_conflict
    DocumentIssue.Unknown -> R.string.doc_unknown
    DocumentIssue.Busy -> R.string.doc_busy
    DocumentIssue.Offline -> R.string.project_offline
    DocumentIssue.Update -> R.string.doc_update
    DocumentIssue.Protected -> R.string.doc_protected
    DocumentIssue.Mixed -> R.string.doc_mixed
}

internal class ProjectEditor(
    initial: ProjectDocument,
    val folder: String,
    connection: Long,
    line: Int = 1,
) {
    var source by mutableStateOf(initial)
        private set
    val path get() = source.path
    var draft by mutableStateOf(ProjectBuffer(initial.text, line))
        private set
    var previous by mutableStateOf<ProjectBuffer?>(null)
        private set
    var disk by mutableStateOf<ProjectDocument?>(null)
        private set
    var outside by mutableStateOf<ProjectBuffer?>(null)
        private set
    var showingDisk by mutableStateOf(false)
    var checkedLink by mutableLongStateOf(connection)
        private set
    var issue by mutableStateOf<DocumentIssue?>(null)
        private set
    var requiresCheck by mutableStateOf(false)
        private set
    val current get() = if (showingDisk) outside ?: draft else draft
    val editable get() = source.editable && !showingDisk
    val comparing get() = disk != null
    val dirty get() = draft.body != source.text
    val retain get() = dirty || requiresCheck || comparing || previous != null

    fun needsCheck(link: Long) = requiresCheck || checkedLink != link

    fun preparing() {
        // Set before suspension so a cancelled callback cannot clear the
        // one-shot save or make it eligible for an automatic replay.
        issue = DocumentIssue.Unknown
        requiresCheck = true
    }

    fun failed(value: DocumentIssue) {
        if (value == DocumentIssue.Conflict || value == DocumentIssue.Unknown || value == DocumentIssue.Changed)
            requiresCheck = true
        issue = value
    }

    fun rejected(value: DocumentIssue) {
        requiresCheck = false
        failed(value)
    }

    private fun sameFile(value: ProjectDocument) =
        value.path == path && value.project == source.project && value.root == source.root

    fun saved(value: ProjectDocument, link: Long) {
        require(sameFile(value))
        // Acknowledgement advances the disk baseline only. A second edit
        // or undo made while waiting is still part of the local buffer.
        source = value
        checkedLink = link
        requiresCheck = false
        issue = null
        disk = null
        outside = null
        showingDisk = false
    }

    fun checked(value: ProjectDocument, link: Long) {
        require(sameFile(value))
        if (value.revision == source.revision || value.text == draft.body) {
            saved(value, link)
        } else {
            disk = value
            outside = ProjectBuffer(value.text, draft.span.first)
            showingDisk = true
            checkedLink = link
            requiresCheck = true
            issue = DocumentIssue.Conflict
        }
    }

    fun choose(useDisk: Boolean) {
        val value = disk ?: return
        if (useDisk) {
            previous = draft
            draft = outside ?: return
        }
        saved(value, checkedLink)
    }

    fun restore() {
        if (comparing) return
        draft = previous ?: return
        previous = null
    }

    fun clearPrevious() { previous = null }
}

internal class ExactFile(val folder: String, val root: String, val path: String, val line: Int?)
internal class FileSave(val target: Target, val editor: ProjectEditor) {
    val original = editor.source
    val text = editor.draft.body
}

internal class FileQuestion(
    val target: Target,
    val editor: ProjectEditor,
    val excerpt: CodeExcerpt,
    val updated: String,
) {
    val original = editor.source
    val text = editor.draft.body
    val range = editor.draft.selection
    val previous = target.session.agent.text
}

internal enum class DocumentJob { Catalog, Open, Save, Check, Excerpt }

internal class ProjectFilesPage(
    val terminal: Session, initial: ExactFile? = null, val tab: WorkspaceFile? = null,
    private val workspace: Fleet? = null,
) : TaskPanel() {
    val host = terminal.host
    val folder = terminal.facts.folder
    private val greeting = host.profile.greeting
    private val account = host.profile.endpoint.user
    private val drafts get() = terminal.projectDrafts
    val retained get() = drafts.filter { it.retain && it !== editor }
    private var sourceLink by mutableLongStateOf(host.connectionId)
    private var filterJob: Job? = null
    private var names: ProjectNames? = null
    private var pending: String? = null
    private var initial = initial
    var catalog by mutableStateOf<ProjectCatalog?>(null)
        private set
    var hits by mutableStateOf<ProjectHits?>(null)
        private set
    val query = TextFieldState()
    var choice by mutableIntStateOf(0)
    var searching by mutableStateOf(false)
        private set
    var editor by mutableStateOf<ProjectEditor?>(null)
        private set
    var operation by mutableStateOf<DocumentJob?>(null)
        private set
    var overflow by mutableStateOf(false)
    val sameTarget get() = greeting != null && !terminal.raw && host.profile.greeting == greeting &&
        host.profile.endpoint.user == account && host.sessions[terminal.id] === terminal && terminal.active &&
        terminal.facts.folder == folder && !terminal.closing && !terminal.ended && terminal.facts.exitStatus == null
    val online get() = sameTarget && host.interactive
    val validListing get() = online && sourceLink == host.connectionId && catalog != null
    val canRequest get() = !busy && online && (editor == null || editor?.folder == folder)
    val canChoose get() = !busy && validListing && !searching && query.composition == null && hits?.query == query.text.toString()
    val needsCheck get() = editor?.needsCheck(host.connectionId) == true
    val canSave get() = canRequest && !needsCheck && editor?.let { it.editable && it.dirty && !it.comparing } == true
    val canAsk get() = canRequest && !needsCheck && editor?.comparing == false &&
        terminal.agent.editable && !terminal.agent.stale(null)
    val message: Int? get() = when {
        overflow -> R.string.doc_large
        !sameTarget || editor?.let { it.folder != folder } == true -> R.string.doc_changed
        !online -> R.string.project_offline
        editor == null && catalog != null && !validListing -> R.string.doc_reconnect
        problem != null -> problem
        operation == DocumentJob.Save -> null
        editor?.issue != null -> editor?.issue?.message
        needsCheck -> R.string.doc_check_needed
        else -> null
    }

    init {
        scope.launch {
            snapshotFlow { query.text.toString() }.collect {
                if (it.isNotEmpty()) this@ProjectFilesPage.initial = null
                if (pending != it) pending = null
                filter()
            }
        }
        val listing = tab?.takeCatalog()
        if (listing == null || initial == null || initial.path !in listing) refresh()
        else {
            catalog = listing
            this.initial = null
            open(initial.path, initial.line)
        }
    }

    private fun valid(target: Target) = sameTarget && target.session === terminal && target.selected

    private fun perform(kind: DocumentJob, block: suspend (Target, ProjectDocuments) -> Unit) {
        if (busy) return
        val target = Target(terminal)
        if (!valid(target) || greeting == null || !folder.startsWith('/')) {
            problem = if (online) R.string.doc_changed else R.string.project_offline
            return
        }
        val editing = editor
        operation = kind
        run(onError = { error ->
            val issue = (error as? DocumentException)?.issue ?:
                if (kind == DocumentJob.Save) DocumentIssue.Unknown else DocumentIssue.Offline
            if (editing != null && editor === editing) {
                if (kind == DocumentJob.Save) editing.rejected(issue) else editing.failed(issue)
            }
            problem = issue.message
        }) {
            try {
                val service = Project(terminal.id, folder) { command ->
                    if (!valid(target)) throw DocumentException(DocumentIssue.Changed)
                    host.request(command)
                }.documents(greeting)
                block(target, service)
            } finally {
                operation = null
            }
        }
    }

    private fun guard(target: Target, saving: Boolean = false) {
        if (!valid(target)) throw DocumentException(if (saving) DocumentIssue.Unknown else DocumentIssue.Changed)
    }

    fun refresh() {
        if (editor != null || busy) return
        filterJob?.cancel()
        names = null
        catalog = null
        hits = null
        searching = false
        pending = null
        perform(DocumentJob.Catalog) { target, api ->
            val value = api.catalog()
            guard(target)
            val index = withContext(Dispatchers.Default) { ProjectNames.prepare(value.paths) }
            guard(target)
            sourceLink = target.link
            catalog = value
            names = index
            filter()
        }
    }

    fun clearQuery() = query.clearText()

    private fun filter() {
        val index = names ?: return
        val value = catalog ?: return
        val input = query.text.toString()
        val recent = terminal.documentRecents.recent(value.project, value::contains)
        filterJob?.cancel()
        searching = true
        filterJob = scope.launch {
            val result = withContext(Dispatchers.Default) { index.search(input, recent) }
            if (names !== index || query.text.toString() != input) return@launch
            hits = result
            searching = false
            choice = 0
            val wanted = initial
            initial = null
            if (wanted != null) {
                if (wanted.folder == folder && wanted.root == value.root && wanted.path in value) open(wanted.path, wanted.line)
                else problem = R.string.doc_changed
            } else if (pending == input) submit()
            pending = null
        }
    }

    fun submit() {
        if (query.composition != null) return
        if (searching || operation == DocumentJob.Catalog || hits?.query != query.text.toString()) pending = query.text.toString()
        else hits?.let { row -> row.paths.getOrNull(choice)?.let { choose(row, it) } }
    }

    fun choose(row: ProjectHits, path: String) {
        if (busy || !validListing || searching || hits !== row ||
            row.query != query.text.toString() || path !in row.paths
        ) return
        val listing = catalog ?: return
        if (workspace != null && workspace.panel === this && workspace.selected === host &&
            !workspace.locked && terminal.canFindFiles && listing.root == terminal.workspaceFolder
        ) {
            terminal.openFileTab(path, listing, row.line)
            workspace.back()
        } else open(path, row.line)
    }

    private fun open(path: String, line: Int?) {
        val value = catalog ?: return
        if (!validListing || busy || path !in value) return
        editor?.let { active ->
            if (active.path == path && active.source.matches(value)) {
                if (line != null) active.current.goto(line)
                return
            }
            keep(active)
            editor = null
            overflow = false
        }
        retained.firstOrNull { it.path == path && it.source.matches(value) }?.let {
            resume(it)
            if (line != null) it.draft.goto(line)
            return
        }
        perform(DocumentJob.Open) { target, api ->
            val document = api.open(value, path)
            guard(target)
            if (catalog !== value || !document.matches(value)) throw DocumentException(DocumentIssue.Changed)
            editor = ProjectEditor(document, folder, target.link, line ?: 1)
            terminal.documentRecents.add(document.project, document.path)
        }
    }

    fun resume(prior: ProjectEditor) {
        if (busy || prior !in retained) return
        editor?.let { keep(it) }
        overflow = false
        problem = null
        editor = prior
    }

    private fun keep(value: ProjectEditor, discard: Boolean = false) {
        drafts.remove(value)
        if (!discard && value.retain && host.sessions[terminal.id] === terminal)
            drafts.add(0, value)
    }

    fun returnToList(discard: Boolean = false) {
        val current = editor ?: return
        if (busy) return
        keep(current, discard)
        editor = null
        overflow = false
        problem = null
        if (validListing) filter() else if (online) refresh()
    }

    fun cancelOrBack(fleet: Fleet) {
        if (editor != null && !busy) returnToList() else fleet.back()
    }

    fun save(snapshot: FileSave) {
        val current = editor ?: return
        if (!canSave || !valid(snapshot.target) || snapshot.editor !== current || snapshot.original !== current.source ||
            snapshot.text != current.draft.body
        ) {
            problem = R.string.doc_changed
            return
        }
        perform(DocumentJob.Save) { target, api ->
            current.preparing()
            val saved = api.save(snapshot.original, snapshot.text)
            guard(target, saving = true)
            if (editor !== current || current.source !== snapshot.original) throw DocumentException(DocumentIssue.Unknown)
            current.saved(saved, target.link)
            current.clearPrevious()
            host.notice = if (current.dirty) R.string.doc_saved_newer else R.string.doc_saved
        }
    }

    fun check() {
        if (!canRequest) return
        val current = editor ?: return
        val original = current.source
        perform(DocumentJob.Check) { target, api ->
            val disk = api.check(original)
            guard(target)
            if (editor !== current || current.source !== original) return@perform
            current.checked(disk, target.link)
            if (!current.comparing) host.notice = if (current.dirty) R.string.doc_checked else R.string.doc_equal
        }
    }

    fun chooseDisk(value: ProjectDocument, useDisk: Boolean) {
        val current = editor ?: return
        if (!canRequest || current.disk !== value || current.checkedLink != host.connectionId) {
            problem = R.string.doc_check_needed
            return
        }
        current.choose(useDisk)
        problem = null
    }

    fun question(kind: String): FileQuestion? {
        val current = editor ?: return null
        if (!canAsk) return null
        val excerpt = current.draft.excerpt(current.path)
        val updated = excerpt.quote(kind, terminal.agent.text)
        if (updated == null) {
            problem = if (excerpt.content.isBlank()) R.string.doc_empty_quote else R.string.doc_long_quote
            return null
        }
        return FileQuestion(Target(terminal), current, excerpt, updated)
    }

    /** Verify source and target again before changing the unsent draft.
     * No terminal paste, provider call, task permission or message send. */
    fun attach(fleet: Fleet, question: FileQuestion) {
        val current = editor ?: return
        val agent = terminal.agent
        fun visible() = if (tab == null) fleet.panel === this
            else fleet.panel == null && fleet.selected === host && !fleet.locked && terminal.document === tab
        fun matches() = valid(question.target) && visible() && editor === question.editor &&
            current.source === question.original && current.draft.body == question.text &&
            current.draft.selection == question.range && agent.text == question.previous && agent.editable && !agent.stale(null)
        if (!canAsk || !matches()) {
            problem = R.string.doc_changed
            return
        }
        perform(DocumentJob.Excerpt) { target, api ->
            val disk = api.check(question.original)
            guard(target)
            if (!matches()) throw DocumentException(DocumentIssue.Changed)
            if (disk.revision != question.original.revision) {
                current.checked(disk, target.link)
                problem = R.string.doc_changed_quote
                return@perform
            }
            agent.task = false
            agent.change(question.updated)
            fleet.open(AgentPage(host, terminal, forceNew = true, openTab = tab != null,
                launch = if (tab != null) AgentFolder(terminal) else null))
        }
    }

    override fun close() {
        editor?.let { keep(it) }
        super.close()
    }
}
