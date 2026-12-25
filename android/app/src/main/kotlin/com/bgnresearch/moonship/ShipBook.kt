package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.annotation.VisibleForTesting
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryLook
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.ShipSeen
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** What comes next for each workspace of one computer, as its last `ship` answer said, and what is done with its changes. The old answer
 * stays until a new one is there; an answer for another connection is dropped. What GitHub said last stays beside the computer's own looks,
 * until GitHub is asked again. Nothing reads while nobody looks. */
internal class ShipBook(private val host: Computer) : ChangesDesk {
    val answers = mutableStateMapOf<String, ShipStatus>()

    /** False once this computer said it has no `ship` (before 0.17). It may have another Moonship by the next connection: there it is asked
     * again, and this holds until it answers. */
    var supported by mutableStateOf<Boolean?>(null)
        private set
    private var refusedOn = NEVER

    /** A look at a workspace: the computer's own is there once [there] is, and then GitHub may be asked. */
    private class Look {
        val there = CompletableDeferred<Unit>()
        var job: Job? = null
    }

    /** The newest look at each workspace, while it is under way. */
    private val looks = HashMap<String, Look>()
    /** The workspaces GitHub is being asked about now, each by its look. */
    private val asking = mutableStateMapOf<String, Look>()
    /** What GitHub said last of each, for the looks at the computer alone. */
    private val seen = HashMap<String, ShipSeen>()
    /** Why GitHub could not be asked of each, until it answers. */
    private val missed = HashMap<String, String>()
    /** When GitHub was asked last, and how far the branch had got by then. */
    private val asked = HashMap<String, Pair<Long, ShipStatus.Place>>()
    /** Why the last look at each did not go. */
    private val failures = mutableStateMapOf<String, Say>()

    /** What is done with each workspace's changes: the step at work, the commit being written. It outlives the page and the connection. */
    private val books = HashMap<String, ChangesBook>()
    /** The repositories of each row that has several, as its Changes shows them. */
    private val several = HashMap<String, Repositories>()
    /** The workspace each Terminal was seen in last. */
    private val homes = HashMap<Int, WorkspaceInfo>()

    fun clear() {
        looks.values.toList().forEach { it.job?.cancel() }
        looks.clear()
        asking.clear()
        seen.clear()
        missed.clear()
        asked.clear()
        failures.clear()
        answers.clear()
        books.values.forEach(ChangesBook::close)
        books.clear()
        several.clear()
        homes.clear()
        supported = null
        refusedOn = NEVER
    }

    /** For tests: act as a computer before 0.17, which has no `ship`. */
    @VisibleForTesting
    internal fun older() {
        answers.clear()
        looks.values.toList().forEach { it.job?.cancel() }
        looks.clear()
        supported = false
        refusedOn = host.connectionId
    }

    /** Reads what comes next for [workspace], and with [github] what GitHub says of its branch: no more than once a minute there, unless
     * something was done ([force]). A look that is under way is let finish where nothing was done since: that of a large repository takes
     * longer than the next one waits to begin. */
    fun read(workspace: String, github: Boolean = false, force: Boolean = false) {
        if (workspace.isEmpty() || !host.interactive || !host.profile.isBridge || supported == false && refusedOn == host.connectionId) return
        val bridge = host.bridge ?: return
        val before = looks[workspace]
        val due = github && (force || SystemClock.elapsedRealtime() - (asked[workspace]?.first ?: NEVER) > MINUTE)
        if (before != null && !force && (!due || workspace in asking)) return
        // A look at the computer alone must not end the question GitHub is being asked: it is asked again with this one.
        val asks = due || workspace in asking
        val look = Look()
        looks[workspace] = look
        if (asks) asking[workspace] = look
        // Whoever waits for the one before waits for this one now.
        before?.job?.cancel()
        val job = host.scope.launch {
            val api = Shipping(::request)
            val local = try {
                api.status(workspace)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // The last answer stays; a page that has none yet says why.
                if (host.bridge === bridge) {
                    failures[workspace] = words(error)
                    several(workspace)?.missed(workspace)
                }
                return@launch
            }
            if (host.bridge !== bridge) return@launch
            failures.remove(workspace)
            supported = local != null
            if (local == null) {
                refusedOn = host.connectionId
                return@launch
            }
            store(workspace, local.with(seen[workspace]).missing(missed[workspace]))
            look.there.complete(Unit)
            // It is asked by itself once commits went or came: what it said was of the branch before them.
            val moved = asked[workspace]?.let { it.second != local.place } == true
            if (!local.refresh || !asks && !moved) return@launch
            asking[workspace] = look
            asked[workspace] = SystemClock.elapsedRealtime() to local.place
            val told = try {
                api.status(workspace, refresh = true)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                null
            }
            if (told == null || host.bridge !== bridge) return@launch
            ShipSeen.of(told, local)?.let { seen[workspace] = it }
            if (told.checked || told.reason.isEmpty()) missed.remove(workspace) else missed[workspace] = told.reason
            store(workspace, told.with(seen[workspace]).missing(missed[workspace]))
        }
        look.job = job
        job.invokeOnCompletion {
            look.there.complete(Unit)
            if (looks[workspace] === look) looks.remove(workspace)
            if (asking[workspace] === look) asking.remove(workspace)
        }
    }

    /** The page of a pull request of [workspace] read that it is [state] by now. Changes and the list look again where they say otherwise. */
    fun saw(workspace: String, number: Long, state: String) {
        books[workspace]?.saw(number, state)
        if (host.board.pull(workspace)?.let { it.number == number && it.state != state } == true) host.board.readPulls(force = true)
    }

    private fun store(workspace: String, status: ShipStatus) {
        answers[workspace] = status
        books[workspace]?.told()
        several(workspace)?.read(workspace, status)
    }

    // What the changes of a workspace need of their computer.

    override val scope get() = host.scope
    override val ready get() = host.interactive
    override val computer get() = host.profile.name
    override fun row(workspace: String) = host.projects.listing.workspaces.holding(workspace)
    override fun several(workspace: String) = if (several.isEmpty()) null else row(workspace)?.takeIf { it.hasSeveral }?.let { several[it.id] }
    override fun ship(workspace: String) = answers[workspace]
    override fun failure(workspace: String) = failures[workspace]
    override fun asksGitHub(workspace: String) = workspace in asking
    override fun list() {
        host.scope.launch { host.projects.refresh() }
    }
    override fun look(workspace: String, github: Boolean, again: Boolean) = read(workspace, github, again)
    override fun retry(workspace: String) {
        read(workspace, force = true)
        if (workspace in looks) failures.remove(workspace)
    }
    override suspend fun looked(workspace: String) {
        while (true) (looks[workspace]?.takeUnless { it.there.isCompleted } ?: return).there.await()
    }
    override fun lose(workspace: String) {
        looks[workspace]?.job?.cancel()
        for (map in listOf(seen, missed, asked)) map.remove(workspace)
        if (answers[workspace]?.git != false) store(workspace, ShipStatus.gone(workspace))
    }
    override fun works(workspace: WorkspaceInfo) = workspace.terminals.any { host.sessions[it]?.signal == Signal.Working }
    override fun words(error: Exception) = Say.theirs(host.wordsOf(error))
    override fun keep(words: WorkWords) = WorkShelf.of(host.app).keep(words)

    /** A step that was begun is taken to its end though the app left the screen meanwhile: hooks or a merge run for minutes, and nobody
     * watches them. */
    override suspend fun request(command: Request): Reply {
        val bridge = host.bridge?.takeIf { host.interactive } ?: throw LinkException(Failure.Offline)
        return bridge.request(command).also { if (host.bridge !== bridge) throw LinkException(Failure.Offline) }
    }

    override fun book(workspace: String): ChangesBook = books.getOrPut(workspace) { ChangesBook(this, workspace, words(item(workspace))) }

    /** What is written on a workspace, or on one repository of several, and was not sent yet. */
    private fun words(on: WorkspaceInfo?): WorkWords {
        if (on == null) return WorkWords()
        return WorkShelf.of(host.app).words(host.id, on, host.projects.listing.workspaces.flatMap { row -> listOf(row) + row.repositories.map(row::alone) })
    }

    /** The repositories of a row by its id, where it has several. One that is not in the list now stays as it was. */
    fun repositories(row: String): Repositories? {
        val item = host.projects.listing.workspaces.firstOrNull { it.id == row } ?: return several[row]
        return if (item.hasSeveral) several.getOrPut(row) { Repositories(this, row, words(item)) } else null
    }

    /** Those of the row that [session] is in. */
    fun repositories(session: Session): Repositories? = home(session)?.let { repositories(it.id) }

    /** What stands for a row where one repository is meant, by its id: the row itself; the chosen one of several; the only one in a folder that has no
     * Git of its own. */
    fun stands(row: WorkspaceInfo): String = repositories(row.id)?.chosen ?: row.repositories.firstOrNull()?.id ?: row.id

    /** What was seen last of all that is in a row, by their ids: of each of its repositories, or of the only one. */
    fun looksOf(row: WorkspaceInfo): Map<String, RepositoryLook> = repositories(row.id)?.let { several ->
        several.all.mapNotNull { one -> several.looks[one.id]?.let { one.id to it } }.toMap()
    } ?: stands(row).let { id -> answers[id]?.let { mapOf(id to RepositoryLook.of(it)) }.orEmpty() }

    /** The computer told its list. */
    fun listed() = several.values.toList().forEach(Repositories::listed)

    /** The changes of the workspace [session] works in, of several repositories those of the chosen one; of its folder where the computer names no
     * workspace. */
    fun changes(session: Session): ChangesBook {
        val home = home(session)?.let { it.part(stands(it)) }
        val folder = if (session.raw) "raw ${session.id}" else session.facts.folder.ifEmpty { session.workspaceFolder }
        val key = home?.id ?: folder
        books[key]?.let { return it }
        // Opened before the computer had named the workspace: the page goes on with what it read. A folder elsewhere, where the tab only is by
        // now, is another page's.
        val own = home != null && (folder == home.folder || folder.startsWith(home.folder + "/"))
        val words = words(home)
        val left = if (own) books.remove(folder) else null
        val book = left?.also { it.moves(key, words) } ?: ChangesBook(this, home?.id.orEmpty(), words)
        books[key] = book
        return book
    }

    /** The computer takes no step of Changes for the folder of this Terminal: its Moonship is older than those (0.16), or it counts the folder to
     * no workspace. */
    fun takesNone(session: Session) =
        !session.raw && (supported == false || host.projects.read && host.projects.listing.workspace(session.id)?.id.isNullOrEmpty())

    /** The workspace a Terminal is in. One that is closed, or that the computer has not told again yet after it was reached anew, stays with
     * the workspace it was in: so do a page and the words in it. */
    private fun home(session: Session): WorkspaceInfo? {
        val row = host.projects.listing.workspace(session.id)
        if (row == null || !host.projects.read) return homes[session.id]
        if (row.id.isEmpty()) return null
        homes[session.id] = row
        return row
    }

    /** The workspace was deleted here: what was written on it and on each of its repositories goes with it. */
    fun forget(row: WorkspaceInfo) {
        several.remove(row.id)
        for (id in row.ids) {
            books.remove(id)?.close()
            answers.remove(id)
            WorkShelf.of(host.app).forget(host.id, id)
        }
    }

    /** Whether something was written on it, or on one of its repositories, and not sent. */
    fun holds(row: WorkspaceInfo): Boolean = row.ids.any { WorkShelf.of(host.app).holds(host.id, it) }

    private companion object {
        const val MINUTE = 60_000L
        const val NEVER = Long.MIN_VALUE / 2
    }
}
