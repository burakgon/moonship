package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.ByItself
import com.bgnresearch.moonship.bridge.Neighbour
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.UpdateAbility
import com.bgnresearch.moonship.bridge.UpdateBook
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.UpdateOrder
import com.bgnresearch.moonship.bridge.UpdateThing
import com.bgnresearch.moonship.bridge.VersionReading
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** What one press brings up to date: so many Moonships and so many programs of agents; and how many updates go on already. */
internal data class UpdateSum(val moonships: Int = 0, val agents: Int = 0, val going: Int = 0) {
    val starts get() = moonships + agents > 0
    operator fun plus(other: UpdateSum) = UpdateSum(moonships + other.moonships, agents + other.agents, going + other.going)
}

/** Of these [things] of a computer that can do so much ([can]), those that one press on all of them brings up to date, its Moonship first: not what the computer brings by
 * itself ([itself]). Agents that an older Moonship cannot update come with it, once it is a newer one. While others go on, one that did not go through is left to its own
 * Try Again. */
internal fun startable(things: List<UpdateThing>, can: UpdateAbility?, itself: ByItself? = null): List<UpdateThing> {
    if (can == null) return emptyList()
    val goes = things.any { it.underWay }
    val all = things.filter { it.startable && it.needs(itself) && (it.told == null || !goes) }
    val moonship = all.any { it.isMoonship }
    return all.filter { it.isMoonship || can.agents || moonship && !can.moonship }.sortedBy { !it.isMoonship }
}

/** Which Moonship a computer has that does not tell more of it than its [version], none where it is of before that is told, where [newest] is the newest there is. Until it is
 * known what the computer can ([asked]) nothing is offered. */
internal fun olderReading(version: String?, newest: String, asked: Boolean) = VersionReading(installed = version.orEmpty(), newest = newest,
    state = if (version == null || olderThan(version, newest)) VersionReading.State.Behind else VersionReading.State.Current, runs = asked)

/** The newest of these versions. */
internal fun newestOf(versions: List<String>): String = versions.fold("") { newest, one -> if (newest.isEmpty() || one.isNotEmpty() && olderThan(newest, one)) one else newest }

/** The updates of Moonship and of the agents on the computers of this phone. The computers keep them themselves and tell how they go; what an older Moonship cannot do
 * itself this phone looks after. All of it goes on, and is known, also while no page shows it. The app's own updates are nothing of this. */
internal class FleetUpdates(private val fleet: Fleet) {
    /** The update of a computer's Moonship that this phone looks after, by the computer: it runs in a Terminal there. */
    private val own = mutableStateMapOf<String, UpdateEntry>()
    /** What was pressed and has no answer yet, by the computer and the thing. */
    private val pressed = mutableStateSetOf<Pair<String, String>>()
    /** What a person had a computer do of itself, until it answered. */
    private val wished = mutableStateMapOf<String, ByItself>()
    /** The agents that wait for the Moonship of their computer, by that computer. */
    private val behind = mutableStateMapOf<String, Set<String>>()
    /** When each update was seen to be done, by the computer that keeps it. */
    private val doneAt = HashMap<Pair<String, Long>, Long>()

    // How things stand.

    /** A computer that has something to tell here: it is connected, or its Moonship begins anew just now. */
    fun shows(host: Computer) = host.profile.isBridge && (host.interactive || host.renews)

    /** The newest Moonship that anything here knows of: a connected computer, or this app, which is made with it. */
    val newest: String get() = newestOf(listOf(BuildConfig.VERSION_NAME) + fleet.saved.filter(::shows).mapNotNull { it.versions.readings[VersionReading.MOONSHIP]?.newest })

    /** The Moonship of [host]; none where nothing is known of it. */
    fun moonship(host: Computer): VersionReading? {
        val book = host.versions
        if (book.ability?.moonship == true) book.readings[VersionReading.MOONSHIP]?.let { return it }
        val version = host.coreVersion?.takeIf { VERSION.matches(it) }
        // One of before 0.29 does not say which it is.
        val before = version == null && host.interactive && !host.board.able && host.projects.read
        return if (version == null && !before) null else olderReading(version, newest, book.ability != null)
    }

    /** An update of a Moonship and the computer that keeps it, which is asked about it: that itself or one that leads to it; none where this phone looks after it. */
    private class Held(val entry: UpdateEntry, val keeper: Computer?)

    private fun held(host: Computer): Held? {
        val all = buildList {
            own[host.id]?.let { add(Held(it, null)) }
            host.sidebar.updates.lastOrNull { it.kind == UpdateEntry.Kind.Moonship && it.on.isEmpty() }?.let { add(Held(it, host)) }
            for (other in fleet.saved) if (other !== host && (other.interactive || host.renews))
                other.sidebar.updates.lastOrNull { it.kind == UpdateEntry.Kind.Moonship && it.on.isNotEmpty() && led(other, it.on) === host }?.let { add(Held(it, other)) }
        }
        // What came by itself stands for days: what came of another update is to be heard before it.
        return all.firstOrNull { !it.entry.state.over } ?: all.firstOrNull { !it.entry.stays } ?: all.firstOrNull()
    }

    /** The computer of this phone that [keeper] calls [name]. */
    private fun led(keeper: Computer, name: String): Computer? {
        val installation = keeper.neighbours.answer?.known?.computers?.firstOrNull { it.name == name }?.installation ?: return null
        return fleet.saved.firstOrNull { it !== keeper && it.profile.installation == installation }
    }

    /** One that updates the Moonship of [host], which cannot do so itself, and what it calls that. */
    private fun leader(host: Computer): Pair<Computer, String>? {
        val installation = host.profile.installation ?: return null
        return fleet.saved.firstNotNullOfOrNull { other ->
            if (other === host || !other.interactive || other.versions.ability?.moonship != true) null
            else other.neighbours.answer?.known?.computers?.firstOrNull { it.installation == installation && it.standing == Neighbour.Standing.Online }?.let { other to it.name }
        }
    }

    /** What is kept up to date on [host], as a page has it. */
    fun things(host: Computer): List<UpdateThing> {
        val held = held(host)?.entry
        val reading = moonship(host) ?: held?.takeIf { !it.state.over }?.let { VersionReading(installed = it.from, newest = it.to) }
        val book = host.sidebar.updates
        val waits = behind[host.id].orEmpty()
        val agents = UpdateThing.agents(host.agentProfiles.orEmpty(), host.versions.readings, book).map {
            if (it.id in waits && !it.underWay) it.copy(entry = UpdateEntry(0, profiles = it.profiles.map { profile -> profile.id }, title = it.title, state = UpdateEntry.State.Queued)) else it
        }
        // The Moonship of a computer that this phone has not: it goes on here all the same.
        val others = book.filter { it.kind == UpdateEntry.Kind.Moonship && it.on.isNotEmpty() && !it.state.over && led(host, it.on) == null }
            .map { UpdateThing(emptyList(), VersionReading(installed = it.from, newest = it.to), it, it.title) }
        return UpdateThing.inOrder(listOfNotNull(reading?.let { UpdateThing(emptyList(), it, held) }) + others + agents)
    }

    /** It can be brought up to date from here now. */
    fun takes(host: Computer, thing: UpdateThing) = host.interactive && thing.startable && (thing.isMoonship || host.versions.ability?.agents == true)

    /** It was pressed a moment ago. */
    fun isPressed(host: Computer, thing: UpdateThing) = host.id to thing.id in pressed

    /** The Moonship of [host] in a few words: which it is and whether that is the newest, or how its update goes. */
    fun standing(host: Computer): Say? {
        val thing = if (shows(host)) things(host).firstOrNull { it.isMoonship && it.named.isEmpty() } else null
        if (thing == null) return null
        if (thing.underWay) return thing.lines().last().words
        val stands = when (thing.reading.state) {
            VersionReading.State.Behind -> Say.of(R.string.updates_should)
            VersionReading.State.Current -> Say.of(R.string.updates_is)
            else -> null
        }
        val version = thing.reading.installed
        return if (version.isEmpty()) stands else if (stands == null) Say.name(version) else Say.all(version, " · ", stands)
    }

    /** The computers that have something to tell here, each once: one may be on this phone by two addresses. */
    private val all get() = fleet.saved.filter(::shows).distinctBy { it.profile.installation ?: it.id }

    /** So many things on the computers that are connected need the person: what a computer brings by itself does not. */
    val count: Int get() = all.sumOf { host -> itself(host).let { itself -> things(host).count { it.needs(itself) && it.named.isEmpty() } } }

    /** Nobody has to see to anything: every computer brings all that is newer by itself, and nothing goes on. */
    val runItself: Boolean get() = fleet.saved.filter { it.profile.isBridge }.let { hosts -> hosts.isNotEmpty() && hosts.all { itself(it)?.on == true } } &&
        all.none { host -> itself(host).let { itself -> things(host).any { it.underWay || it.needs(itself) } } }

    /** What [host] does of itself about newer versions, as a person has it from the press on; none where its Moonship does nothing of itself. */
    fun itself(host: Computer): ByItself? = host.projects.byItself?.let { wished[host.id] ?: it }

    /** What Moonship gives to agents can be put there from here. One of before 0.47 takes a phone on the direct way for a program, which may not ask for that. */
    fun setsUp(host: Computer) = host.link?.direct == null || host.versions.ability?.moonship != false

    /** That was pressed, and has no answer yet. */
    fun isSetUp(host: Computer) = host.id to SETUP in pressed

    /** What Update All is for on all of them, and what goes on. */
    val sum: UpdateSum get() = all.map(::sum).fold(UpdateSum(), UpdateSum::plus)

    /** What a press on Update All of [host] is for, and what goes on there. */
    fun sum(host: Computer): UpdateSum {
        if (!host.interactive) return UpdateSum()
        val things = things(host)
        val starts = startable(things, host.versions.ability, itself(host)).filter { !isPressed(host, it) }
        return UpdateSum(starts.count { it.isMoonship }, starts.count { !it.isMoonship }, things.count { it.underWay || isPressed(host, it) })
    }

    // What a person does.

    /** Everything on every connected computer, side by side. One that leads to others is asked first: it begins with its own. */
    fun startAll() {
        for (host in all.sortedBy { it.versions.ability?.moonship != true }) startAll(host)
    }

    fun startAll(host: Computer) = start(host, startable(things(host), host.versions.ability, itself(host)))

    /** Brings these [things] of [host] up to date: its Moonship first, then its agents. */
    fun start(host: Computer, things: List<UpdateThing>) {
        val all = things.filter { !isPressed(host, it) }.sortedBy { !it.isMoonship }
        if (all.isEmpty()) return
        val keys = all.map { host.id to it.id }
        pressed += keys
        host.scope.launch {
            try {
                val own = all.first().isMoonship && host.versions.ability?.moonship != true
                if (!own) tell(host) { start(all.map { it.order }) } else renew(host, all.first().reading, all.drop(1))
            } finally {
                pressed -= keys.toSet()
            }
        }
    }

    /** A Moonship that does not update itself when it is asked to: another computer that leads there does it, else a Terminal there. Its [agents] come after it. */
    private suspend fun renew(host: Computer, reading: VersionReading, agents: List<UpdateThing>) {
        try {
            if (agents.isNotEmpty()) behind[host.id] = agents.mapTo(HashSet()) { it.id }
            val (other, name) = leader(host) ?: (null to "")
            if (other == null) inTerminal(host, reading)
            else if (tell(other) { start(listOf(UpdateOrder.moonship(reading.installed, reading.newest, visibleText(host.profile.name), name))) }) {
                pressed -= host.id to VersionReading.MOONSHIP
                withTimeoutOrNull(LONGEST) { snapshotFlow { held(host)?.entry?.state?.over != false }.first { it } }
            }
            if (behind[host.id].isNullOrEmpty()) return
            // It is another Moonship now, and can do more than the one before.
            withTimeoutOrNull(LONGEST) { snapshotFlow { host.interactive }.first { it } } ?: return
            host.versions.read()
            val left = behind[host.id].orEmpty()
            val orders = agents.filter { it.id in left }.map { it.order }
            if (orders.isNotEmpty() && host.versions.ability?.agents == true) tell(host) { start(orders) }
        } finally {
            behind -= host.id
        }
    }

    /** `moonship update` in a Terminal there that nobody goes to. It ends once the new one is in the place of the old, and the connection is made anew on the way. */
    private suspend fun inTerminal(host: Computer, reading: VersionReading) {
        own[host.id]?.terminal?.let { closeTerminal(host, it) }
        val begun = UpdateEntry(0, UpdateEntry.Kind.Moonship, listOf(VersionReading.MOONSHIP), "Moonship", reading.installed, reading.newest)
        own[host.id] = begun
        val id = try {
            (host.request(Request.open(listOf("moonship", "update"))) as? Reply.Opened)?.id
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            own[host.id] = begun.copy(state = UpdateEntry.State.Failed, says = host.wordsOf(error))
            return
        }
        val runs = begun.copy(terminal = id)
        own[host.id] = runs
        val run = host.profile.keeper
        val slow = host.scope.launch {
            delay(SLOW)
            own[host.id] = runs.copy(state = UpdateEntry.State.Quiet)
        }
        var ended = false
        try {
            if (id != null) {
                withTimeoutOrNull(SEEN) { snapshotFlow { id in host.sessions }.first { it } }
                // What is known of the Terminal stays while the connection is made anew. It is over once it says so, once it is closed, or with the computer.
                snapshotFlow { host.facts[id]?.exitStatus != null || host.interactive && id !in host.sessions || host.profile.keeper != run }.first { it }
                ended = host.facts[id]?.exitStatus == 0
            }
        } finally {
            slow.cancel()
        }
        val version = newVersion(host, reading.installed, ended)
        if (version == null) {
            own[host.id] = runs.copy(state = UpdateEntry.State.Failed, terminal = id?.takeIf { it in host.sessions })
            return
        }
        own[host.id] = runs.copy(state = UpdateEntry.State.Done, to = version, terminal = null)
        host.versions.renewed(version)
        if (id != null && !(host.selected == id && fleet.inFront(host))) closeTerminal(host, id)
    }

    /** The version of [host] where it is a newer one than [before]. The new one may take a moment to be there: where its program [ended] well, that is waited for. */
    private suspend fun newVersion(host: Computer, before: String, ended: Boolean): String? {
        repeat(if (ended) 8 else 2) { turn ->
            if (turn > 0) delay(2_500)
            snapshotFlow { host.interactive }.first { it }
            // One of before 0.29 does not know the question.
            val version = if (host.board.able) host.said(Request.coreVersion())?.trim()?.take(32) else null
            if (version != null && (before.isEmpty() || olderThan(before, version))) return version
        }
        return null
    }

    private suspend fun closeTerminal(host: Computer, id: Int) {
        if (id !in host.sessions) return
        try { host.request(Request.close(id, emptyList())) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
    }

    /** From now on all that is newer comes to [host] by itself, or is only told there. How it stands then is seen at once, and is as before where the computer refuses it. */
    fun turn(host: Computer, on: Boolean) {
        val goes = host.id in wished
        wished[host.id] = ByItself.of(on)
        // The one on its way goes on with what was pressed last.
        if (goes) return
        host.scope.launch {
            try {
                do {
                    val wish = wished.getValue(host.id)
                    val done = tries(host) { host.projects.answered(UpdateBook { host.request(it) }.byItself(wish.on)) }
                } while (done && wished[host.id] != wish)
            } finally {
                wished -= host.id
            }
        }
    }

    /** Puts what Moonship gives to agents into those of [host] that lack it. */
    fun setUp(host: Computer) {
        val setup = host.projects.setup ?: return
        val key = host.id to SETUP
        if (!pressed.add(key)) return
        host.scope.launch { try { tries(host) { host.projects.answered(setup.put { host.request(it) }) } } finally { pressed -= key } }
    }

    /** It waits for the agents at work no longer. */
    fun now(host: Computer, thing: UpdateThing) = of(host, thing) { keeper, entry -> tell(keeper) { now(entry.id) } }

    /** It is taken back before it began. */
    fun out(host: Computer, thing: UpdateThing) {
        if (thing.id in behind[host.id].orEmpty()) behind[host.id] = behind.getValue(host.id) - thing.id
        else of(host, thing) { keeper, entry -> tell(keeper) { out(entry.id) } }
    }

    fun again(host: Computer, thing: UpdateThing) {
        if (thing.isMoonship && held(host)?.keeper == null) start(host, listOf(thing))
        else of(host, thing) { keeper, entry -> tell(keeper) { again(entry.id) } }
    }

    /** The person goes to the Terminal it runs in, or ran. */
    fun show(host: Computer, thing: UpdateThing) = of(host, thing) { keeper, entry ->
        val terminal = if (entry.id == 0L) entry.terminal else try {
            UpdateBook { keeper.request(it) }.show(entry.id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            ListFoot.say(keeper.wordsOf(error), null, failed = true, ofList = false)
            null
        }
        if (terminal != null) {
            fleet.show(keeper)
            keeper.selectOpened(terminal)
        }
    }

    /** What was done is known: its row goes to those that are up to date. A window that is open there hears by the update that it has a newer Moonship to go on as, and says
     * within a moment whether it waits with that: so long it stays. */
    fun putAway(host: Computer, thing: UpdateThing) {
        val entry = thing.told?.takeIf { it.state == UpdateEntry.State.Done } ?: return
        if (entry.id == 0L) {
            own -= host.id
            return
        }
        val keeper = keeper(host, thing) ?: return
        keeper.scope.launch {
            if (thing.isMoonship) delay(((doneAt[keeper.id to entry.id] ?: 0) + STAYS - SystemClock.elapsedRealtime()).coerceAtLeast(0))
            val stands = keeper.sidebar.updates.firstOrNull { it.id == entry.id } ?: return@launch
            if (stands.state != UpdateEntry.State.Done || stands.windowWaits) return@launch
            try { keeper.keeps(UpdateBook { keeper.request(it) }.away(entry.id)) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    /** The person leaves the page: they have seen what was done. */
    fun leave() { for (host in fleet.saved) if (host.interactive) for (thing in things(host)) putAway(host, thing) }

    /** The computer that is asked about the update of [thing]. */
    private fun keeper(host: Computer, thing: UpdateThing) = if (thing.isMoonship && thing.named.isEmpty()) held(host)?.keeper else host

    private fun of(host: Computer, thing: UpdateThing, what: suspend (Computer, UpdateEntry) -> Unit) {
        val entry = thing.entry ?: return
        val keeper = keeper(host, thing) ?: host
        val key = host.id to thing.id
        if (!pressed.add(key)) return
        keeper.scope.launch { try { what(keeper, entry) } finally { pressed -= key } }
    }

    /** Asks [host] for something about the updates it keeps. What it answers is how they stand from then on. Whether it did. */
    private suspend fun tell(host: Computer, what: suspend UpdateBook.() -> List<UpdateEntry>): Boolean = tries(host) { host.keeps(UpdateBook { host.request(it) }.what()) }

    /** Whether [host] did it. Why it did not is said. */
    private suspend fun tries(host: Computer, what: suspend () -> Unit): Boolean = try {
        what()
        true
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        ListFoot.say(host.wordsOf(error), null, failed = true, ofList = false)
        false
    }

    // What goes on by itself.

    /** Looks after what [host] tells, for as long as it is on this phone. */
    fun watch(host: Computer) {
        host.scope.launch {
            // A while after it came, for there is more to do then, and once an hour while the app is in front.
            snapshotFlow { if (host.profile.isBridge && host.interactive) host.connectionId to host.versions.readAt else null }.collectLatest { here ->
                if (here == null) return@collectLatest
                delay((here.second?.let { it + HOUR - SystemClock.elapsedRealtime() } ?: 0).coerceAtLeast(SOON))
                host.versions.read()
            }
        }
        host.scope.launch {
            val met = HashSet<Long>()
            snapshotFlow { host.sidebar.updates }.collect { book ->
                val done = book.filter { it.state == UpdateEntry.State.Done }
                met.retainAll(done.mapTo(HashSet()) { it.id })
                for (entry in done) if (met.add(entry.id)) {
                    doneAt[host.id to entry.id] = SystemClock.elapsedRealtime()
                    if (entry.kind != UpdateEntry.Kind.Moonship) host.versions.brought(entry.profiles, entry.to)
                    // One that came by itself is no news where nothing was read yet: another may have come since.
                    else (if (entry.on.isEmpty()) host else led(host, entry.on))?.versions?.takeIf { it.whole || !entry.stays }?.renewed(entry.to)
                }
            }
        }
        host.scope.launch {
            // Its Moonship begins anew: that it is not reached then is no trouble, for a while.
            snapshotFlow {
                val held = held(host)?.takeIf { !it.entry.state.over && !it.entry.state.toBegin }
                (held != null) to (host.online && held?.keeper?.online != false)
            }.collectLatest { (goes, here) ->
                if (goes) {
                    host.renews = true
                    if (here) return@collectLatest
                    delay(AWAY)
                } else if (host.renews) delay(STAYS)
                host.renews = false
            }
        }
    }

    private companion object {
        val VERSION = Regex("""\d+\.\d+\.\d+.*""")
        /** Among what is pressed: no profile is called so. */
        const val SETUP = "/setup"
        const val SOON = 6_000L
        const val HOUR = 3_600_000L
        /** What was done is told for so long, in ms. */
        const val STAYS = 60_000L
        /** So long a computer may be away while its Moonship begins anew. */
        const val AWAY = 180_000L
        /** A Terminal that is opened is in the list by then. */
        const val SEEN = 10_000L
        /** After so long an update in a Terminal offers a look at it. */
        const val SLOW = 180_000L
        const val LONGEST = 1_200_000L
    }
}
