package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateMapOf
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep

/** A Status that turned to `error` while its computer's Sidebar named no plan's stop of that Terminal (0.29): the plan's stop
 * comes in the Sidebar answer after the status, and a conversation its plan stopped is never said as a failure, also for a
 * moment. Until the next Sidebar answer of that computer was read, or [WAIT] ms, the Terminal is shown with the status it had
 * before; then its status and the Sidebar's plans decide, the attention tone too ([rings]). A computer that tells no 0.29
 * list tells no plans: nothing waits. */
internal class StatusHold {
    /** [due]: the change called for the attention tone, which waits with it. */
    private class Held(val before: Facts, val since: Long, val due: Boolean)

    private val held = mutableStateMapOf<Int, Held>()

    /** A status came: [old] is what was known before [value], [sidebar] what the computer told last, [now] in ms, [due]
     * whether the change calls for the attention tone. True where it is held, so that whoever asks lets it go once [WAIT] ms
     * passed; the tone of one held waits for [answered] or [expire]. */
    fun told(old: Facts?, value: Facts, sidebar: Sidebar, now: Long, due: Boolean = false): Boolean {
        // One that did not wake failed, whatever its plan has left.
        if (value.status != "error" || value.exitStatus != null || value.sleep == Sleep.NotWoken) {
            held.remove(value.id)
            return false
        }
        if (value.id in held) return false
        val list = sidebar.list ?: return false
        if (old == null || old.status == "error" || value.id in list.plans) return false
        held[value.id] = Held(old, now, due)
        return true
    }

    /** A Sidebar answer was read: what it names decides for each one held. The Terminals whose tone waited, to be decided
     * now by [rings]. */
    fun answered(): List<Int> {
        val due = held.filterValues { it.due }.keys.toList()
        held.clear()
        return due
    }

    /** [WAIT] ms passed for Terminal [id] since [now] was told: it shows as it is now, a failure where no plan's stop came.
     * True where its tone waited and no answer came: it rings as a failure does. */
    fun expire(id: Int, now: Long): Boolean {
        val it = held[id] ?: return false
        if (now - it.since < WAIT) return false
        held.remove(id)
        return it.due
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

        /** Whether the attention tone rings for [facts], whose computer names [plan] for it, at [now] in seconds: a plan's
         * stop rings exactly where the list counts its row as needing the person ([PlanStop.needsYou], the one rule both
         * read), so that one which goes on by itself, or waits for its plan until a time told, is silent; every other Status
         * that needs attention rings. */
        fun rings(facts: Facts, plan: PlanStop?, now: Long): Boolean =
            plan == null || facts.status != "error" || facts.exitStatus != null || facts.sleep == Sleep.NotWoken || plan.needsYou(now)

        /** Whether the person muted Terminal [id] on its computer: its workspace, or the agent it hangs from, which is itself where nobody
         * opened it. A Helper is as quiet as the agent that opened it. */
        fun muted(id: Int, sidebar: Sidebar): Boolean {
            val list = sidebar.list ?: return false
            if (list.muted.isEmpty()) return false
            val root = generateSequence(id) { sidebar.parents[it] }.last()
            return list.workspaces[id]?.let { it in list.muted } == true || root.toString() in list.muted
        }
    }
}
