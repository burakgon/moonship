package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.Notice
import com.bgnresearch.moonship.bridge.Notices
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** A computer's notifications as they were last read, with what was marked here since: one source for the Inbox's rows and for its badge. */
internal class InboxBook {
    /** Null until the computer's list was read. */
    var news by mutableStateOf<InboxNews?>(null)
        private set
    /** The last read did not come. */
    var failed by mutableStateOf(false)
        private set
    /** The change of the computer's list it was read at. */
    var revision = -1L
        private set

    /** What the person marked here. [press] tells which press made it: the answer to an earlier one leaves it be. [taken] is the last read that was
     * asked when the computer had taken it: one asked after it tells it too. */
    private class Mark(val press: Int, val read: Boolean, var taken: Int? = null)

    private var list = emptyList<Notice>()
    private val marks = HashMap<Long, Mark>()
    private var presses = 0
    private var asked = 0
    private var landed = 0

    /** A read goes out: what [take] is told of its answer. */
    fun ask(): Int = ++asked

    /** The answer to the read [at], null where none came. One that comes after the answer to a later read is old news. */
    fun take(read: Notices?, at: Int) {
        if (at <= landed) return
        if (read == null) {
            failed = true
            return
        }
        landed = at
        failed = false
        list = read.list
        revision = read.revision
        marks.values.removeAll { mark -> mark.taken?.let { it < at } == true }
        make()
    }

    /** Marked here, before the computer has it: what [settle] is told once the computer took it or refused it. */
    fun mark(numbers: List<Long>, read: Boolean): Int {
        presses++
        for (number in numbers) marks[number] = Mark(presses, read)
        make()
        return presses
    }

    fun settle(press: Int, taken: Boolean) {
        if (taken) for (mark in marks.values) if (mark.press == press) mark.taken = asked
        if (!taken) marks.values.removeAll { it.press == press }
        make()
    }

    private fun make() { news = InboxNews.of(list, marks.mapValues { it.value.read }) }
}

/** The notifications of one computer, as its list keeps them: the Inbox shows and marks them, its tab counts the unread ones. */
internal class NoticeBook(private val host: Computer, private val board: ListBoard, private val book: ListBook) {
    private val kept = InboxBook()
    /** Null until they were read. */
    val news get() = kept.news
    /** They could not be read, and not once more either: a single answer that is lost, as with a link that breaks, is asked for again unsaid. */
    val failed get() = kept.failed && misses.count > 1 && misses.link == host.connectionId
    /** The person asked for them once more, and they have not come yet. */
    private var trying by mutableStateOf(false)
    /** That is to be said now, with the way to ask again. */
    val fails get() = failed && !trying
    /** Something of them is not read yet. */
    val fresh get() = news?.items.orEmpty().any { it.unread.isNotEmpty() }
    /** How often in a row they did not come over one link. */
    private class Misses(val count: Int, val link: Long)
    private var misses by mutableStateOf(Misses(0, 0))
    /** Which reading holds: a later one ends those before it. */
    private var turn = 0
    /** What is asked now: the list as it stood then, over the link of then. */
    private var asking: Pair<Long, Long>? = null

    /** How many rows of the Inbox are not read yet, those of muted work left out. None before the list was read; the computer's own count where it
     * cannot be read. */
    val unread: Int get() {
        val marks = board.marks ?: return 0
        val news = news ?: return if (failed) marks.unread else 0
        return news.items.count { it.unread.isNotEmpty() && !mutes(it.newest) }
    }

    /** Whether what a notification is of is muted: it stands in the Inbox, and counts nowhere. */
    fun mutes(notice: Notice) = host.projects.listing.workspaces.isMuted(notice.workspace, board.marks?.muted.orEmpty()) ||
        notice.terminal != 0 && StatusHold.muted(notice.terminal, host.sidebar)

    /** Reads them where they changed since they were read, or where that did not come. What does not come is asked again, a few times. */
    fun readNotices(force: Boolean = false) {
        val revision = board.marks?.notices ?: return
        val now = revision to host.connectionId
        if (!force && (now == asking || revision == kept.revision && !kept.failed)) return
        asking = now
        val mine = ++turn
        host.scope.launch {
            try {
                for (pause in PAUSES) {
                    delay(pause)
                    // Nothing is asked while the app or the computer is away; it goes on from here once they are back.
                    snapshotFlow { board.able }.first { it }
                    if (mine != turn) return@launch
                    if (fetch()) {
                        readFacts()
                        return@launch
                    }
                }
            } finally {
                if (mine == turn) {
                    asking = null
                    trying = false
                }
            }
        }
    }

    private suspend fun fetch(): Boolean {
        val at = kept.ask()
        val link = host.connectionId
        val read = try {
            book.notices()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            null
        }
        misses = Misses(if (read != null) 0 else if (misses.link == link) misses.count + 1 else 1, link)
        kept.take(read, at)
        trying = false
        return read != null
    }

    /** Once more, as the person asked. */
    fun tryAgain() {
        trying = true
        readNotices(force = true)
    }

    /** How the pull requests and tasks they tell of stand now, from the computer's own notes, never from GitHub. */
    fun readFacts() {
        val items = news?.items.orEmpty()
        if (items.any { it.subject is InboxNews.Subject.Pull }) board.readPulls(force = true)
        if (items.any { it.subject is InboxNews.Subject.Task || it.run != null }) host.schedule.read()
    }

    /** Marks them read or unread: at once here, then on the computer. Where that refuses they are as before, and it says why. */
    fun mark(numbers: List<Long>, read: Boolean) = marked(numbers, read) { for (number in numbers) if (read) this.read(number) else unread(number) }

    /** Mark All Read, of what this phone shows. */
    fun markAllRead() = marked(news?.items.orEmpty().flatMap { it.unread }, read = true) { readAll() }

    private fun marked(numbers: List<Long>, read: Boolean, work: suspend ListBook.() -> Unit) {
        if (numbers.isEmpty()) return
        val press = kept.mark(numbers, read)
        board.act("", null, { done ->
            kept.settle(press, done)
            if (!done) readNotices(force = true)
        }, work)
    }

    private companion object {
        /** How long it waits before each time it asks, in ms. */
        val PAUSES = longArrayOf(0, 2_000, 5_000, 15_000)
    }
}
