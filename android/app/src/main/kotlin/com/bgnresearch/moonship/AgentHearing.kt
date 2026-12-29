package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep

/** What an alert is about. Each kind has a channel of its own in the system's settings, where a person says how it is told, or that it is not. */
internal enum class AlertKind(val word: String) {
    Asks("asks"), Done("done"), Failed("failed"), Limit("limit");

    companion object {
        /** What [facts] call for, by the same order that a row's sign has; none where nothing waits for the person. */
        fun of(facts: Facts, plan: PlanStop?): AlertKind? = when {
            facts.exitStatus != null || facts.stopped -> null
            facts.openAsyncQuestions > 0 || facts.status == "blocked" -> Asks
            facts.status == "error" -> if (plan != null && facts.sleep != Sleep.NotWoken) Limit else Failed
            facts.status == "done" -> Done
            else -> null
        }
    }
}

/** One conversation of one computer as an alert names it. [chat]: what the conversation is known by, for the number of a Terminal is another one's after a new start. */
internal data class AlertPlace(val computer: String, val terminal: Int, val chat: String) {
    /** The same alert is written over and taken back by this. */
    val tag get() = "$computer/$terminal"
}

internal data class AgentAlert(val place: AlertPlace, val kind: AlertKind, val facts: Facts, val plan: PlanStop?)

/** What was heard of one computer, and what of it is to be told outside of the app: the rule of the tone in the app ([Computer]), with no window and no clock of its own.
 * What was known before is held against what comes, also over a connection that was lost and an end of the app, so that what changed meanwhile is told once and nothing twice. */
internal class AgentHearing(private val computer: String) {
    /** What is remembered of one Terminal: no word of what is said in it. */
    data class Known(val status: String, val marks: Long, val questions: Int)

    sealed interface Event {
        data class Tell(val alert: AgentAlert) : Event
        /** It was answered or read, here or elsewhere: its alert is over. */
        data class Take(val terminal: Int) : Event
        /** The status waits for the computer's list, which may name its plan's stop: [settle] after [StatusHold.WAIT] ms. */
        data class Later(val terminal: Int) : Event
    }

    /** The computer as it was started when this was known: after another start its Terminals have other numbers. */
    var keeper: String? = null
        private set
    private val known = HashMap<Int, Known>()
    val facts = HashMap<Int, Facts>()
    var sidebar = Sidebar()
        private set
    private val hold = StatusHold()
    /** Those an alert stands of. */
    private val told = HashMap<Int, AlertKind>()

    /** Something was known before: who is not in it is new since. */
    private var based = false

    /** Begins with what was [known] of a computer that was started as [keeper]. */
    fun begin(keeper: String?, known: Map<Int, Known>) {
        this.keeper = keeper
        this.known.clear()
        this.known.putAll(known)
        based = true
    }

    /** A connection to the computer as [keeper] started it: what was known of another start is of no use. */
    fun meets(keeper: String?): List<Event> {
        val gone = if (this.keeper != keeper) told.keys.map { Event.Take(it) } else emptyList()
        if (this.keeper != keeper) {
            known.clear()
            facts.clear()
            told.clear()
            based = false
        }
        this.keeper = keeper
        return gone
    }

    fun remembers(): Map<Int, Known> = HashMap(known)

    /** The list of the computer came. */
    fun list(layout: Sidebar, seconds: Long): List<Event> {
        val before = sidebar
        sidebar = layout
        val events = ArrayList<Event>()
        for (id in hold.answered()) tell(id, seconds)?.let(events::add)
        val here = layout.ordered.toSet()
        // Of one that was there and is no more; one that was not told yet may still come.
        for (id in known.keys.toList()) if (id !in here && id in before.ordered) {
            known.remove(id)
            facts.remove(id)
            if (told.remove(id) != null) events += Event.Take(id)
        }
        // Read elsewhere meanwhile.
        for ((id, kind) in told.toMap()) if (kind == AlertKind.Done && id in before.unseen && id !in layout.unseen) {
            told.remove(id)
            events += Event.Take(id)
        }
        return events
    }

    /** One Terminal says how it goes. */
    fun status(value: Facts, millis: Long, seconds: Long): List<Event> {
        val was = known[value.id]
        val old = facts[value.id] ?: was?.let { Facts(value.id, status = it.status, marks = it.marks, openAsyncQuestions = it.questions) }
        facts[value.id] = value
        known[value.id] = Known(value.status, value.marks, value.openAsyncQuestions)
        val due = value.needsAttention && when {
            old != null -> old.marks < value.marks || old.status != value.status || old.openAsyncQuestions < value.openAsyncQuestions
            // It came since: all of it is new. Where nothing was known at all only what waits for an answer now is told, and nothing that may have been read long ago.
            based -> true
            else -> value.status == "blocked" || value.openAsyncQuestions > 0
        }
        if (hold.told(old, value, sidebar, millis, due)) return listOf(Event.Later(value.id))
        val events = ArrayList<Event>()
        if (due) tell(value.id, seconds)?.let(events::add)
        else if (told[value.id].let { it != null && it != AlertKind.of(value, sidebar.list?.plans?.get(value.id)) }) {
            told.remove(value.id)
            events += Event.Take(value.id)
        }
        return events
    }

    fun settle(id: Int, millis: Long, seconds: Long): List<Event> = if (hold.expire(id, millis)) listOfNotNull(tell(id, seconds)) else emptyList()

    /** All that was told at once is over: from now on it is known, and what is not told by then is new. */
    fun settled() { based = true }

    private fun tell(id: Int, seconds: Long): Event? {
        val value = facts[id] ?: return null
        val plan = sidebar.list?.plans?.get(id)
        val kind = AlertKind.of(value, plan) ?: return null
        if (StatusHold.muted(id, sidebar) || !StatusHold.rings(value, plan, seconds)) return null
        // What a helper has done its own agent hears; what it asks nobody else answers.
        if (kind == AlertKind.Done && id in sidebar.parents) return null
        val chat = sidebar.chats[id] ?: sidebar.talks[id].orEmpty()
        told[id] = kind
        return Event.Tell(AgentAlert(AlertPlace(computer, id, chat), kind, value, plan))
    }

    /** Whoever is at work now, the one that began last first. */
    fun working(): List<Facts> = facts.values.filter { it.exitStatus == null && it.status == "working" && it.id !in sidebar.parents && Tab.isAgent(it) }
        .sortedByDescending { sidebar.since[it.id] ?: 0 }
}
