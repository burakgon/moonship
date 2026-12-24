package com.bgnresearch.moonship.kit

import android.os.SystemClock
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** One sentence about what was just done, and the one thing that can be done about it ("Undo", "Try Again"). What [other]
 * thing there is ("Close Now") a long press on the line offers, and TalkBack among its actions.
 *
 * Where what it says is still to come (a tab that closes once the time is over), [due] is when, by the clock of [Notices], and
 * [whole] how long that is from its start, for the ring. One that is about the rows of a list ([ofList]) stands over that list,
 * where it is seen beside something else. */
internal class Notice(val words: String, val action: String? = null, val failed: Boolean = false, val due: Long? = null, val whole: Long = 8_000,
    val tag: String = "notice", val actionTag: String = "$tag-action", val other: NoticeOther? = null, val ofList: Boolean = false,
    /** Whether what it says is still so: it goes as soon as that is not. */
    val still: () -> Boolean = { true },
    /** It says what goes on: it stands until that is over, and is there again after whatever else there was to say meanwhile. */
    val lasts: Boolean = false,
    /** It says what a person does next, and stands long enough to do it by. */
    val next: Boolean = false,
    val press: () -> Unit = {})

/** What else can be done about a notice, besides its action. */
internal class NoticeOther(val words: String, val tag: String = "", val danger: Boolean = false, val press: () -> Unit)

/** The app's one place for what it has to say in passing, and who has it when two want it.
 *
 * - What the person just did, with its Undo, is shown at once. The Undo before it is over, unless what that takes back is still to
 *   come: then it is there again afterwards.
 * - A sentence that only tells something never pushes an Undo or a failure away. It waits, and only the newest of them does.
 * - A failure comes before a success and stays its time.
 *
 * Nothing here undoes anything by itself: a notice that goes takes only its words with it. */
@Stable
internal class Notices(private val clock: () -> Long = SystemClock::elapsedRealtime) {
    /** The one that is seen. */
    var shown by mutableStateOf<Notice?>(null)
        private set
    /** How long a notice stays, by whether something can be pressed in it. The slot asks the phone. */
    var stay: (Boolean) -> Long = { usual(it) }
    private var ends = 0L
    private val waiting = mutableListOf<Notice>()

    fun say(notice: Notice) {
        val now = shown
        // The same words again are the same news, from now on; and an Undo is only ever the one of the last thing done.
        waiting.removeAll { it.due == null && (it.words == notice.words || undoes(it) && undoes(notice)) }
        when {
            now == null || now.words == notice.words && now.due == null -> show(notice)
            // It can be taken back only until then.
            notice.due != null -> show(notice, over = now)
            now.failed -> wait(notice)
            now.lasts -> show(notice, over = now)
            now.action == null -> show(notice)
            notice.action == null || notice.failed -> wait(notice)
            else -> show(notice, over = now)
        }
    }

    /** What [notice] says is no longer so: it was taken back elsewhere, or its reason is gone. */
    fun drop(notice: Notice) {
        waiting.remove(notice)
        if (shown === notice) turn()
    }

    /** The action of the shown one was pressed, or its [other] one chosen: the notice goes, and does it. */
    fun press(other: Boolean = false) {
        val now = shown ?: return
        turn()
        if (other) now.other?.press?.invoke() else now.press()
    }

    /** Milliseconds the shown one still has. */
    fun left(): Long = (ends - clock()).coerceAtLeast(0)

    /** What is left of the time until what the shown one says happens, from 1 to 0. */
    fun remaining(): Float = shown?.takeIf { it.due != null }?.let { (left().toFloat() / it.whole).coerceIn(0f, 1f) } ?: 0f

    /** The time of the shown one is over: the next. One that could be taken back until a time now past says nothing true any more. */
    fun turn() {
        waiting.removeAll { it.due != null && it.due <= clock() || !it.still() }
        val next = waiting.minByOrNull { if (it.due != null) 0 else if (it.failed) 1 else if (undoes(it)) 2 else if (it.lasts) 4 else 3 }
        waiting.remove(next)
        if (next == null) shown = null else show(next)
    }

    private fun wait(notice: Notice) {
        if (tells(notice)) waiting.removeAll(::tells)
        waiting += notice
    }

    private fun undoes(notice: Notice) = notice.action != null && !notice.failed
    private fun tells(notice: Notice) = notice.action == null && !notice.failed && !notice.lasts

    private fun show(notice: Notice, over: Notice? = null) {
        if (over != null && (over.due != null || over.failed || over.lasts)) waiting.add(0, over)
        ends = notice.due ?: if (notice.lasts) Long.MAX_VALUE else clock() + stay(notice.action != null).let { if (notice.next) maxOf(it, NEXT) else it }
        shown = notice
    }

    companion object {
        /** How long a notice stays, and one with an Undo, or with another action: as in the window. */
        const val SHOWN = 6_000L
        const val ACTION = 8_000L
        /** How long one that says what to do next does. */
        const val NEXT = 10_000L
        /** How long one with an action stays for somebody who has to hear it and find it first. */
        const val HEARD = 20_000L

        fun usual(action: Boolean): Long = if (action) ACTION else SHOWN

        /** [asked] is what the phone's own "time to take action" makes of the usual time; some answer "for ever". */
        fun time(action: Boolean, listening: Boolean, asked: Long): Long =
            maxOf(if (action && listening) HEARD else usual(action), if (asked == Long.MAX_VALUE) HEARD else asked)
    }
}
