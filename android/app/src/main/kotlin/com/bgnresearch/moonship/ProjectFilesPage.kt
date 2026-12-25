package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import com.bgnresearch.moonship.bridge.DocumentException
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.ProjectCatalog
import com.bgnresearch.moonship.bridge.ProjectDocuments
import com.bgnresearch.moonship.bridge.ProjectRepository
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
    DocumentIssue.Conflict -> R.string.doc_there_changed
    DocumentIssue.Unknown -> R.string.doc_unknown
    DocumentIssue.Busy -> R.string.doc_busy
    DocumentIssue.Offline -> R.string.project_offline
    DocumentIssue.Update -> R.string.doc_update
    DocumentIssue.Protected -> R.string.doc_protected
    DocumentIssue.Mixed -> R.string.doc_mixed
}

internal enum class DocumentJob { Catalog, Open, Excerpt }

/** The text files of the folder a Terminal is in, and where its project has several repositories those of the others: they are looked for among all,
 * and each is opened and saved in its own. For one [repository] that is named it is about the files of that one alone, wherever the Terminal is. */
internal class ProjectFilesPage(
    val terminal: Session, initial: ExactFile? = null, val tab: WorkspaceFile? = null,
    private val workspace: Fleet? = null, val repository: ProjectRepository? = null,
    /** A file that was read already, in Files or before: the page is this one, and nothing is looked for in it. */
    given: ProjectEditor? = null,
) : TaskPanel() {
    val host = terminal.host
    val desk: SourceDesk = TerminalDesk(terminal)
    private val shelf = host.shelf
    private val home = FilePlace(repository?.folder ?: terminal.facts.folder, repository)
    val folder get() = home.folder

    /** The others whose files can be opened here, too. */
    private val others get() = if (repository == null) terminal.repositories else emptyList()

    /** The repository that a file is in, where the project has several or this page is about one. */
    private fun repository(of: ProjectEditor) = (listOfNotNull(repository) + others).firstOrNull { it.folder == of.root }

    /** The path of the open file as its agent finds it from the folder it began in: "../server/src/lib.rs". */
    fun named(path: String): String {
        val editor = editor ?: return path
        repository(editor)?.beside(host.ships)?.path(path)?.let { return it }
        // One of another project is found by its whole path alone.
        return if ((folder.trimEnd('/') + "/").startsWith(editor.root.trimEnd('/') + "/")) path else wholePath(editor.root, path)
    }

    /** A file as the list has it: "server/src/lib.rs". */
    fun shown(of: ProjectEditor): String = tab?.shown ?: (if (among.isEmpty()) null else repository(of))?.let { it.name + "/" + of.path } ?: of.path
    private val greeting = host.profile.greeting
    private val account = host.profile.endpoint.user

    /** What is written on this device and not open here: in files of this project first, then in all others of the computer. */
    val waiting: List<ProjectEditor> get() {
        val folders = (listOf(folder) + listOfNotNull(catalog?.root) + others.map { it.folder }).map { it.trimEnd('/') + "/" }
        return shelf.drafts.filter { it !== editor }.sortedBy { draft -> folders.none(draft.whole::startsWith) }
    }
    private var sourceLink by mutableLongStateOf(host.connectionId)
    private var filterJob: Job? = null
    private var names: ProjectNames? = null
    private var pending: String? = null
    private var initial = initial
    /** Made for one file, that of a diff or of a conflict: the page is this file, and whoever leaves it is back where it was opened. */
    val alone = initial?.takeIf { tab == null }
    val single = alone != null || given != null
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
    /** The Terminal is still the one that this page was opened from. */
    private val stands get() = greeting != null && !terminal.raw && host.profile.greeting == greeting && host.profile.endpoint.user == account &&
        host.sessions[terminal.id] === terminal && (terminal.active || single) && !terminal.closing && !terminal.ended && terminal.facts.exitStatus == null
    val sameTarget get() = stands && (home.repository != null || terminal.facts.folder == folder)
    val online get() = sameTarget && host.interactive
    val validListing get() = online && sourceLink == host.connectionId && catalog != null
    val canRequest get() = !busy && online
    val canChoose get() = !busy && validListing && !searching && query.composition == null && hits?.query == query.text.toString()
    val canSave get() = !busy && desk.open && editor?.let { it.savable && !it.saving && !it.showingThere } == true
    val canAsk get() = !busy && stands && desk.open && editor?.let { !it.comparing && !it.gone } == true &&
        terminal.agent.editable && !terminal.agent.stale(null)

    /** Why the files are not listed. */
    val message: Int? get() = when {
        !sameTarget -> R.string.doc_changed
        !online -> R.string.project_offline
        catalog != null && !validListing -> R.string.doc_reconnect
        else -> problem
    }

    init {
        scope.launch {
            snapshotFlow { query.text.toString() }.collect {
                if (it.isNotEmpty()) this@ProjectFilesPage.initial = null
                if (pending != it) pending = null
                filter()
            }
        }
        val there = given ?: tab?.let { shelf.draft(it.absolute) }
        val listing = tab?.takeCatalog()
        if (there != null) {
            this.initial = null
            show(there, initial?.line)
        } else if (listing == null || initial == null || initial.path !in listing) refresh()
        else {
            val part = FilePart(home, null, listing)
            parts = listOf(part)
            this.initial = null
            open(part, initial.path, initial.line)
        }
    }

    private fun valid(target: Target) = stands && target.session === terminal && (target.selected || single && target.valid)

    private fun documents(of: FilePlace, target: Target): ProjectDocuments = terminal.documents(of) { valid(target) && sameTarget }

    private fun perform(kind: DocumentJob, at: FilePlace = home, block: suspend (Target, ProjectDocuments) -> Unit) {
        if (busy) return
        val target = Target(terminal)
        if (!valid(target) || !sameTarget || !at.folder.startsWith('/')) {
            problem = if (online) R.string.doc_changed else R.string.project_offline
            return
        }
        operation = kind
        run(onError = { error -> problem = ((error as? DocumentException)?.issue ?: DocumentIssue.Offline).message }) {
            try {
                block(target, documents(at, target))
            } finally {
                operation = null
            }
        }
    }

    private fun guard(target: Target) {
        if (!valid(target) || !sameTarget) throw DocumentException(DocumentIssue.Changed)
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
        val recent = terminal.documentRecents.recent { project, path ->
            // While nothing is looked for, one that is being written stands above them already.
            listed.firstOrNull { it.catalog.project == project && path in it.catalog }
                ?.takeIf { part -> input.isNotBlank() || waiting.none { it.whole == wholePath(part.catalog.root, path) } }?.shown(path)
        }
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
        val whole = wholePath(value.root, path)
        editor?.let { active ->
            if (active.whole == whole) {
                if (line != null) active.current.goto(line)
                return
            }
        }
        perform(DocumentJob.Open, part.place) { target, api ->
            // What was written in it goes on, wherever that was.
            shelf.ready()
            shelf.draft(whole)?.let {
                show(it, line)
                return@perform
            }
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
            show(shelf.one(SourceFile(document, part.place), value.root), line)
            terminal.documentRecents.add(document.project, document.path)
        }
    }

    /** Opens what is written on this device already, also with no computer in reach. */
    fun resume(draft: ProjectEditor) {
        if (!busy) show(draft, null)
    }

    private fun show(value: ProjectEditor, line: Int?) {
        shelf.flush()
        overflow = false
        problem = null
        editor = value
        if (line != null) value.current.goto(line)
    }

    /** Leaves the file for the list. What is written in it stays a draft on this device. */
    fun returnToList() {
        if (editor == null || busy) return
        shelf.flush()
        editor = null
        overflow = false
        problem = null
        if (validListing) filter() else if (online) refresh()
    }

    fun cancelOrBack(fleet: Fleet) {
        if (editor != null && !busy && !single) returnToList() else fleet.back()
    }

    fun save() {
        if (canSave) editor?.save(desk)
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
            current.file === question.original && current.text == question.text &&
            current.draft.selection == question.range && agent.text == question.previous && agent.editable && !agent.stale(null)
        if (!canAsk || !matches()) {
            problem = R.string.doc_changed
            return
        }
        operation = DocumentJob.Excerpt
        run(onError = { problem = fileTrouble(it) }) {
            try {
                val now = try { desk.read(current) } catch (gone: SourceGone) { if (current.file.isNew) current.file else throw gone }
                if (!matches()) throw DocumentException(DocumentIssue.Changed)
                if (now.text != question.original.text) {
                    current.meet(now)
                    problem = R.string.doc_changed_quote
                    return@run
                }
                agent.task = false
                agent.change(question.updated)
                fleet.composeFor(terminal)
            } finally {
                operation = null
            }
        }
    }

    override fun close() {
        // A new file in which nothing was written yet was only a name.
        editor?.let { if (it.file.isNew && it.text.isEmpty() && !it.saving) it.discard() }
        shelf.flush()
        looked?.close()
        super.close()
    }
}
