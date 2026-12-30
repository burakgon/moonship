package com.bgnresearch.moonship

import android.content.SharedPreferences
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The one list of all computers in this window: the order it stands in, its drawers, and what each computer told last. What a hand did to the drawers is kept on this phone, and
 * so is what was told: every project has its place from the start of the app, also one of a computer that does not answer. */
internal class ListStore(private val fleet: Fleet) {
    private val file = fleet.settings.file
    private val order = Order(DrawerHands.read(file.all))
    private var hands = order.hands.toMap()
    /** What each computer told before the app was started, and since. */
    private val kept = mutableStateMapOf<String, Stock>()
    private val told = HashMap<String, Stock>()
    /** Counts what was done to the order otherwise than by what the computers tell. */
    private var turn by mutableIntStateOf(0)
    /** The list is on the screen, where it takes in by itself what is told. */
    private var seen = 0
    private var renewals = 0
    /** The drawers were looked at anew since the list was last on the screen, or while it is, for a person who had used it before: they see it from its top. */
    val anew get() = order.renewals != renewals
    /** The lines at the foot of a project and of the list that were opened, by their rows. */
    val feet = mutableStateMapOf<String, Boolean>()

    /** The order as it is now, for what the computers tell of their [blocks]. */
    @Composable
    fun shown(blocks: List<Block>, now: Long, hideEmpty: Boolean): List<Order.Shown> {
        val all = told(blocks, now, hideEmpty)
        return remember(all, turn, now / 60) { order.take(now, all) }
    }

    fun seen(on: Boolean) { seen += if (on) 1 else -1 }

    /** A finger or a key: from now on no drawer shuts under it. How they stand may be of long ago, where the person is not at the list. */
    fun touch() {
        val now = seconds()
        if (seen == 0 && order.free(now)) again(now)
        order.touch(now)
    }

    /** The app is in front again: after a while without it the drawers are looked at anew before they are seen. */
    fun front() {
        val now = seconds()
        if (order.free(now)) again(now)
    }

    private fun again(now: Long) {
        order.take(now, told(fleet.inList().flatMap { host -> stock(host, { it }, lost = !host.interactive)?.blocks().orEmpty() }, now, fleet.settings.hideEmpty))
        turn++
    }

    fun open(block: Block) = done { order.open(block.key, seconds()) }
    fun shut(block: Block) = done { order.shut(block.key) }
    /** The line of its older rows was pressed. */
    fun more(block: Block) = done { order.more(block.key) }

    private fun done(change: () -> Unit) {
        change()
        turn++
        keep()
    }

    /** The list is on the screen as it is now. Keeps what a hand did to the drawers, of the computers that are on this phone. */
    fun keep() {
        renewals = order.renewals
        val now = order.hands.toMap()
        if (now == hands) return
        hands = now
        file.edit { for (host in fleet.saved) DrawerHands.write(this, host.id, now) }
    }

    /** What the list has of [host]: what it tells, or until it did, what it told last. None where that is not known. */
    fun stock(host: Computer, say: (String) -> String, lost: Boolean): Stock? {
        val here = fleet.here === host
        if (!host.profile.isBridge || host.told) return host.stock(fleet, say, here, lost).also { told[host.id] = it }
        val starts = host.starts(fleet, host.projects.listing)
        return (told[host.id] ?: kept[host.id])?.now(host.profile.keeper, visibleText(host.profile.name), fleet.app.getString(R.string.list_no_project), here, lost,
            starts, begun(host.projects.listing, starts), host.selected.takeIf { fleet.selected === host })
    }

    /** Reads what [host] told last, and keeps what it tells. */
    fun watch(host: Computer) {
        host.scope.launch {
            try {
                val stock = fleet.app.vault.read(name(host.id))?.let { withContext(Dispatchers.Default) { StockKeeping.read(it, host.id) } }
                if (stock == null || host !in fleet.saved) return@launch
                kept[host.id] = stock
                val copies = fleet.app.copies
                val there = withContext(Dispatchers.IO) { stock.sidebar.ordered.filter { id -> stock.sidebar.named(id)?.let { copies.has(host.id, it) } == true } }
                if (host in fleet.saved) host.stands(stock, there)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // It stands in the list as soon as it answers.
            }
        }
        host.scope.launch {
            // Android may end the app without a word.
            snapshotFlow { host.told && host.interactive }.first { it }
            delay(5_000)
            leave(host)
        }
    }

    /** The app leaves the screen. */
    fun leave() = fleet.saved.forEach(::leave)

    private fun leave(host: Computer) {
        if (!host.told || !host.profile.isBridge) return
        val stock = host.stock(fleet, { it }, here = false, lost = false)
        fleet.app.keep(name(host.id), host.id) { StockKeeping.write(stock, seconds()) }
    }

    fun gone(host: Computer) {
        kept -= host.id
        told -= host.id
    }

    companion object {
        /** By what the vault knows it. */
        fun name(computer: String) = "list-$computer"

        /** Nothing that this phone kept of a computer for the list stays, nor what was kept for the one of before. */
        fun forget(file: SharedPreferences, computer: String) = file.edit {
            for (name in listOf(DrawerHands.name(computer), SteadyClock.name(computer), leftName(computer), "folded.$computer")) remove(name)
        }

        private fun seconds() = System.currentTimeMillis() / 1000
    }
}

/** The computers the list is of: one that the person disconnected is not among them until it is connected again. Without any other it is there with the way back to it. */
internal fun Fleet.inList(): List<Computer> = saved.filterNot { it.left }.ifEmpty { saved }

/** The computer this phone is connected with, and through it with the others: the first of those in the list that it reaches by itself. */
internal val Fleet.here: Computer? get() = inList().let { all -> all.firstOrNull { it.profile.own } ?: all.firstOrNull() }

/** By what this phone keeps that the person disconnected a computer. */
internal fun leftName(computer: String) = "left.$computer"

/** It has told all that the list has of it since the app was started. A break of the link takes nothing of that back. */
internal val Computer.told get() = board.whole || projects.legacy || projects.read && sidebar.ordered.all(facts::containsKey)

/** How much later the clock of a computer is than this phone's, held for as long as it is about the same: a time that is told twice has to be the same second here both times.
 *
 * What was told while the phone slept comes to it as it wakes, and seems to be of a clock that is less far ahead, by as long as it waited: all of the list would be of just now. So less
 * counts at once only in what was asked for just now, or where that clock was set back, and else once it is told again a while later. */
internal class SteadyClock(private val file: SharedPreferences, private val computer: String) {
    /** This phone keeps it. */
    private var held: Long? = null
        get() = field ?: (if (file.contains(name(computer))) file.getLong(name(computer), 0) else null).also { field = it }
    /** What that clock said last; none where it told nothing since it was asked. */
    private var clock: Long? = null
    /** Since when it seems to be less far ahead, and by how much. */
    private var less: Pair<Long, Long>? = null
    /** How much later it was as it said so last, to the second and without what waited on its way; none until it did. */
    var last: Long? = null
        private set

    /** It is asked anew, as on a new link. */
    fun asked() { clock = null }

    /** How much later it is, in seconds, where it said [told] and it was [now] here. */
    fun ahead(told: Long, now: Long): Long {
        val ahead = told - now
        fun near(other: Long) = abs(ahead - other) <= APART
        val asked = clock.let { it == null || told < it }
        clock = told
        val before = held
        val waits = less?.takeIf { near(it.second) }
        if (before != null && !near(before) && ahead < before && !asked && (waits == null || now - waits.first <= APART)) {
            less = waits ?: (now to ahead)
            return before
        }
        less = null
        last = ahead
        if (before != null && near(before)) return before
        held = ahead
        file.edit { putLong(name(computer), ahead) }
        return ahead
    }

    companion object {
        /** A message is on its way for some of these seconds, and two clocks part slowly. */
        private const val APART = 60L
        fun name(computer: String) = "clock.$computer"
    }
}

/** What a hand did to the drawers, as this phone keeps it: for each computer a line for each project, "open 1734567890 /code/orbit". */
internal object DrawerHands {
    fun name(computer: String) = "drawers.$computer"

    fun read(all: Map<String, *>): Map<String, Order.Hand> = buildMap {
        for ((name, lines) in all) if (name.startsWith("drawers.")) for (line in (lines as? Set<*>).orEmpty()) {
            val (how, at, root) = (line as? String)?.split(' ', limit = 3)?.takeIf { it.size == 3 } ?: continue
            put(Block.key(name.removePrefix("drawers."), root), Order.Hand(how == "open", at.toLongOrNull() ?: continue))
        }
    }

    fun lines(computer: String, hands: Map<String, Order.Hand>): Set<String> = hands.filterKeys { it.startsWith(Block.key(computer, "")) }
        .mapTo(HashSet()) { (key, hand) -> "${if (hand.opened) "open" else "shut"} ${hand.at} ${key.removePrefix(Block.key(computer, ""))}" }

    fun write(file: SharedPreferences.Editor, computer: String, hands: Map<String, Order.Hand>) {
        val lines = lines(computer, hands)
        if (lines.isEmpty()) file.remove(name(computer)) else file.putStringSet(name(computer), lines)
    }
}

/** What this computer tells now, for the list. */
internal fun Computer.stock(fleet: Fleet, say: (String) -> String, here: Boolean, lost: Boolean): Stock {
    val listing = projects.listing
    // What is with a project that is on its way is in no other place meanwhile, and of what is in none of its lists the computer has yet to tell.
    val ways = listing.coming.mapNotNull { it.terminal }
    val temps = listing.temps.map { work -> if (work.terminals.none(ways::contains)) work else work.copy(terminals = work.terminals - ways.toSet()) }
    val tabs = tabs(say)
    val sent = starts(fleet, listing)
    return Stock(listing.workspaces.filterNot { it.temp || it.id.isEmpty() && listing.tellsTemps }, sidebar, tabs, id, visibleText(profile.name), here, lost,
        temps = temps + listing.workspaces.filter { it.temp }, alone = app.getString(R.string.list_no_project), bare = !profile.isBridge,
        coming = listing.coming.map { it.copy(since = it.since?.let { at -> at - clockAhead }) },
        front = selected.takeIf { fleet.selected === this },
        last = buildMap { for (ws in listing.workspaces + listing.temps) projects.destination(ws)?.let { put(ws.id, it.id) } },
        starts = sent, titles = profileTitles(sidebar.profiles, listing.profiles), accounts = accounts(listing, sidebar, tabs), begun = begun(listing, sent),
        keeper = profile.keeper) { ws, words ->
        ws.terminals.any { id -> sessions[id]?.documents?.any { it.path.contains(words, true) } == true }
    }
}

/** The colour of the account that the agent in each of these [tabs] runs in, where that is another than the one new work in its project starts with: by its place among those a
 * profile can have. */
internal fun accounts(listing: ProjectListing, sidebar: Sidebar, tabs: Map<Int, Tab>): Map<Int, Int> {
    val profiles = listing.profiles.orEmpty().associateBy { it.id }
    if (profiles.values.none { it.colour.isNotEmpty() }) return emptyMap()
    val roots = buildMap { for (ws in listing.workspaces) for (id in ws.terminals) put(id, ws.root) }
    val starts = HashMap<String, String>()
    return buildMap {
        for (tab in tabs.values) {
            // The one it was started in, else its agent's own.
            val profile = profiles[sidebar.profiles[tab.id] ?: tab.maker?.command] ?: continue
            // A Helper is where its opener is.
            val root = generateSequence(tab.id) { sidebar.parents[it] }.firstNotNullOfOrNull(roots::get)
            val usual = starts.getOrPut(root.orEmpty()) { listing.usual(root) }
            val hue = AgentProfile.COLOURS.indexOf(profile.colour)
            if (hue >= 0 && profile.id != usual) put(tab.id, hue)
        }
    }
}

/** The same of the agent that each of these [starts] was asked for, by the id of the start. */
internal fun begun(listing: ProjectListing, starts: List<Starting>): Map<String, Int> = buildMap {
    for (start in starts) {
        val profile = listing.profiles?.firstOrNull { it.id == start.order.profile?.id } ?: continue
        val hue = AgentProfile.COLOURS.indexOf(profile.colour)
        if (hue >= 0 && profile.id != listing.usual(start.order.source.takeUnless { it.temp }?.root)) put(start.id, hue)
    }
}

/** The id of the profile new work in the project at [root] starts with. */
private fun ProjectListing.usual(root: String?) = LastStarted.of(this, root).profile ?: profiles?.firstOrNull { !it.hidden }?.id.orEmpty()
