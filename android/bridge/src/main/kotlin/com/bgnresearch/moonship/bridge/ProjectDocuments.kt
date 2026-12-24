package com.bgnresearch.moonship.bridge

import java.io.IOException
import java.nio.charset.CharacterCodingException
import java.util.Collections
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

/** Wire order is fixed by review/files.rs. Never include a filename, a
 * response body or draft text in exception messages or diagnostic output. */
enum class DocumentIssue {
    Changed, Unsupported, Large, ProjectSize, Access, Conflict, Unknown, Busy, Offline, Update, Protected, Mixed,
}

class DocumentException(val issue: DocumentIssue) : IOException(issue.name)

/** A membership proof is scoped to one terminal and one exact checkout.
 * These snapshots do not retain a connection, credential or callback. */
class ProjectCatalog internal constructor(
    internal val greeting: Greeting,
    internal val terminal: Int,
    internal val folder: String,
    val root: String,
    val project: String,
    val git: Boolean,
    val paths: List<String>,
) {
    operator fun contains(path: String): Boolean {
        if (path.length > MAX_PATH) return false
        val value = path.encodeToByteArray()
        var start = 0
        var end = paths.size
        while (start < end) {
            val middle = (start + end) ushr 1
            if (paths[middle].encodeToByteArray().before(value)) start = middle + 1 else end = middle
        }
        return start < paths.size && paths[start] == path
    }
}

class ProjectDocument internal constructor(
    internal val greeting: Greeting,
    internal val terminal: Int,
    internal val folder: String,
    val project: String,
    val root: String,
    val path: String,
    val revision: String,
    val editable: Boolean,
    val crlf: Boolean,
    val text: String,
) {
    fun matches(catalog: ProjectCatalog): Boolean = catalog.greeting == greeting &&
        catalog.terminal == terminal && catalog.folder == folder &&
        catalog.project == project && catalog.root == root
}

private const val MAX_PATH = 4096
private const val MAX_COUNT = 100_000
private const val MAX_NAMES = 8 * MIB
private const val CATALOG_LIMIT = MAX_NAMES + 4 * MAX_COUNT + 8192
private const val DOCUMENT_LIMIT = ProjectDocuments.MAX_TEXT + 8192
private val listedHidden = setOf(
    ".github", ".gitignore", ".gitattributes", ".editorconfig", ".gitmodules", ".env.example",
)

private fun Char.hiddenControl() = isISOControl() || this in '\u202a'..'\u202e' || this in '\u2066'..'\u2069'
private fun String.validName() = none { it.hiddenControl() } && split('/').all {
    it.isNotEmpty() && (!it.startsWith('.') || it in listedHidden)
}

private fun ByteArray.before(other: ByteArray): Boolean {
    // Rust orders UTF-8 filenames by byte. UTF-16 would sort e.g. U+1F600 before U+E000.
    for (i in 0 until minOf(size, other.size)) {
        val a = this[i].toInt() and 255
        val b = other[i].toInt() and 255
        if (a != b) return a < b
    }
    return size < other.size
}

private fun readable(text: String) = text.none { it.isISOControl() && it != '\t' && it != '\n' }

/** Each call opens its own read-once mux stream. On obsolete hosts an
 * unsupported request closes that stream, leaving all terminal subscriptions
 * alone. A save has exactly one delivery attempt, even if the reply is lost. */
class ProjectDocuments internal constructor(
    private val greeting: Greeting,
    private val terminal: Int,
    private val folder: String,
    private val folderKey: ByteArray,
    private val send: suspend (Request) -> Reply,
) {
    companion object {
        const val MAX_TEXT = MIB / 2

        /** The host restores CRLF and the original BOM when applicable.
         * Only the host knows if the extra three BOM bytes fit on disk. */
        fun check(text: String, crlf: Boolean): DocumentIssue? {
            if (text.length > MAX_TEXT) return DocumentIssue.Large
            if (!readable(text)) return DocumentIssue.Unsupported
            val bytes = try {
                text.encodeToByteArray(throwOnInvalidSequence = true).size
            } catch (_: CharacterCodingException) {
                return DocumentIssue.Unsupported
            }
            val size = if (crlf) bytes + text.count { it == '\n' } else bytes
            return DocumentIssue.Large.takeIf { size > MAX_TEXT }
        }
    }

    suspend fun catalog(): ProjectCatalog = perform(CATALOG_LIMIT, 0, 1, {}) {
        val root = absolute(MAX_PATH)
        verify(root.none { it.hiddenControl() } && (root == "/" || root.validFolder()))
        val project = reviewKey()
        val git = flag()
        // One that is asked for by its id has no Terminal in its folder: the computer says which that is.
        verify(terminal == 0 || folder == root || (git && (root == "/" || folder.startsWith("$root/"))))
        val count = count(MAX_COUNT, 5)
        val paths = ArrayList<String>(count)
        var names = 0
        var prior: ByteArray? = null
        repeat(count) {
            if (it % 512 == 0) currentCoroutineContext().ensureActive()
            val bytes = blob(MAX_PATH)
            names += bytes.size + 1
            verify(names <= MAX_NAMES && prior?.before(bytes) != false)
            val path = validated { bytes.decodeToString(throwOnInvalidSequence = true) }
            verify(path.validName() && (git || (!path.startsWith('.') && '/' !in path)))
            paths.add(path)
            prior = bytes
        }
        ProjectCatalog(greeting, terminal, folder, root, project, git, Collections.unmodifiableList(paths))
    }

    private fun String.validFolder() = substring(1).split('/').none { it.isEmpty() || it == "." || it == ".." }

    suspend fun open(catalog: ProjectCatalog, path: String): ProjectDocument {
        return perform(DOCUMENT_LIMIT, 1, 2, {
            if (greeting != catalog.greeting || terminal != catalog.terminal || folder != catalog.folder || path !in catalog)
                throw DocumentException(DocumentIssue.Changed)
            blob(catalog.project.fromBase64())
            string(path)
        }) { readDocument(catalog.root, catalog.project, path) }
    }

    private fun Writer.source(original: ProjectDocument) {
        if (greeting != original.greeting || terminal != original.terminal || folder != original.folder)
            throw DocumentException(DocumentIssue.Changed)
        blob(original.project.fromBase64())
        string(original.path)
    }

    /** Read the original checkout and path after a disconnect or conflict.
     * The server checks membership again. No path search or silent rebasing. */
    suspend fun check(original: ProjectDocument): ProjectDocument =
        perform(DOCUMENT_LIMIT, 1, 2, { source(original) }) {
            readDocument(original.root, original.project, original.path)
        }

    suspend fun save(original: ProjectDocument, text: String): ProjectDocument {
        return perform(DOCUMENT_LIMIT, 2, 2, {
            source(original)
            if (!original.editable) throw DocumentException(DocumentIssue.Protected)
            check(text, original.crlf)?.let { throw DocumentException(it) }
            blob(original.revision.fromBase64())
            string(text)
        }) {
            val saved = readDocument(original.root, original.project, original.path)
            verify(saved.text == text)
            saved
        }
    }

    private fun Reader.readDocument(root: String, project: String, path: String): ProjectDocument {
        val received = string(MAX_PATH)
        verify(received == path && received.validName())
        val revision = reviewKey()
        val flags = int()
        verify(flags in 0..3)
        val body = string(MAX_TEXT)
        verify(readable(body))
        return ProjectDocument(greeting, terminal, folder, project, root, path, revision, flags and 1 != 0, flags and 2 != 0, body)
    }

    private suspend fun <T> perform(
        limit: Int,
        operation: Int,
        expected: Int,
        payload: Writer.() -> Unit,
        decode: suspend Reader.() -> T,
    ): T {
        val request = withContext(Dispatchers.Default) {
            Request.command(47, terminal, projectLimit = limit, projectGreeting = greeting) {
                blob(folderKey)
                int(operation)
                payload()
            }
        }
        val saving = operation == 2
        try {
            val result = send(request) as? Reply.Project ?: throw LinkException(Failure.Invalid)
            return withContext(Dispatchers.Default) {
                verify(result.data.size <= limit)
                val reader = Reader(result.data)
                val kind = reader.byte()
                if (kind == 0) {
                    val code = reader.int()
                    reader.finish()
                    verify(code in DocumentIssue.entries.indices)
                    throw DocumentException(DocumentIssue.entries[code])
                }
                verify(kind == expected)
                val value = reader.decode()
                reader.finish()
                value
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: DocumentException) {
            throw error
        } catch (error: Exception) {
            val failure = (error as? LinkException)?.failure
            throw DocumentException(when {
                saving -> DocumentIssue.Unknown
                failure == Failure.Offline || failure == Failure.Timeout -> DocumentIssue.Offline
                else -> DocumentIssue.Update
            })
        }
    }
}
