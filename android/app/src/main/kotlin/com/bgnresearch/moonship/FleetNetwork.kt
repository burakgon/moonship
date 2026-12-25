package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.viewModelScope
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.Neighbour
import com.bgnresearch.moonship.bridge.NetworkAnswer
import com.bgnresearch.moonship.bridge.NetworkAsk
import com.bgnresearch.moonship.bridge.PhoneWish
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** What there is to say in passing about the computers on this phone. */
internal sealed interface NetworkNews {
    /** So many are on it now. */
    class Count(val computers: Int) : NetworkNews
    /** They are not on it any more, and nobody took them off here. */
    class Gone(val names: List<String>) : NetworkNews
    class Silent(val computer: String) : NetworkNews
    /** Something that was wanted could not be done: the sentence of the computer that says why. */
    class Failed(val why: String) : NetworkNews
}

/** What an agent on [host] asks a person to allow. */
internal class Petition(val host: Computer, val ask: NetworkAsk) {
    /** The computer gives its numbers anew once it was started anew: the same question is the one that asks for the same. */
    val key get() = host.id to ask
    /** It can still be answered: nobody has done so yet, on any phone or at the computer. */
    val stands get() = host.carries && host.neighbours.answer?.asks?.any { it == ask } == true
}

/** What [host] has and this phone has not. Where that is [all] of it, one press asks for all, also for what comes later. */
internal class MoreComputers(val host: Computer, val rows: List<Neighbour>, val all: Boolean) {
    /** It can be pressed: [host] is here to be told. */
    val ready get() = host.carries
    /** It was pressed, and is on its way. */
    fun comes(row: Neighbour) = host.neighbours.let { it.comingAll || row.name in it.coming }
    val comes get() = rows.any(::comes)
}

/** What a person had put on this phone with the press on the line over the list: these [rows] of [host]. */
internal class Bringing(val host: Computer, rows: List<Neighbour>) {
    private val names = rows.map { it.name }
    val count get() = names.size
    /** What it is called where it is one. */
    val title = rows.singleOrNull()?.title
    /** What there is to say once it is over. */
    var news: NetworkNews? = null

    /** The one with this [profile] is one of them. */
    fun has(profile: Profile) = !profile.own && profile.through.any { it.by == host.id && it.name in names }
    /** So many of them the computer has given this phone. */
    val given get() = host.neighbours.answer?.known?.computers.orEmpty().count { it.yours && it.installation != null && it.name in names }
}

/** Whether nothing more is to be waited for: all are [here], or one of them does [not] come. */
internal fun <T> List<T>.brought(here: (T) -> Boolean, not: (T) -> Boolean) = all(here) || any(not)

/** So long the line over the list says at most that they come. */
private const val COMING = 20_000L

/** What this phone reaches through its computers. Each of them says what it is connected with and what of that is on this phone; here it becomes the computers of the
 * phone, each once, whichever way leads to it. */
internal class FleetNetwork(private val fleet: Fleet) {
    private val app get() = fleet.app
    private val phone get() = fleet.app.phone
    var news by mutableStateOf<NetworkNews?>(null)
    /** The questions that were put away here without an answer, or answered: none comes up a second time by itself. */
    private var putAway by mutableStateOf(emptySet<Pair<String, NetworkAsk>>())
    /** The one that a person went to. */
    private var wanted by mutableStateOf<Pair<String, NetworkAsk>?>(null)
    /** What the line over the list says to be on its way. */
    var bringing by mutableStateOf<Bringing?>(null)
        private set

    // What a computer says.

    /** [host] answered to these [wishes], from a phone that it was told is called [name]. */
    fun heard(host: Computer, answer: NetworkAnswer, wishes: List<PhoneWish>, name: String) {
        val given = app.told(host.id).renamed(answer, name, wishes)
        val settled = app.heard(host.id, answer, wishes) ?: return
        val count = settled.computers.here().size
        if (settled.came.isNotEmpty() && count > 1) {
            // Where the line over the list says that they come, this is said as that goes.
            val line = bringing?.takeIf { it.host === host }
            if (line != null) line.news = NetworkNews.Count(count) else news = NetworkNews.Count(count)
        } else if (settled.went.isNotEmpty()) news = NetworkNews.Gone(settled.went.map { visibleText(it.name) })
        // What was taken from this phone at the computer is not offered the next moment.
        fleet.settings.pass(settled.went.mapNotNull { it.installation }, put = true)
        // It says that it reaches one now which it did not reach before.
        for (row in answer.known?.computers.orEmpty()) if (row.standing == Neighbour.Standing.Online)
            fleet.saved.firstOrNull { it.failure == Failure.Refused && it.profile.through.any { way -> way.leads(host.id, row.name) } }?.wake()
        // A name that was given there is the phone's own from now on, and the other computers hear it.
        if (given != null) call(given, by = host)
    }

    /** The phone is called so. Whichever computer is here hears it now, the others once they are. */
    private fun call(name: String, by: Computer? = null) {
        fleet.viewModelScope.launch {
            try { phone.call(name) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {
                fleet.notice = R.string.storage_error
                return@launch
            }
            // The one that it was named on knows.
            if (by != null) app.note(by.id) { it.copy(name = phone.name) }
            fleet.saved.forEach { it.neighbours.pass() }
        }
    }

    // What a person does.

    fun rename(name: String) = call(name)

    /** What the computers here have and this phone has not, each with the first that has it, and that before any that is away. */
    val offers: List<MoreComputers> get() {
        val profiles = fleet.saved.map { it.profile }
        val met = HashSet<String>()
        return fleet.saved.sortedBy { !it.carries }.mapNotNull { host ->
            val rows = profiles.missing(host.id, host.neighbours.answer).filter { met.add(it.installation.orEmpty()) }
            if (rows.isEmpty()) null else MoreComputers(host, rows, all = true)
        }
    }

    /** The first of these that a line offers, without those that a person put away or took off this phone. */
    val offering: MoreComputers? get() = offers.filter { it.ready }.firstNotNullOfOrNull { offer ->
        val rows = offer.rows.filter { it.installation !in fleet.settings.passed }
        if (rows.isEmpty()) null else MoreComputers(offer.host, rows, all = rows.size == offer.rows.size)
    }

    /** The line is put away. It comes back only for a computer that is new there. */
    fun pass(offer: MoreComputers) = fleet.settings.pass(offer.rows.mapNotNull { it.installation }, put = true)

    /** Puts what is offered on this phone, or [only] one of it. Where it is several and [MoreComputers.all] there is, what that computer has later comes too. */
    fun use(offer: MoreComputers, only: Neighbour? = null): Job {
        val rows = if (only == null) offer.rows else listOf(only)
        val names = rows.map { it.name }
        val all = only == null && offer.all && rows.size > 1
        // What was taken off this phone before is wanted again.
        fleet.settings.pass(rows.mapNotNull { it.installation }, put = false)
        app.note(offer.host.id) { it.copy(leaves = it.leaves - names.toSet()) }
        return change(offer.host, listOf(if (all) PhoneWish.UseAll else PhoneWish.Use(names)))
    }

    /** The same from the line over the list. That stays in its place until all of them are here, or one does not come, and the list takes them up as it goes: what stands under it
     * moves once. */
    fun bring(offer: MoreComputers) {
        if (bringing != null) return
        val these = Bringing(offer.host, offer.rows)
        bringing = these
        val told = use(offer)
        fleet.viewModelScope.launch {
            withTimeoutOrNull(COMING) {
                told.join()
                snapshotFlow {
                    val there = fleet.saved.filter { these.has(it.profile) }
                    there.size >= these.given && there.brought({ it.interactive }, { it.silent || it.phase == Phase.Stopped || it.awaits != null })
                }.first { it }
            }
            bringing = null
            these.news?.let { news = it }
        }
    }

    /** [host] knows this phone again, with the computers that this phone still has through it: one press brings all of it back. Where the phone does not come in there
     * at all any more the person needs a new code from it. */
    fun again(host: Computer) {
        if (!host.interactive || host.link?.through != null) {
            fleet.open(Pairing(scanner = true))
            return
        }
        val names = fleet.saved.flatMap { it.profile.through }.filter { it.by == host.id }.map { it.name }
        change(host, listOfNotNull(PhoneWish.Join, names.takeIf { it.isNotEmpty() }?.let(PhoneWish::Use))) { if (it.known != null) host.knownAgain() }
    }

    /** Whoever answers first answers for all. */
    fun answer(asked: Petition, yes: Boolean) {
        putAway(asked)
        change(asked.host, listOf(PhoneWish.Answer(asked.ask.id, yes)))
    }

    private fun change(host: Computer, wishes: List<PhoneWish>, done: (NetworkAnswer) -> Unit = {}) = host.scope.launch {
        try {
            val answer = host.neighbours.press(wishes)
            answer.failed.firstOrNull()?.let {
                news = NetworkNews.Failed(it.why)
                // How many there are now would be said over the reason.
                bringing?.news = null
            }
            done(answer)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            news = NetworkNews.Silent(visibleText(host.profile.name))
        }
    }

    /** What the computers that [gone] was reached through have yet to be told: that a person took it off this phone. */
    fun left(gone: Profile) = gone.through.forEach { fleet.lookup(it.by)?.neighbours?.pass() }

    // What an agent asks for.

    /** All that is asked for and that nobody has answered yet. */
    val asked: List<Petition> get() = fleet.saved.filter { it.carries }.flatMap { host -> host.neighbours.answer?.asks.orEmpty().map { Petition(host, it) } }

    /** The one that a person looks at: what they went to, and else the first that has not been put away. That one waits while something lies over the window already, and
     * while a page is open on which they write what is nobody else's. */
    val shown: Petition? get() = asked.firstOrNull { it.key == wanted }
        ?: asked.firstOrNull { it.key !in putAway }.takeIf { fleet.sheetEntry == null && fleet.handed == null && fleet.panel?.secret != true }

    fun putAway(asked: Petition) {
        putAway = putAway + asked.key
        if (wanted == asked.key) wanted = null
    }

    /** A person wants to answer it now. */
    fun show(asked: Petition) { wanted = asked.key }

    /** A computer that no longer knows this phone and lets it in all the same: nothing else would say so. */
    val forgotten: Computer? get() = fleet.saved.firstOrNull { it.online && it.forgot }

    // Which way leads where.

    /** The computers that are reached over this one alone. */
    fun behind(hop: Computer) = fleet.saved.filter { it.profile.only(hop.id) }

    /** Those of them that are not here because [hop] is not: it says so for all of them. */
    fun waiting(hop: Computer): List<Computer> = if (hop.carries) emptyList() else fleet.saved.filter { it.awaits === hop }
}
