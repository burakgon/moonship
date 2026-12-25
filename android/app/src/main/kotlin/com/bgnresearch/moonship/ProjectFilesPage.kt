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
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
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

internal enum class DocumentJob { Catalog, Open, Save, Check, Excerpt }

/** The text files of the folder a Terminal is in, and where its project has several repositories those of the others: they are looked for among all,
 * and each is opened and saved in its own. For one [repository] that is named it is about the files of that one alone, wherever the Terminal is. */
internal class ProjectFilesPage(
    val terminal: Session, initial: ExactFile? = null, val tab: WorkspaceFile? = null,
    private val workspace: Fleet? = null, val repository: ProjectRepository? = null,
) : TaskPanel() {
    val host = terminal.host
    private val home = FilePlace(repository?.folder ?: terminal.facts.folder, repository)
    val folder get() = home.folder

    /** The others whose files can be opened here, too. */
    private val others get() = if (repository == null) terminal.repositories else emptyList()

    /** Where an open file is read and saved; none where that is no longer of this project. */
    private fun place(of: ProjectEditor): FilePlace? = of.place.takeIf { at ->
        if (at.repository == null) home.repository == null && at.folder == folder
        else (listOfNotNull(repository) + others).any { it.id == at.repository.id }
    }

    /** A file with changes that are not saved can be opened here again. */
    fun holds(of: ProjectEditor) = place(of) != null

    /** The path of the open file as its agent finds it from the folder it began in: "../server/src/lib.rs". */
    fun named(path: String): String {
        val part = editor?.let { of -> parts.firstOrNull { it.catalog.root == of.source.root } }
        val one = part?.place?.repository ?: others.firstOrNull { it.name == part?.name }
        return one?.beside(host.ships)?.path(path) ?: path
    }

    /** A file that is open or was changed as the list has it: "server/src/lib.rs". */
    fun shown(of: ProjectEditor): String = (if (among.isEmpty()) null else parts.firstOrNull { it.catalog.root == of.source.root })?.shown(of.path) ?: of.shown
    private val greeting = host.profile.greeting
    private val account = host.profile.endpoint.user
    private val drafts get() = terminal.projectDrafts
    val retained get() = drafts.filter { it.retain && it !== editor }
    private var sourceLink by mutableLongStateOf(host.connectionId)
    private var filterJob: Job? = null
    private var names: ProjectNames? = null
    private var pending: String? = null
    private var initial = initial
    /** Made for one file, that of a diff or of a conflict: the page is this file, and whoever leaves it is back where it was opened. */
    val alone = initial?.takeIf { tab == null }
    /** That file where it has no text to change, as a picture: it is shown as Files shows it. */
    var looked by mutableStateOf<FileBrowser?>(null)
        private set
    /** What was listed, in the order the computer has the repositories in; the files that are in none of them come last. */
    private var parts by mutableStateOf<List<FilePart>>(emptyList())
    private val own get() = parts.firstOrNull { it.place === home }
    val catalog: ProjectCatalog? get() = own?.catalog

    /** The names of those that are looked through together, as a row says them; none for the only one. */
    val among: List<String> get() = parts.mapNotNull { it.name }.let { all -> all.map { RepositoryWords.short(it, all) } }

    /** The names of those whose files could not be listed, so that nothing is found in them. */
    var missed by mutableStateOf(emptyList<String>())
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
        host.profile.endpoint.user == account && host.sessions[terminal.id] === terminal && (terminal.active || alone != null) &&
        ((editor?.let(::place) ?: home).repository != null || terminal.facts.folder == folder) && !terminal.closing && !terminal.ended && terminal.facts.exitStatus == null
    val online get() = sameTarget && host.interactive
    val validListing get() = online && sourceLink == host.connectionId && catalog != null
    val canRequest get() = !busy && online && editor?.let { place(it) != null } != false
    val canChoose get() = !busy && validListing && !searching && query.composition == null && hits?.query == query.text.toString()
    val needsCheck get() = editor?.needsCheck(host.connectionId) == true
    val canSave get() = canRequest && !needsCheck && editor?.let { it.editable && it.dirty && !it.comparing } == true
    val canAsk get() = canRequest && !needsCheck && editor?.comparing == false &&
        terminal.agent.editable && !terminal.agent.stale(null)
    val message: Int? get() = when {
        overflow -> R.string.doc_large
        !sameTarget || editor?.let { place(it) == null } == true -> R.string.doc_changed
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
            val part = FilePart(home, null, listing)
            parts = listOf(part)
            this.initial = null
            open(part, initial.path, initial.line)
        }
    }

    private fun valid(target: Target) = sameTarget && target.session === terminal && (target.selected || alone != null && target.valid)

    private fun documents(of: FilePlace, target: Target): ProjectDocuments {
        val send: suspend (Request) -> Reply = { command ->
            if (!valid(target)) throw DocumentException(DocumentIssue.Changed)
            host.request(command)
        }
        return (if (of.repository == null) Project(terminal.id, of.folder, send) else Project(of.repository.id, of.folder, send)).documents(checkNotNull(greeting))
    }

    private fun perform(kind: DocumentJob, at: FilePlace? = home, block: suspend (Target, ProjectDocuments) -> Unit) {
        if (busy) return
        val target = Target(terminal)
        if (!valid(target) || greeting == null || at == null || !at.folder.startsWith('/')) {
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
                block(target, documents(at, target))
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
        parts = emptyList()
        missed = emptyList()
        hits = null
        searching = false
        pending = null
        perform(DocumentJob.Catalog) { target, api ->
            // All come at once: what is found first may be in any of them.
            val all = if (alone == null && tab == null) others else emptyList()
            val found = filesOfAll(home, api.catalog(), all) {
                documents(FilePlace(it.folder, it), target).catalog()
            }
            guard(target)
            val index = withContext(Dispatchers.Default) { ProjectNames.together(found.map { it.name to it.catalog.paths }) }
            guard(target)
            sourceLink = target.link
            parts = found
            missed = found.lack(all)
            names = index
            filter()
        }
    }

    fun clearQuery() = query.clearText()

    private fun filter() {
        val index = names ?: return
        val own = own ?: return
        val value = own.catalog
        val input = query.text.toString()
        val listed = parts
        val recent = terminal.documentRecents.recent { project, path -> listed.firstOrNull { it.catalog.project == project && path in it.catalog }?.shown(path) }
        filterJob?.cancel()
        searching = true
        // Never within what listed them: a search that is over at once would open what is wanted while that task still holds the page.
        filterJob = scope.launch(Dispatchers.Main) {
            val result = withContext(Dispatchers.Default) { index.search(input, recent) }
            if (names !== index || query.text.toString() != input) return@launch
            hits = result
            searching = false
            choice = 0
            val wanted = initial ?: alone
            initial = null
            if (wanted != null) {
                if (wanted.folder != folder || !wanted.isIn(value.root)) problem = R.string.doc_changed
                else if (wanted.path in value) open(own, wanted.path, wanted.line)
                else problem = R.string.chat_file_elsewhere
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
        val part = parts.firstOrNull { it.inside(path) != null } ?: return
        val inside = part.inside(path) ?: return
        val listing = part.catalog
        val other = part.place.repository
        if (workspace != null && workspace.panel === this && workspace.selected === host &&
            !workspace.locked && terminal.canFindFiles && (other != null || listing.root == terminal.workspaceFolder)
        ) {
            terminal.openFileTab(inside, listing, row.line, other)
            workspace.back()
        } else open(part, inside, row.line)
    }

    private fun open(part: FilePart, path: String, line: Int?) {
        val value = part.catalog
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
        perform(DocumentJob.Open, part.place) { target, api ->
            val document = try {
                api.open(value, path)
            } catch (refused: DocumentException) {
                guard(target)
                if (alone == null || !host.canUseFiles || refused.issue != DocumentIssue.Unsupported && refused.issue != DocumentIssue.Large) throw refused
                looked = FileBrowser.of(host, terminal, value.root.trimEnd('/') + "/" + path)
                return@perform
            }
            guard(target)
            if (part !in parts || !document.matches(value)) throw DocumentException(DocumentIssue.Changed)
            editor = ProjectEditor(document, part.place, target.link, line ?: 1)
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
        if (editor != null && !busy && alone == null) returnToList() else fleet.back()
    }

    fun save(snapshot: FileSave) {
        val current = editor ?: return
        if (!canSave || !valid(snapshot.target) || snapshot.editor !== current || snapshot.original !== current.source ||
            snapshot.text != current.draft.body
        ) {
            problem = R.string.doc_changed
            return
        }
        perform(DocumentJob.Save, place(current)) { target, api ->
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
        perform(DocumentJob.Check, place(current)) { target, api ->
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
        val excerpt = current.draft.excerpt(named(current.path))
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
            else fleet.inFront(host) && terminal.document === tab
        fun matches() = valid(question.target) && visible() && editor === question.editor &&
            current.source === question.original && current.draft.body == question.text &&
            current.draft.selection == question.range && agent.text == question.previous && agent.editable && !agent.stale(null)
        if (!canAsk || !matches()) {
            problem = R.string.doc_changed
            return
        }
        perform(DocumentJob.Excerpt, place(current)) { target, api ->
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
            fleet.composeFor(terminal)
        }
    }

    override fun close() {
        editor?.let { keep(it) }
        looked?.close()
        super.close()
    }
}
