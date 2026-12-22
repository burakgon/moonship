package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.Notices
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** The notices of one computer, as its list keeps them: the Inbox shows and marks them, its tab counts the unread ones. */
internal class NoticeBook(private val host: Computer, private val board: ListBoard, private val book: ListBook) {
    var notices by mutableStateOf<Notices?>(null)
        private set
    /** How many notices are unread: the list's own count, of every kind this phone names (0.31), once it was read; else the
     * Sidebar's, which counts the six kinds of before 0.31. */
    val unread: Int get() = notices?.unread ?: board.marks?.unread ?: 0
    private var noticesRead = -1L

    /** The list, read again only when its revision moved. */
    fun readNotices(force: Boolean = false) {
        val revision = board.marks?.notices ?: return
        if (!force && revision == noticesRead && notices != null) return
        noticesRead = revision
        host.scope.launch {
            notices = try { book.notices() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { notices }
        }
    }

    fun read(number: Long, read: Boolean) = board.act("", null) { if (read) read(number) else unread(number) }.also { noticesRead = -1 }
    fun readAll() = board.act(host.app.getString(R.string.bell_all_read), null) { readAll() }.also { noticesRead = -1 }
}
