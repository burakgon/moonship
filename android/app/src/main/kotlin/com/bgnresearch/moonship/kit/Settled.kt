package com.bgnresearch.moonship.kit

import android.os.SystemClock
import androidx.compose.ui.geometry.Offset

/** Whether a button has stood in its place for a moment. One that only just came there, or moved, meets a finger that was meant for what
 * was there before, and that press does not count. What takes something back needs none of this: it counts at once. */
internal class Settled(private val clock: () -> Long = SystemClock::uptimeMillis) {
    private var place: Offset? = null
    private var since = clock()

    /** Where it stands, or how much stands over it, told as often as that is measured. The same place says nothing. */
    fun stands(at: Offset) {
        if (at == place) return
        place = at
        since = clock()
    }

    val now get() = clock() - since >= 350
}

/** What comes into a list by itself, over rows that a person may be about to press. It comes, and goes again, only while the list [rests]: no finger is on it, nothing of it is held and
 * no menu is open. What it says may change at any time. */
internal class AtRest<T : Any>(private var shown: T?) {
    fun next(now: T?, rests: () -> Boolean): T? {
        if ((now == null) == (shown == null) || rests()) shown = now
        return shown
    }
}
