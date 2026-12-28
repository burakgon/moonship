package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.platform.LocalConfiguration
import com.bgnresearch.moonship.bridge.ChatHeld
import com.bgnresearch.moonship.bridge.ChatLine
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** What this phone has of a conversation by itself: the copy that stands there as it is opened, until its program tells how it goes on, and that is written anew as it does; and as of when that
 * is which stands there, while nobody tells. */
@Stable
internal class ChatKept(private val line: ChatLine, private val scope: CoroutineScope, private val store: Store?, private val now: () -> Long = System::currentTimeMillis,
    private val ticks: () -> Long = SystemClock::elapsedRealtime, private val patience: Long = PATIENCE, private val rest: Long = REST, private val longest: Long = LONGEST) {
    /** Where the copy of this one conversation is ([ChatCopies]). */
    interface Store {
        suspend fun read(): ChatCopies.Copy?
        /** Whether it is there now in the place of the one of before. */
        suspend fun write(held: ChatHeld, at: Long): Boolean
        /** The one that is there is still how it stands, [at] that time. */
        suspend fun same(at: Long)
    }

    /** What the chat shows is the copy, and nobody has told yet how it stands now. */
    var shows by mutableStateOf(false)
        private set
    /** When it was known last how it stands, by this phone's clock, in ms; none while its program tells it, nor in the [PATIENCE] it takes to do so again. */
    var asOf by mutableStateOf<Long?>(null)
        private set
    /** And that for longer than this: it is seen to be a copy, by its paler words. */
    var pale by mutableStateOf(false)
        private set
    /** Its computer is reached, and what is new needs longer than that. */
    var late by mutableStateOf(false)
        private set
    /** The copy is still on its way: the chat's line waits for it, to ask only for what changed since. */
    var reads = store != null
        private set
    /** Somebody moves the list: it is written once they are done. */
    var moves by mutableStateOf(false)
    /** The copy goes into the line just now: nothing was told by that. */
    private var begins = false
    /** All there is of it was told on this connection; and when that ended, or the copy was made. */
    private var whole = false
    private var known = 0L
    private var waits: Job? = null
    private var comes: Job? = null
    private var writing: Job? = null
    /** When something was told last, and when that was that is not written yet. */
    private var heard = 0L
    private var came: Long? = null
    /** When the app was left last. */
    private var left = 0L
    /** What was written last, by its count and by how much of it there was. */
    private var wrote: Any? = null
    /** The copy as it lies on the disk: where the chat is told anew, from a later place on, what is further up is still in it. */
    private var lies: ChatHeld? = null

    /** Reads the copy, once, and has the chat go on with it, unless that was told something already; [then], whether there was one or not. */
    fun read(then: () -> Unit) {
        val store = store ?: return then()
        scope.launch {
            val copy = store.read()
            lies = copy?.held
            if (copy != null && line.hello == null) {
                shows = true
                known = copy.at
                asOf = known
                begins = true
                val goes = try { line.goOn(copy.held, changes = now() - copy.at in 0 until FRESH) } finally { begins = false }
                if (goes) wrote = mark(line.held()) else {
                    shows = false
                    asOf = null
                }
                waits()
            }
            reads = false
            then()
        }
    }

    /** Its chat goes to its program, over a new connection. */
    fun connects() {
        whole = false
        waits()
        comes?.cancel()
        if (known != 0L) comes = scope.launch {
            delay(patience)
            late = line.connected && !whole
        }
    }

    /** Most of what is on its way is here in a moment: until then nothing is said of it. A connection that is tried again and again meanwhile puts that off no further. */
    private fun waits() {
        if (whole || known == 0L || waits?.isActive == true || asOf != null && pale == shows) return
        waits = scope.launch {
            delay(patience)
            asOf = known
            pale = shows
        }
    }

    /** It has another name from now on, as its agent goes on with it under that: it is kept under that too. */
    fun renamed() {
        wrote = null
        writes()
    }

    /** The chat told something, or that these are [gone]: a while after the last of it that is written, and while it goes on without a rest now and then. */
    fun told(gone: Set<String> = emptySet()) {
        if (begins) return
        if (gone.isNotEmpty()) lies = lies?.without(gone)
        heard = now()
        if (line.ready && !whole) {
            whole = true
            waits?.cancel()
            comes?.cancel()
            shows = false
            pale = false
            late = false
            asOf = null
        }
        writes()
    }

    private fun writes() {
        if (store == null) return
        came = ticks()
        if (writing?.isActive == true) return
        val began = ticks()
        writing = scope.launch {
            while (true) {
                val left = minOf((came ?: began) + rest, began + longest) - ticks()
                if (left <= 0) break
                delay(left)
            }
            // Nothing is taken from who moves the list.
            snapshotFlow { moves }.first { !it }
            write()
        }
    }

    /** The connection is no more. Where nothing came since the app was left, it may have ended right then. */
    fun parted() {
        comes?.cancel()
        late = false
        if (whole) known = if (heard < left) left else now()
        whole = false
        waits()
    }

    /** The app leaves the screen, or the chat goes: it may never come back to this. */
    fun leaves() {
        left = now()
        if (store == null || shows) return
        writing?.cancel()
        scope.launch { write() }
    }

    private suspend fun write() {
        val store = store ?: return
        val held = line.held()?.let { told -> lies?.let { told.after(it, ChatCopies.ITEMS) } ?: told } ?: return
        val at = if (line.ready) now() else known
        came = null
        val mark = mark(held)
        if (mark == wrote) return store.same(at)
        // Where there was no room for it the one of before is there still, and how it stands since is not in that.
        if (!store.write(held, at)) return
        wrote = mark
        lies = held
    }

    private fun mark(held: ChatHeld?) = held?.run { listOf(epoch, n, items.size, left.size, items.firstOrNull()?.id) }

    companion object {
        /** So long nothing is said of what is on its way, in ms: most of it is here before. */
        const val PATIENCE = 600L
        /** So long nothing is told before it is written, and so long it waits at most. */
        const val REST = 1_200L
        const val LONGEST = 15_000L
        /** Of a copy that is no older than this what changed since is asked for; of an older one that may be very much, and the last part is asked for anew. */
        const val FRESH = 60 * 60_000L
    }
}

/** "As of 10:32": as of when that is which stands in [room], where nobody tells how it goes on and it was more than a minute ago. */
@Composable
internal fun asOfWords(room: ChatRoom): String? {
    val then = room.kept.asOf?.takeIf { room.items.isNotEmpty() } ?: return null
    val now = phoneClock(15_000)
    val locale = LocalConfiguration.current.locales[0]
    return if (now - then < 60_000) null else t(R.string.chat_as_of, asOfSaid(then, now, TimeZone.getDefault(), locale))
}

/** "10:32" today, "Fri 10:32" within the week, "22 Dec" before. */
internal fun asOfSaid(at: Long, now: Long, zone: TimeZone, locale: Locale): String {
    fun date(pattern: String) = SimpleDateFormat(pattern, locale).apply { timeZone = zone }.format(Date(at))
    val days = daysSince(at, now, zone)
    return if (days <= 0) timeOfDay(at, zone) else if (days < 7) date("EEE") + " " + timeOfDay(at, zone) else date("d MMM")
}
