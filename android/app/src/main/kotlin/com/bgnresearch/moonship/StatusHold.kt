package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateMapOf
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Sidebar

/** A Status that turned to `error` while its computer's Sidebar named no plan's stop of that Terminal (0.29): the plan's stop
 * comes in the Sidebar answer after the status, and a conversation its plan stopped is never said as a failure, also for a
 * moment. Until the next Sidebar answer of that computer was read, or [WAIT] ms, the Terminal is shown with the status it had
 * before; then its status and the Sidebar's plans decide. A computer that tells no 0.29 list tells no plans: nothing waits. */
internal class StatusHold {
    private class Held(val before: Facts, val since: Long)

    private val held = mutableStateMapOf<Int, Held>()

    /** A status came: [old] is what was known before [value], [sidebar] what the computer told last, [now] in ms. True where
     * it is held, so that whoever asks lets it go once [WAIT] ms passed. */
    fun told(old: Facts?, value: Facts, sidebar: Sidebar, now: Long): Boolean {
        if (value.status != "error" || value.exitStatus != null) {
            held.remove(value.id)
            return false
        }
        if (value.id in held) return false
        val list = sidebar.list ?: return false
        if (old == null || old.status == "error" || value.id in list.plans) return false
        held[value.id] = Held(old, now)
        return true
    }

    /** A Sidebar answer was read: what it names decides for each one held. */
    fun answered() = held.clear()

    /** [WAIT] ms passed for Terminal [id] since [now] was told: it shows as it is now, a failure where no plan's stop came. */
    fun expire(id: Int, now: Long) {
        val it = held[id] ?: return
        if (now - it.since >= WAIT) held.remove(id)
    }

    /** What the list, the tabs and a pane's title show of [facts] at [now]: the status, its kind and words of before while it
     * is held, all else as it is. */
    fun shown(facts: Facts, now: Long): Facts {
        val it = held[facts.id] ?: return facts
        if (now - it.since >= WAIT || facts.status != "error") return facts
        return facts.copy(status = it.before.status, kind = it.before.kind, message = it.before.message, inferred = it.before.inferred)
    }

    companion object {
        const val WAIT = 3_000L
    }
}
