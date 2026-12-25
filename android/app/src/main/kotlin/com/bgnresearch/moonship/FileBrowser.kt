package com.bgnresearch.moonship

import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Directory
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.Shell
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal data class FileProgress(val name: String, val total: Long?, val completed: Long = 0)

internal class FileBrowser private constructor(
    val host: Computer, val terminal: Session?, val initial: String, shown: Directory?,
    /** The name of the one file it is about, where it is about one alone: whoever leaves that is back where it was opened. */
    val alone: String? = null,
) : TaskPanel() {
    constructor(
        host: Computer, terminal: Session? = host.selectedSession,
        initial: String = terminal?.facts?.folder?.takeIf { it.startsWith('/') } ?: ".",
    ) : this(host, terminal, initial, null)

    private val account = host.accountKey
    private val target = terminal?.let(::Target)
    private val app = host.app
    private val history = ArrayDeque<String>()
    private val shelf = host.shelf
    /** How much had been written there as the folder was last read. */
    private var writes = shelf.writes
    val online get() = host.interactive && host.accountKey == account
    /** The chat that is shown there in the place of the Terminal. */
    private val chat get() = target?.takeIf { it.selected }?.let { host.chatShown(it.session) }
    val canInsert get() = chat != null || target?.selected == true && target.session.acceptsInput
    var listing by mutableStateOf(shown)
        private set
    var location by mutableStateOf(initial)
        private set
    var hidden by mutableStateOf(false)
    var query by mutableStateOf("")
    var selected by mutableStateOf<RemoteFile?>(null)
    var preview by mutableStateOf<FilePreview?>(null)
        private set
    var transfer by mutableStateOf<FileProgress?>(null)
        private set
    var upload by mutableStateOf<SelectedDocument?>(null)
        private set
    var uploaded by mutableStateOf<String?>(null)
    var export by mutableStateOf<SharedDocument?>(null)
        private set
    var launchExport by mutableStateOf(false)

    init { if (shown == null) if (alone == null) visit(initial) else look() }

    /** A workspace inspector can outlive a tab. Copy its visible directory
     * into a fresh, terminal-bound page before offering any file actions. */
    fun forTerminal(owner: Session): FileBrowser? {
        if (terminal != null || !online || owner !== host.selectedSession || owner.closing) return null
        return FileBrowser(host, owner, location, listing).also { it.history.addAll(history) }
    }

    private fun files(): RemoteFiles {
        if (!online) throw LinkException(Failure.Offline)
        if (!host.canUseFiles) throw LinkException(Failure.Unsupported)
        return host.files()
    }

    private suspend fun read(path: String, remember: Boolean = false) {
        val previous = listing?.path
        val current = files().list(path)
        if (!online) throw LinkException(Failure.Offline)
        if (previous != current.path) {
            closePreview()
            query = ""
            if (remember && previous != null) {
                history.addLast(previous)
                if (history.size > 64) history.removeFirst()
            }
        }
        location = current.path
        listing = current
    }

    /** What is written on this phone and no row here tells of. Where Files opens these are all of the computer's, those that lie there first; in another folder
     * the ones of it that have no row, as a new file has none. Until a folder is read nobody knows which rows it has. */
    fun drafts(shown: List<RemoteFile>): List<ProjectEditor> {
        val folder = listing?.path
        return if (folder == null || folder == initial || history.isEmpty()) shelf.drafts.sortedBy { draft -> !draft.whole.startsWith((folder ?: initial).trimEnd('/') + "/") }
        else unlisted(shelf.drafts, folder, shown)
    }

    fun draft(of: RemoteFile): ProjectEditor? = shelf.drafts.firstOrNull { it.whole == of.path }

    /** A file was written there meanwhile: the folder is read again. */
    fun freshen() {
        if (shelf.writes == writes || listing == null || !online || busy) return
        writes = shelf.writes
        run { read(location) }
    }

    /** Brings the one file it is about. */
    fun look() = run {
        read(initial)
        show(listing?.files?.firstOrNull { it.name == alone } ?: throw LinkException(Failure.NotFound))
    }

    fun visit(path: String) {
        if (listing == null) location = path
        run { read(path, remember = true) }
    }

    fun back(fleet: Fleet) {
        when {
            alone != null -> fleet.back()
            preview != null -> if (!busy) closePreview()
            transfer != null -> cancelTask()
            history.isNotEmpty() && !busy -> {
                val path = history.last()
                run {
                    read(path)
                    history.removeLast()
                }
            }
            else -> fleet.back()
        }
    }

    fun makeFolder(name: String) {
        val parent = listing?.path ?: return
        run {
            files().makeFolder(parent, name)
            host.notice = R.string.folder_created
            read(parent)
        }
    }

    /** Puts a path where the person writes: at the Terminal's prompt or in the field over its keys, and in a chat's field as a file its agent is told of. */
    fun insert(fleet: Fleet, path: String) {
        val session = target?.session
        if (session == null || !canInsert || !Shell.safe(path)) {
            problem = R.string.target_changed
            return
        }
        val room = chat
        if (room == null) session.put(Shell.pathForPaste(path)) else room.writing.name(session.near(path))
        fleet.show(host)
    }

    val canAttach get() = online && host.profile.isBridge && target?.selected == true &&
        target.session.agent.editable && !target.session.agent.stale(null)

    fun attach(fleet: Fleet, path: String) {
        if (!canAttach || terminal == null || !Shell.safe(path) || uploaded != path) {
            problem = R.string.target_changed
            return
        }
        val draft = terminal.agent
        val updated = FileReference(path).addTo(draft.text)
        if (updated.toByteArray().size > com.bgnresearch.moonship.bridge.AgentMessage.MAX_BYTES) {
            problem = R.string.attach_long
            return
        }
        draft.change(updated)
        uploaded = null
        fleet.composeFor(terminal)
    }

    /** Opens a text file to be changed, with what is already written in it on this phone. */
    fun edit(fleet: Fleet, file: RemoteFile) {
        run(onError = { problem = fileTrouble(it) }) {
            shelf.ready()
            val draft = shelf.draft(file.path) ?: shelf.one(SourceFile.of(files().revision(file.path)), "")
            closePreview()
            write(fleet, draft)
        }
    }

    /** Begins a text file in the folder in sight: a draft until it is saved. */
    fun create(fleet: Fleet, name: String) {
        val folder = listing?.path ?: return
        val path = folder.trimEnd('/') + "/" + name
        write(fleet, shelf.draft(path) ?: shelf.one(SourceFile.new(path), "").also(shelf::note))
    }

    /** Opens the page of a draft over this one, also with no computer in reach. */
    fun write(fleet: Fleet, draft: ProjectEditor) {
        val page = fleet.panel
        if (terminal != null && (page === this || (page as? ProjectFilesPage)?.looked === this)) fleet.open(ProjectFilesPage(terminal, given = draft))
    }

    fun choose(uri: Uri?, release: () -> Unit = {}) {
        if (uri == null || busy || upload != null) {
            release()
            return
        }
        run(onError = { problem = R.string.failure_read }) {
            try {
                upload = SelectedDocument.read(app, uri, release)
            } finally {
                if (upload == null) release()
            }
        }
    }

    fun cancelUpload() {
        upload?.close()
        upload = null
    }

    private suspend fun transferring(name: String, size: Long?, task: suspend ((Long) -> Unit) -> Unit) {
        val start = FileProgress(name, size)
        transfer = start
        try {
            task { completed ->
                scope.launch {
                    if (transfer != null) transfer = start.copy(completed = completed)
                }
            }
        } catch (cancelled: CancellationException) {
            problem = R.string.file_cancelled
            throw cancelled
        } finally {
            transfer = null
        }
    }

    fun upload(name: String, folder: String?) {
        val doc = upload ?: return
        run(onError = { problem = when (it.failure()) {
            Failure.Conflict -> R.string.file_exists
            Failure.Invalid -> R.string.failure_read
            else -> it.failure().message()
        } }) {
            upload = null
            doc.use {
                transferring(name, doc.size) { progress ->
                    doc.stream(app) { stream ->
                        uploaded = files().upload(stream, doc.size, name, folder, progress)
                    }
                }
            }
            if (folder != null) read(folder)
        }
    }

    fun open(file: RemoteFile, download: Boolean = false) {
        run(onError = { problem = if (it is LinkException) it.failure.message() else R.string.failure_write }) { show(file, download) }
    }

    private suspend fun show(file: RemoteFile, download: Boolean = false) {
        if (!download && (file.size ?: Long.MAX_VALUE) > (32 shl 20)) throw LinkException(Failure.Overflow)
        transferring(file.name, file.size) { progress ->
            val doc = SharedDocument.download(app, files(), file, progress)
            try {
                if (download) prepareExport(doc)
                else {
                    val value = FilePreview.read(file, doc)
                    closePreview()
                    preview = value
                }
            } catch (error: Throwable) {
                doc.close()
                throw error
            }
        }
    }

    fun prepareExport(doc: SharedDocument) {
        export = doc
        launchExport = true
    }

    fun exportTo(uri: Uri?) {
        val doc = export ?: return
        export = null
        if (uri == null) {
            if (preview?.document !== doc) doc.close()
            return
        }
        run(onError = { problem = R.string.failure_write }) {
            try {
                doc.export(app, uri)
                host.notice = R.string.file_saved
            } finally {
                if (preview?.document !== doc) doc.close()
            }
        }
    }

    private fun closePreview() {
        preview?.close()
        preview = null
        problem = null
    }

    override fun close() {
        super.close()
        closePreview()
        cancelUpload()
        export?.close()
        export = null
    }

    companion object {
        /** The file at [path] alone, for a page that is about it. */
        fun of(host: Computer, terminal: Session, path: String) =
            FileBrowser(host, terminal, path.substringBeforeLast('/').ifEmpty { "/" }, null, path.substringAfterLast('/'))
    }
}

/** Those of [drafts] that lie in a [folder] and have no row among the ones [shown] of it. */
internal fun unlisted(drafts: List<ProjectEditor>, folder: String, shown: List<RemoteFile>): List<ProjectEditor> {
    val rows = shown.mapTo(HashSet()) { it.path }
    return drafts.filter { it.folder == folder && it.whole !in rows }
}
