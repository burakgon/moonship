package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.lang.ref.WeakReference
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Whose file a draft is of: the computer as it was verified. Its name and its address alone bring no draft back. */
internal data class FileOwner(val computer: String, val user: String, val installation: String?, val keys: List<String>) {
    fun matches(profile: Profile) = computer == profile.id && user == profile.endpoint.user &&
        (installation != null && installation == profile.installation || keys.any { it in profile.endpoint.fingerprints })

    companion object {
        fun of(profile: Profile): FileOwner? = FileOwner(profile.id, profile.endpoint.user, profile.installation, profile.endpoint.fingerprints)
            .takeIf { it.installation != null || it.keys.isNotEmpty() }
    }
}

/** A draft as it is kept on this device: what was written, and the text it began from, so that it opens and is compared with no computer in reach. */
internal data class KeptFile(
    val id: String, val owner: FileOwner, val root: String, val path: String,
    /** Nothing for a file that is not on the computer yet. */
    val base: String?,
    val revision: String, val crlf: Boolean, val text: String, val caret: Int, val date: Long,
) {
    val whole get() = wholePath(root, path)

    fun storage(): String = JSONObject().put("id", id).put("computer", owner.computer).put("user", owner.user).put("installation", owner.installation)
        .put("keys", JSONArray(owner.keys)).put("root", root).put("path", path).put("base", base).put("revision", revision).put("crlf", crlf)
        .put("text", text).put("caret", caret).put("date", date).toString()

    override fun toString() = "KeptFile(redacted)"

    companion object {
        fun restored(json: String): KeptFile {
            val row = JSONObject(json)
            val keys = row.getJSONArray("keys")
            val owner = FileOwner(row.getString("computer"), row.getString("user"), if (row.isNull("installation")) null else row.getString("installation"),
                List(keys.length()) { keys.getString(it) })
            return KeptFile(row.getString("id"), owner, row.getString("root"), row.getString("path"), if (row.isNull("base")) null else row.getString("base"),
                row.getString("revision"), row.getBoolean("crlf"), row.getString("text"), row.getInt("caret"), row.getLong("date"))
        }
    }
}

/** Records that lie sealed on this device, each under a name of its own. */
interface Sealed {
    /** The names that begin so. */
    suspend fun names(start: String): List<String>
    suspend fun read(name: String): String?
    suspend fun write(name: String, content: String?)
}

/** Drafts of files, each sealed in a record of its own under a key only this device has, and out of its backups. What was typed may be the only copy:
 * nothing here goes by itself. A draft leaves when it is saved or discarded, or with its computer. */
internal class FileArchive(private val vault: Sealed) {
    private val lock = Mutex()
    private val revisions = HashMap<String, Long>()
    private val forgotten = HashSet<String>()

    private fun start(computer: String) = "file-$computer-"
    private fun name(id: String, computer: String) = start(computer) + id

    /** A computer's drafts, the last written first. One that cannot be opened stays where it is, and holds none of the others back. */
    suspend fun drafts(of: String): List<KeptFile> = lock.withLock {
        vault.names(start(of)).mapNotNull { name ->
            try {
                val sealed = vault.read(name) ?: return@mapNotNull null
                withContext(Dispatchers.Default) { KeptFile.restored(sealed) }.takeIf { it.owner.computer == of && name(it.id, of) == name }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                null
            }
        }.sortedByDescending { it.date }
    }

    /** [revision] grows with every change: one that comes late changes nothing. */
    suspend fun store(draft: KeptFile, revision: Long) = lock.withLock {
        val computer = draft.owner.computer
        if (revision <= (revisions[draft.id] ?: 0) || computer in forgotten) return@withLock
        vault.write(name(draft.id, computer), withContext(Dispatchers.Default) { draft.storage() })
        revisions[draft.id] = revision
    }

    suspend fun remove(id: String, of: String, revision: Long) = lock.withLock {
        if (revision <= (revisions[id] ?: 0)) return@withLock
        vault.write(name(id, of), null)
        revisions[id] = revision
    }

    /** The computer was removed, its drafts with it. */
    suspend fun forget(computer: String) = lock.withLock {
        forgotten += computer
        for (name in vault.names(start(computer))) vault.write(name, null)
    }
}

/** A computer's files that are being written on this device: one draft for a file, whichever tab, page or window it was opened in. It outlives all of these, the
 * connection and the app. */
internal class FileShelf(private val computer: String, private val archive: FileArchive, internal val scope: CoroutineScope) {
    private val rows = mutableStateListOf<ProjectEditor>()

    /** The last written first. */
    val drafts: List<ProjectEditor> get() = rows

    /** What is written is only in memory now. */
    var unsafe by mutableStateOf(false)
        private set

    /** Another one with every file that was written on the computer: what lists its folder reads that again. */
    var writes by mutableIntStateOf(0)
        private set
    private var owner: FileOwner? = null
    private var read = false
    private var reading: Deferred<Unit>? = null
    private val waits = HashMap<String, Job>()

    /** Those this device could not keep the last time: they are tried again. */
    private val unkept = HashSet<String>()
    private var revision = 0L

    /** The files open now, written in or not. */
    private val live = ArrayList<WeakReference<ProjectEditor>>()

    /** Brings back what was kept before the app was last closed, once. What cannot be read now is read the next time. */
    fun open(profile: Profile) {
        owner = FileOwner.of(profile) ?: owner
        if (owner == null || read || reading?.isActive == true) return
        reading = scope.async {
            try {
                for (kept in archive.drafts(computer)) if (kept.owner.matches(profile) && draft(kept.whole) == null)
                    rows += ProjectEditor(kept, scope).also { it.shelf = this@FileShelf }
                rows.sortByDescending { it.written }
                read = true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {}
        }
    }

    /** Returns once what was kept is here again: until then nobody knows whether a file has a draft. */
    suspend fun ready() { reading?.await() }

    /** The file at a whole path, where it is being written or is open now. */
    fun draft(whole: String): ProjectEditor? = rows.firstOrNull { it.whole == whole } ?: live.firstNotNullOfOrNull { one -> one.get()?.takeIf { it.whole == whole } }

    /** The one draft of a [file] that was just read: the one open already, in another tab or window, which takes in what was read; else a new one. */
    fun one(file: SourceFile, root: String, line: Int? = null): ProjectEditor {
        val next = ProjectEditor(file, root, scope, line ?: 1)
        val there = draft(next.whole)
        if (there != null) {
            if (!file.isNew && !there.saving) there.meet(file)
            if (line != null) there.draft.goto(line)
            return there
        }
        next.shelf = this
        live.removeAll { it.get() == null }
        live += WeakReference(next)
        return next
    }

    /** The drafts of files in a [folder], and in those under it. */
    fun under(folder: String): List<ProjectEditor> = drafts.filter { it.whole.startsWith(folder.trimEnd('/') + "/") }

    /** Every change of a draft comes here: it is kept within a moment, also while the typing goes on, and goes once nothing of it differs from the computer's
     * file. */
    fun note(draft: ProjectEditor) {
        if (!draft.changed) return drop(draft)
        if (rows.firstOrNull() !== draft) {
            rows.remove(draft)
            rows.add(0, draft)
        }
        if (draft.id in waits) return
        waits[draft.id] = scope.launch {
            delay(PAUSE)
            waits.remove(draft.id)
            keep(draft)
        }
    }

    /** It was saved, or discarded: nothing of it stays here. */
    fun drop(draft: ProjectEditor) {
        waits.remove(draft.id)?.cancel()
        if (!rows.remove(draft)) return
        val now = ++revision
        run(draft.id) { archive.remove(draft.id, computer, now) }
    }

    /** Keeps at once what still waits for its pause: the page is left, or the app. */
    fun flush() {
        val late = rows.filter { it.id in waits || it.id in unkept }
        waits.values.forEach(Job::cancel)
        waits.clear()
        late.forEach(::keep)
    }

    /** A file was written there. */
    fun wrote() { writes++ }

    private fun keep(draft: ProjectEditor) {
        val kept = draft.kept(owner ?: return)
        val now = ++revision
        run(draft.id) { archive.store(kept, now) }
    }

    private fun run(id: String, work: suspend () -> Unit) {
        scope.launch {
            try {
                work()
                unkept -= id
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                unkept += id
            }
            unsafe = unkept.isNotEmpty()
        }
    }

    /** The computer was removed. */
    fun empty() {
        waits.values.forEach(Job::cancel)
        waits.clear()
        for (draft in rows) draft.shelf = null
        rows.clear()
    }

    private companion object { const val PAUSE = 500L }
}

/** What is written on this device in files of this computer. */
internal val Computer.shelf: FileShelf get() = app.shelf(id)
