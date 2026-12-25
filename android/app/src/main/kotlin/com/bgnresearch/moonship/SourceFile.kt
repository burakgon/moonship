package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.DocumentException
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectDocument
import com.bgnresearch.moonship.bridge.ProjectDocuments
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.RemoteRevision
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import java.io.IOException
import java.nio.charset.CharacterCodingException
import kotlinx.coroutines.CancellationException

/** Normalize one consistent newline style for the IME, keeping mixed endings
 * untouched. A BOM, CRLF and the final newline survive a round trip. */
internal class SourceText(bytes: ByteArray) {
    private val bom: Boolean
    private val ending: String
    val text: String
    val crlf get() = ending == "\r\n"

    init {
        if (bytes.size > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        val value = try {
            bytes.decodeToString(throwOnInvalidSequence = true)
        } catch (_: CharacterCodingException) {
            throw LinkException(Failure.CannotRead)
        }
        if ('\u0000' in value) throw LinkException(Failure.CannotRead)
        bom = value.startsWith('\ufeff')
        val original = value.removePrefix("\ufeff")
        val rest = original.replace("\r\n", "")
        ending = when {
            '\n' !in rest && '\r' !in rest && rest.length != original.length -> "\r\n"
            '\r' in original && '\n' !in original -> "\r"
            else -> "\n"
        }
        text = if (ending == "\n") original else original.replace(ending, "\n")
    }

    fun encode(text: String): ByteArray {
        if (text.length > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        if ('\u0000' in text) throw LinkException(Failure.CannotRead)
        val value = if (ending == "\n") text else text.replace("\r\n", "\n").replace("\n", ending)
        val bytes = try {
            (if (bom) "\ufeff$value" else value).encodeToByteArray(throwOnInvalidSequence = true)
        } catch (_: CharacterCodingException) {
            throw LinkException(Failure.CannotRead)
        }
        if (bytes.size > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        return bytes
    }
}

/** A text file as it was last read on its computer, and the way it was read, which is the way it is written back. */
internal class SourceFile(
    /** From the project's folder, or the whole path of a file outside one. */
    val path: String,
    val text: String,
    /** Another one after every write on the computer. Empty while the file is not there yet. */
    val revision: String,
    val hand: Hand,
    val editable: Boolean = true,
    val crlf: Boolean = false,
) {
    sealed interface Hand {
        /** Through Moonship there. [place] is where it was asked for. */
        class Project(val document: ProjectDocument, val place: FilePlace) : Hand
        /** Over the file channel. */
        class Channel(val revision: RemoteRevision, val source: SourceText) : Hand
        /** Read before the app was last closed: to be read again first. */
        data object Kept : Hand
        /** Not on the computer yet. */
        data object None : Hand
    }

    constructor(document: ProjectDocument, place: FilePlace) :
        this(document.path, document.text, document.revision, Hand.Project(document, place), document.editable, document.crlf)

    val isNew get() = revision.isEmpty()

    /** [text] as the file's own bytes: its line endings, and its mark. */
    fun bytes(text: String): ByteArray = ((hand as? Hand.Channel)?.source ?: SourceText(if (crlf) CRLF else LF)).encode(text)

    companion object {
        private val LF = byteArrayOf()
        private val CRLF = "\r\n".encodeToByteArray()

        /** One that is still to be written there. */
        fun new(path: String) = SourceFile(path, "", "", Hand.None)

        /** One that was read over the file channel. */
        fun of(read: RemoteRevision, path: String = read.file.path): SourceFile {
            val source = SourceText(read.bytes())
            return SourceFile(path, source.text, read.digest, Hand.Channel(read, source), crlf = source.crlf)
        }
    }
}

/** The whole path of a file on its computer: [path] from the project's folder [root], or whole itself where there is none. */
internal fun wholePath(root: String, path: String) = if (root.isEmpty() || path.startsWith('/')) path else root.trimEnd('/') + "/" + path

/** The computer holds the file no more, deleted there or moved, or never did. */
internal class SourceGone : IOException()

/** Where a draft's file is read and written. */
internal interface SourceDesk {
    /** Whether the computer can be asked now. */
    val open: Boolean

    /** Whether the way the file was read still leads to it. */
    fun holds(file: SourceFile): Boolean

    /** The file as it is there now. */
    suspend fun read(draft: ProjectEditor): SourceFile

    /** Writes over exactly what was read, [DocumentIssue.Conflict] where that is no longer there, and [DocumentIssue.Unknown] where no answer came. */
    suspend fun write(text: String, over: SourceFile, of: ProjectEditor): SourceFile

    /** Writes a new file into a [folder], never over one that is there. Its whole path. */
    suspend fun copy(bytes: ByteArray, name: String, folder: String): String
}

/** The project's files at [of] as this Terminal asks for them, for as long as [holds]. */
internal fun Session.documents(of: FilePlace, holds: () -> Boolean): ProjectDocuments {
    val greeting = host.profile.greeting ?: throw DocumentException(DocumentIssue.Changed)
    val send: suspend (Request) -> Reply = { command ->
        if (!holds()) throw DocumentException(DocumentIssue.Changed)
        host.request(command)
    }
    return (if (of.repository == null) Project(id, of.folder, send) else Project(of.repository.id, of.folder, send)).documents(greeting)
}

/** A Terminal's computer: its project's files go through Moonship there, every other over the file channel, and so does all once the Terminal is closed. */
internal class TerminalDesk(private val terminal: Session) : SourceDesk {
    private val host = terminal.host
    private val stands get() = !terminal.raw && !terminal.closing && !terminal.ended && host.sessions[terminal.id] === terminal && host.profile.greeting != null

    override val open get() = host.interactive

    override fun holds(file: SourceFile) = when (file.hand) {
        is SourceFile.Hand.Project -> stands
        is SourceFile.Hand.Channel -> host.canUseFiles
        SourceFile.Hand.Kept -> false
        SourceFile.Hand.None -> true
    }

    override suspend fun read(draft: ProjectEditor): SourceFile {
        if (!open) throw DocumentException(DocumentIssue.Offline)
        inProject(draft)?.let { return it }
        if (!open) throw DocumentException(DocumentIssue.Offline)
        if (!host.canUseFiles) throw DocumentException(DocumentIssue.Access)
        return try {
            SourceFile.of(host.files().revision(draft.whole), draft.path)
        } catch (error: LinkException) {
            if (error.failure == Failure.NotFound) throw SourceGone()
            throw DocumentException(issue(error.failure, sent = false) ?: throw error)
        }
    }

    /** The file through the project of the Terminal's folder, or through the repository of it that the file is in; none where that is another project, or lists
     * the file no more. */
    private suspend fun inProject(draft: ProjectEditor): SourceFile? {
        if (draft.root.isEmpty() || !stands) return null
        try {
            (draft.file.hand as? SourceFile.Hand.Project)?.let { hand ->
                try {
                    return SourceFile(documents(hand.place).check(hand.document), hand.place)
                } catch (error: DocumentException) {
                    if (error.issue != DocumentIssue.Changed) throw error
                }
            }
            // In another repository of the project than the Terminal's folder.
            val beside = terminal.repositories.firstOrNull { it.folder == draft.root }?.beyond(terminal)
            val place = FilePlace(beside?.folder ?: terminal.facts.folder, beside)
            val files = documents(place)
            val listed = files.catalog()
            if (listed.root != draft.root || draft.path !in listed) return null
            return SourceFile(files.open(listed, draft.path), place)
        } catch (error: DocumentException) {
            if (error.issue == DocumentIssue.Busy || error.issue == DocumentIssue.Offline) throw error
            return null
        }
    }

    private fun documents(of: FilePlace) = terminal.documents(of) { stands && open }

    override suspend fun write(text: String, over: SourceFile, of: ProjectEditor): SourceFile {
        if (!open) throw DocumentException(DocumentIssue.Offline)
        return when (val hand = over.hand) {
            is SourceFile.Hand.Project -> try {
                SourceFile(documents(hand.place).save(hand.document, text), hand.place)
            } catch (error: DocumentException) {
                // Of a file that is gone there Moonship says, too, that it holds no text.
                val there = error.issue == DocumentIssue.Unsupported && ProjectDocuments.check(text, over.crlf) == null
                throw if (there) DocumentException(DocumentIssue.Conflict) else error
            }
            is SourceFile.Hand.Channel -> sent(of, over, text) { replace(hand.revision, it) }
            // An upload never writes over a file: one that took the name meanwhile is shown, as any other version there.
            SourceFile.Hand.None -> sent(of, over, text) { upload(it, of.name, of.folder) }
            SourceFile.Hand.Kept -> throw DocumentException(DocumentIssue.Changed)
        }
    }

    override suspend fun copy(bytes: ByteArray, name: String, folder: String): String {
        if (!open) throw DocumentException(DocumentIssue.Offline)
        if (!host.canUseFiles) throw DocumentException(DocumentIssue.Access)
        return host.files().upload(bytes, name, folder)
    }

    /** Sends over the file channel, then reads what is there: the next save's ground. */
    private suspend fun sent(draft: ProjectEditor, over: SourceFile, text: String, send: suspend RemoteFiles.(ByteArray) -> Unit): SourceFile {
        if (!host.canUseFiles) throw DocumentException(DocumentIssue.Protected)
        val files = host.files()
        try {
            files.send(over.bytes(text))
        } catch (error: LinkException) {
            // Deleted there meanwhile, or moved.
            if (error.failure == Failure.NotFound && !over.isNew) throw SourceGone()
            throw DocumentException(issue(error.failure, sent = true) ?: throw error)
        }
        return try {
            SourceFile.of(files.revision(draft.whole), draft.path)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            throw DocumentException(DocumentIssue.Unknown)
        }
    }

    private fun issue(failure: Failure, sent: Boolean): DocumentIssue? = when {
        failure.retryable -> if (sent) DocumentIssue.Unknown else DocumentIssue.Offline
        failure == Failure.FileChanged || failure == Failure.Conflict -> if (sent) DocumentIssue.Conflict else DocumentIssue.Busy
        failure == Failure.Overflow -> DocumentIssue.Large
        failure == Failure.CannotRead -> DocumentIssue.Unsupported
        failure == Failure.Denied || failure == Failure.Unsupported -> if (sent) DocumentIssue.Protected else DocumentIssue.Access
        failure == Failure.Identity -> DocumentIssue.Changed
        else -> null
    }
}
