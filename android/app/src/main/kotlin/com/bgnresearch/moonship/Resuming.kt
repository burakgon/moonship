package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Where a computer's conversations belong: the folders of the project in [front], which is given by its name, and the projects of its
 * workspaces. */
internal class Belongs(private val here: List<String>, private val projects: List<Pair<String, String>>, val front: String? = null) {
    /** Of the project in front: in its root, one of its workspaces' folders, or below one of them. */
    fun here(folder: String) = here.any(folder::within)

    /** The project of the workspace nearest above it; else the folder's own last name. */
    fun project(folder: String) = projects.filter { folder.within(it.first) }.maxByOrNull { it.first.length }?.second
        ?: folder.trimEnd('/').substringAfterLast('/').ifEmpty { folder }

    companion object {
        fun of(listing: ProjectListing, front: WorkspaceInfo?): Belongs {
            val rows = listing.workspaces
            val here = front?.let { rows.filter { row -> row.root == it.root }.map { row -> row.folder } + it.root }.orEmpty()
            return Belongs(here, rows.flatMap { listOf(it.folder to it.project, it.root to it.project) }, front?.project)
        }
    }
}

private fun String.within(folder: String) = this == folder || startsWith(folder.trimEnd('/') + "/")

/** What the sheet shows: those of the project in front, then the others, each newest first as the computer told them. */
internal class Shelf(val here: List<Conversation>, val other: List<Conversation>) {
    val empty get() = here.isEmpty() && other.isEmpty()
}

/** Those that have every word typed in their title, agent, project or folder, found as the app finds words. */
internal fun shelf(rows: List<Conversation>, belongs: Belongs, typed: String): Shelf {
    val search = ClientSearch(typed)
    val found = rows.filter { search.score(it.title, "${it.label} ${belongs.project(it.folder)} ${it.folder}") != null }
    val (here, other) = found.partition { belongs.here(it.folder) }
    return Shelf(here, other)
}

/** The last conversations of [project] that rest, newest first: one that is open stands in the list already, and one that runs elsewhere is not begun twice. */
internal fun resting(rows: List<Conversation>, listing: ProjectListing, project: WorkspaceInfo): List<Conversation> {
    val belongs = Belongs.of(listing, project)
    return rows.filter { it.terminal == null && !it.elsewhere && belongs.here(it.folder) }.take(20)
}

/** Those that [agent] can go on with in [folder] in the place of a chat in which nothing was said yet (0.55), newest first: none that is open, runs elsewhere or went on
 * as another since. [whole]: what is under that folder is of it too, as in a project's. */
internal fun instead(rows: List<Conversation>, agent: AgentProgram?, folder: String, whole: Boolean, most: Int = 6): List<Conversation> =
    if (agent == null || !folder.startsWith('/')) emptyList()
    else rows.filter {
        it.chat && it.terminal == null && !it.elsewhere && it.wentOn == null && ChatStart.agent(null, it.agent) == agent && (it.folder == folder || whole && it.folder.within(folder))
    }.take(most)

/** At the foot of the list: a few that match what is typed there, newest first. */
internal fun inSearch(rows: List<Conversation>, listing: ProjectListing, typed: String): List<Conversation> =
    if (typed.isBlank()) emptyList() else shelf(rows, Belongs.of(listing, null), typed).other.take(4)

/** How long ago a conversation was used, in a row's shortest words. */
internal enum class Ago(val words: Int) {
    Now(R.string.ago_now), Minutes(R.string.ago_minutes), Hours(R.string.ago_hours), Days(R.string.ago_days),
    Weeks(R.string.ago_weeks), Years(R.string.ago_years),
}

/** The computer's clock against the phone's: one ahead of it says now. */
internal fun ago(now: Long, used: Long): Pair<Ago, Long> {
    val minutes = (now - used).coerceAtLeast(0) / 60_000
    return when {
        minutes < 1 -> Ago.Now to 0L
        minutes < 60 -> Ago.Minutes to minutes
        minutes < 1_440 -> Ago.Hours to minutes / 60
        minutes < 10_080 -> Ago.Days to minutes / 1_440
        minutes < 525_600 -> Ago.Weeks to minutes / 10_080
        else -> Ago.Years to minutes / 525_600
    }
}

/** What a press on a conversation does. */
internal sealed interface Press {
    /** Open in a tab here: that tab comes to the front, nothing starts. */
    data class Show(val terminal: Int) : Press
    /** It runs outside Moonship: said so, nothing starts. */
    data object Elsewhere : Press
    /** It goes on, as a chat or in a Terminal. */
    data class Resume(val chat: Boolean) : Press
}

/** As a chat where the computer says it can, unless a Terminal is asked for. [shown] tells a Terminal the phone has. */
internal fun Conversation.press(shown: (Int) -> Boolean, chat: Boolean? = null): Press {
    val open = terminal
    return when {
        open != null && shown(open) -> Press.Show(open)
        elsewhere -> Press.Elsewhere
        else -> Press.Resume(this.chat && chat != false)
    }
}

/** What a long press offers: as a chat (true), in a Terminal (false). A press goes on with it as a chat where it can be one, so only
 * the Terminal is left to be asked for; one that goes on in a Terminal anyway, is only a chat, is open or runs elsewhere offers nothing. */
internal val Conversation.offers: List<Boolean> get() = if (chat && !journal && terminal == null && !elsewhere) listOf(false) else emptyList()

/** What is said in the engine's words when a running one is pressed (`conversations::RUNNING`). */
internal const val RUNNING = "This conversation is running outside Moonship. Resume it once it has ended there."

/** Why it did not go on, or was not read: the computer's own sentence (said in the phone's language), or the app's. */
internal sealed interface ResumeNote {
    data class Said(val words: String) : ResumeNote
    data class Own(val words: Int) : ResumeNote
}

private fun Exception.told() = (this as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
    ?.takeIf(String::isNotBlank)?.let { ResumeNote.Said(visibleText(it.take(512))) }

/** The computer's refusal; where no answer came, to look before trying again: a resume is never sent twice. */
internal fun Exception.refusal(): ResumeNote = told() ?: ResumeNote.Own(R.string.resume_check)

internal fun Exception.unread(): ResumeNote = told() ?: ResumeNote.Own(R.string.resume_unread)

/** One computer's conversations, as it last told them on this connection, and the one going on now. */
internal class ConversationBook(private val host: Computer) {
    private var told by mutableStateOf<List<Conversation>?>(null)
    private var link by mutableLongStateOf(-1L)
    private var readAt = 0L
    private var serial = 0
    private var asking by mutableStateOf(false)
    /** The connection on which asking last failed: not asked again on it but by the person. */
    private var failedOn by mutableLongStateOf(-1L)
    var reading by mutableStateOf(false)
        private set
    var unread by mutableStateOf<ResumeNote?>(null)
        private set
    var opening by mutableStateOf<Conversation?>(null)
        private set

    /** Where the computer does not tell of them, nothing of this is shown. */
    val able get() = host.profile.isBridge && host.interactive && host.projects.listing.conversations
    val rows get() = told.takeIf { link == host.connectionId }

    /** Nothing told on this connection and nothing asked, as when the computer is back: an open sheet asks. */
    val untold get() = able && rows == null && !asking && failedOn != host.connectionId

    /** They are on their way: neither come nor refused. */
    val awaited get() = able && rows == null && (asking || untold)

    /** Asks the computer again: [quiet]ly for the list, with no waiting sign and no note there. */
    fun read(quiet: Boolean = false) {
        if (!able || quiet && asking) return
        val ticket = ++serial
        val connection = host.connectionId
        asking = true
        if (!quiet) {
            reading = true
            unread = null
        }
        host.scope.launch {
            try {
                val rows = ProjectDirectory(host::answerTo).conversations()
                if (ticket != serial || connection != host.connectionId) return@launch
                told = rows
                link = connection
                readAt = SystemClock.elapsedRealtime()
                unread = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (ticket == serial) {
                    failedOn = connection
                    // The person asked for them as they are now: what was told before is not it.
                    if (!quiet) {
                        told = null
                        unread = error.unread()
                    }
                }
            } finally {
                if (ticket == serial) {
                    asking = false
                    reading = false
                }
            }
        }
    }

    /** The list's search reads them once, and again when it is used anew after a minute. */
    fun freshen() {
        if (rows == null || SystemClock.elapsedRealtime() - readAt >= 60_000) read(quiet = true)
    }

    /** What a press does, wherever the row is: [refused] tells why it did not go on, and the list is read again. [instead] is the chat in which nothing was said yet
     * whose place it takes. */
    fun press(fleet: Fleet, row: Conversation, chat: Boolean? = null, instead: Session? = null, refused: (ResumeNote) -> Unit) {
        if (opening != null || !able) return
        when (val step = row.press({ host.sessions[it]?.closing == false }, chat)) {
            is Press.Show -> fleet.show(host, step.terminal)
            Press.Elsewhere -> {
                refused(ResumeNote.Said(RUNNING))
                read(quiet = true)
            }
            is Press.Resume -> resume(fleet, row, step.chat, instead, refused)
        }
    }

    /** Asked once, and never again before its answer. Its tab comes to the front where the person still waits for it: on the sheet, which
     * then goes, also behind the app's lock or after they were in another app; from a row of a list only where nothing else was done
     * since. */
    private fun resume(fleet: Fleet, row: Conversation, chat: Boolean, instead: Session?, refused: (ResumeNote) -> Unit) {
        val attempt = host.beginOpening() ?: return
        val panel = fleet.panel
        val moves = fleet.moves
        fun waits() = fleet.panel === panel && (panel is ResumeSheet || attempt.current && fleet.moves == moves)
        opening = row
        host.scope.launch {
            try {
                val terminal = ProjectDirectory(host::answerTo).resume(row, chat).terminal
                told = told?.map { if (it.agent == row.agent && it.id == row.id) it.copy(terminal = terminal) else it }
                host.scope.launch { host.projects.refresh() }
                host.awaitBack { terminal in host.sessions || !waits() }
                host.awaitOpened(terminal, chat)
                if (waits()) {
                    fleet.show(host)
                    host.selectOpened(terminal)
                    instead?.let(host::makesRoom)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                refused(error.refusal())
                read(quiet = true)
            } finally {
                opening = null
                attempt.finish()
            }
        }
    }
}

/** Another conversation is there in the place of [session]'s chat, in which nothing was said: its tab closes, unless something was written or said there meanwhile. */
internal fun Computer.makesRoom(session: Session) {
    if (sessions[session.id] !== session || session.closing || session.holdsWords || chat(session.id)?.untouched != true) return
    val chats = chatsOf(listOf(session.id))
    perform(Request.close(session.id, emptyList())) { lost(chats) }
}

/** The sheet "Resume a Conversation" of one computer, over the screen it was opened from. What is typed in it and what was refused stand
 * here and not in what draws it: they live through a turn, a fold and the app's lock. */
internal class ResumeSheet(val host: Computer, val front: WorkspaceInfo?) : Panel, Overlay, Closeable {
    val query = TextFieldState()
    /** What was said that has the words typed, as far as the computer looked. */
    val said = SaidSearch()
    val list = LazyListState()
    /** The words whose rows the list showed last, and which of those was the first. */
    var found: Pair<String, String?>? = null
    /** Why the one that was pressed did not go on. */
    var note by mutableStateOf<ResumeNote?>(null)
        private set
    private var gone = false

    /** Where the sheet was put away meanwhile, the app says it where it says what has no page of its own. */
    fun refused(fleet: Fleet, why: ResumeNote) {
        if (!gone) note = why
        else host.scope.launch {
            when (why) {
                is ResumeNote.Said -> fleet.tellRefused(host, why.words, answered = true)
                is ResumeNote.Own -> fleet.tellRefused(host, host.app.getString(why.words), answered = false)
            }
        }
    }

    fun understood() { note = null }

    override fun close() { gone = true }
}

/** Opens the sheet, reading the conversations anew. The project in front is that of the workspace on screen. */
internal fun Fleet.resume(host: Computer) {
    if (!host.conversations.able) return
    open(ResumeSheet(host, if (selected === host) host.projects.active else null))
    host.conversations.read()
}
