package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** How a computer stands to this phone. */
internal enum class Reach {
    Connected,
    /** It is being connected, or put on this phone. */
    Coming,
    /** It is on this phone and not connected now. */
    Away,
    /** Another computer has it and this phone has not. */
    Offered,
}

/** The computers: the map of what is connected with this phone and what could be, and each of them with how it stands and what it needs. */
@Composable
internal fun Computers(fleet: Fleet) {
    Versions(fleet)
    LaunchedEffect(Unit) {
        // What it is called, before anything asked for that.
        try { fleet.app.phone.known() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
    }
    val back = waysBack(fleet)
    val phone = fleet.app.phone
    var naming by rememberSaveable { mutableStateOf(false) }
    val offers = fleet.network.offers.filter { it.ready }
    val rows = offers.flatMap { it.rows }
    val more = if (rows.isEmpty()) null else MoreToAdd(rows.map { visibleText(it.title) }, offers.any { it.comes }) { for (offer in offers) fleet.network.use(offer) }
    val unreached = fleet.saved.filter { it.unreached }
    val tailnet = fleet.app.tailnet.stand()
    ComputersView(MapDevice(listOf("phone"), visibleText(phone.name), phone.kind, Reach.Connected, t(here(R.string.net_this_phone, R.string.net_this_tablet)), "map-phone") { naming = true },
        devices(fleet), more, fleet::back, { fleet.open(Panel.Add) }, unreached.map { visibleText(it.profile.name) }, { fleet.open(Panel.Why(unreached[it])) },
        if (fleet.saved.isEmpty()) null else ({
            fleet.saved.forEachIndexed { at, host ->
                key(host.id) {
                    if (at > 0) Between()
                    ComputerRow(fleet, host, back)
                }
            }
        })) { TailnetRow(tailnet) { fleet.open(Panel.Tailscale) } }
    if (naming) NameAlert(t(here(R.string.net_name_phone, R.string.net_name_tablet)), phone.name, phone.own, fleet.network::rename, { naming = false }, "phone-name",
        t(R.string.net_name_about))
}

/** What one press puts on this phone: the computers of these [names]. */
internal class MoreToAdd(val names: List<String>, val comes: Boolean, val run: () -> Unit)

/** The page as it is seen: the map with what can be added under it, the computers in [rows], [why] for those that are not reached, by their names, and [anywhere], the way to
 * them from outside. */
@Composable
internal fun ComputersView(phone: MapDevice, devices: List<MapDevice>, more: MoreToAdd?, back: () -> Unit, add: () -> Unit, unreached: List<String>, why: (Int) -> Unit,
    rows: (@Composable () -> Unit)?, anywhere: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxSize().testTag("computers-page"), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.computers), leading = { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.Plus, t(R.string.add_computer), Modifier.testTag("more-add-computer"), onClick = add)
        }
        // Its sides are narrow: so three names stand beside each other on a small phone.
        Column(Modifier.weight(1f).toEnd().fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
            if (rows == null) CopyText(t(R.string.start_pair), Modifier.widthIn(max = Measure.page).padding(12.dp))
            else {
                Group(Modifier.widthIn(max = Measure.page)) {
                    Column(Modifier.padding(horizontal = 8.dp).padding(top = 18.dp, bottom = 16.dp), Arrangement.spacedBy(18.dp), Alignment.CenterHorizontally) {
                        NetworkMap(phone, devices)
                        if (more != null) MainAction(more.names.singleOrNull()?.let { t(R.string.net_add_one, it) } ?: t(R.string.net_add_count, more.names.size),
                            Modifier.padding(horizontal = Measure.gap), "map-add-all", busy = more.comes, onClick = more.run)
                    }
                }
                Group(Modifier.widthIn(max = Measure.page)) { rows() }
            }
            if (unreached.isNotEmpty()) Group(Modifier.widthIn(max = Measure.page)) { WhyRow(unreached, why) }
            if (rows != null && anywhere != null) Group(Modifier.widthIn(max = Measure.page)) { anywhere() }
            Spacer(Modifier.height(12.dp + LocalEnd.current))
        }
    }
}

/** Asks each computer which Moonship it has. */
@Composable
private fun Versions(fleet: Fleet) {
    val hosts = fleet.saved
    LaunchedEffect(hosts.filter { it.interactive && it.board.able }.map { it.connectionId }) {
        // One of 0.29 or later tells it.
        for (host in hosts) if (host.interactive && host.board.able) host.scope.launch { host.said(Request.coreVersion())?.let { host.coreVersion = it.trim().take(32) } }
    }
}

/** The devices of the map: the computers of this phone as the list has them, and then what those have and the phone has not. */
@Composable
private fun devices(fleet: Fleet): List<MapDevice> {
    val met = HashSet<String>()
    val connected = t(R.string.connected)
    val comes = t(R.string.connecting)
    val renews = t(R.string.changes_updating)
    val away = t(R.string.not_connected)
    val add = t(R.string.net_add)
    val own = fleet.saved.map { host ->
        val reach = host.reach
        // One that is saved twice stands here twice, as it does in the list.
        MapDevice(listOfNotNull(host.profile.installation?.takeIf(met::add), host.id), visibleText(host.profile.name), host.profile.device, reach,
            when (reach) { Reach.Connected -> connected; Reach.Coming -> if (host.renews) renews else comes; else -> away }, "map-" + host.id) { fleet.open(Panel.Manage(host)) }
    }
    val more = fleet.network.offers.flatMap { offer ->
        offer.rows.mapNotNull { row ->
            val installation = row.installation?.takeIf(met::add) ?: return@mapNotNull null
            val coming = offer.comes(row)
            MapDevice(listOf(installation), visibleText(row.title), row.kind, if (coming) Reach.Coming else Reach.Offered, if (coming) comes else if (offer.ready) add else away,
                "map-add-" + row.name, press = if (offer.ready && !coming) ({ fleet.network.use(offer, row) }) else null)
        }
    }
    return remember { MapPlaces() }.order(own + more)
}

/** How it stands to this phone. While nothing can reach for it, for want of a network or of the computer in between, it is away, and so is one that does not answer. One that
 * knows this phone no more is away with those behind it, also where it still lets it sign in. */
internal val Computer.reach: Reach get() = when {
    neighbours.joining || connecting && !silent && phase != Phase.Waiting -> Reach.Coming
    online && !forgot -> Reach.Connected
    else -> Reach.Away
}

/** What a computer waits for from the person, where connecting it once more would not mend that. */
@Composable
private fun asks(host: Computer): String? = when {
    host.forgot -> t(here(R.string.net_forgot_under, R.string.net_forgot_under_tablet))
    host.online || host.connecting || host.first !== host -> null
    else -> when (host.wayBack) {
        WayBack.SignIn -> t(R.string.line_sign_in_needed)
        WayBack.Look -> t(R.string.line_another, host.profile.endpoint.networkHost)
        WayBack.Review -> t(R.string.net_restarted)
        else -> null
    }
}

/** The line under a computer's name, and its colour: what it waits for from the person, else how it stands and the [way] to it, and its Moonship once it is there. Its own
 * page ([whole]) has a row for each of these two. */
@Composable
internal fun standing(fleet: Fleet, host: Computer, whole: Boolean = false): Pair<String, Color> {
    asks(host)?.let { return it to ink.warning }
    val through = if (whole) null else host.through()
    val version = host.coreVersion?.takeIf { host.interactive && it.matches(Regex("""\d+\.\d+\.\d+.*""")) }
    val words = when {
        whole && host.online -> host.status()
        version != null -> runs(version, through != null, fleet.updates.newest)
        host.interactive && host.profile.isBridge && !host.board.able && host.projects.read -> t(R.string.more_version_before)
        host.online -> host.status()
        // Of one that waits for the computer in between only the way there is said: that one says what is the matter.
        else -> fleet.behind(host)?.let { return it to ink.muted } ?: host.standing().takeIf { through == null || host.awaits == null }
    }
    return listOfNotNull(through, words).joinToString(" · ") to ink.muted
}

/** How the connection stands. That one is tried again and again says nothing where it does not answer: it is not connected. */
@Composable
internal fun Computer.standing(): String = if (silent) t(R.string.not_connected) else status()

/** Which Moonship a computer runs, and whether that is to be updated, where [newest] is the newest there is. That it need not be is left unsaid [behind] the way there,
 * where the line would be too long with it. */
@Composable
internal fun runs(version: String, behind: Boolean, newest: String = BuildConfig.VERSION_NAME): String = when {
    olderThan(version, newest) -> t(R.string.more_version_update, version)
    behind -> "Moonship $version"
    else -> t(R.string.more_version_current, version)
}

/** A computer in a row: what it is, its name, how it stands, the one thing it needs by name, and "…" with what else can be done from here. A press opens its page. */
@Composable
private fun ComputerRow(fleet: Fleet, host: Computer, back: (Computer) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    val (line, colour) = standing(fleet, host)
    // One that does not answer is tried again by itself, and with a press at once.
    val needs = !host.neighbours.joining && (!host.connecting || host.silent) && (!host.online || host.forgot)
    fun act() = if (host.online && host.forgot) fleet.network.again(host) else back(host)
    val way = if (host.online && host.forgot) WayBack.Again else host.wayBack
    val name = visibleText(host.profile.name)
    // Two of one name are told apart by this. The way to one that is reached through another stands in its line.
    val account = host.profile.endpoint.account.takeIf { host.profile.own && fleet.saved.any { it !== host && visibleText(it.profile.name) == name } }
    ComputerFace(name, host.profile.device, host.reach, line, colour, host.id, Modifier.openBeside(host, card = true), account, if (needs) t(way.short) else null, act = ::act,
        open = { fleet.open(Panel.Manage(host)) }) {
        Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("more-computer-menu-${host.id}")) { menu = true }
        Menu(menu, { menu = false }) {
            if (host.interactive && !host.profile.isBridge) MenuChoice(R.string.home_new_shell, "more-computer-shell-${host.id}") {
                menu = false
                fleet.show(host)
                host.openShell()
            }
            if (host.interactive && host.projects.available) {
                MenuChoice(R.string.new_work_asked, "more-computer-new-work-${host.id}") { menu = false; fleet.newWork(host) }
                if (host.conversations.able) MenuChoice(R.string.home_resume, "more-computer-resume-${host.id}") { menu = false; fleet.resume(host) }
            }
            host.sleeping.quiet(fleet)?.takeIf { it.isNotEmpty() }?.let { quiet ->
                MenuChoice(R.string.sleep_quiet, "more-computer-sleep-${host.id}") { menu = false; host.sleeping.put(fleet, quiet, alone = false, ofList = false) }
            }
            MenuChoice(R.string.more_rename) { menu = false; naming = true }
            // The row has a word for one that does not answer. Here its trying is ended.
            val ends = if (host.online) !needs else host.wantsConnection
            MenuChoice(if (ends) R.string.disconnect else way.words, "more-computer-connect-${host.id}") {
                menu = false
                if (ends) host.disconnect() else act()
            }
            MenuChoice(R.string.more_remove, "more-computer-remove-${host.id}", danger = true) { menu = false; removing = true }
        }
    }
    if (naming) RenameComputer(host) { naming = false }
    if (removing) RemoveComputer(fleet, host) { removing = false }
}

/** The row as it is seen: [reach] is said by a dot; [needs] is the word for the one thing it needs, which stands beside the words, and under them where they have no room;
 * [end] is always at the end of the row. */
@Composable
internal fun ComputerFace(name: String, kind: DeviceKind, reach: Reach, line: String, colour: Color, id: String, modifier: Modifier = Modifier, account: String? = null,
    needs: String? = null, act: () -> Unit = {}, open: () -> Unit = {}, end: @Composable () -> Unit) {
    // What the dot says stands in words for whoever does not see it.
    val connected = t(R.string.connected).takeIf { reach == Reach.Connected && !line.startsWith(it) }
    Row(modifier.fillMaxWidth().clickable(role = Role.Button, onClick = open).semantics(mergeDescendants = true) {}.testTag("more-computer-$id").padding(start = 17.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Glyph(kind.sign, tint = if (reach == Reach.Connected) ink.text else ink.muted, size = 22.dp.grown())
        WordsAndEnd(Type.body, Modifier.weight(1f).padding(start = 15.dp), gap = 4.dp, around = ROOM, below = -ROOM, hang = Measure.margin, most = 3,
            end = needs?.let { word -> { Word(word, "computer-act-$id", run = act) } }) {
            Column(Modifier.heightIn(min = 60.dp).padding(vertical = ROOM), Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
                NameText(name, style = Type.body.copy(fontWeight = FontWeight.Medium, lineHeight = Type.row.lineHeight))
                if (account != null) NameText(account, color = ink.muted, style = Type.second)
                DotLine(line, reach.colour(ink), Modifier.testTag("computer-line-$id"), colour, connected)
            }
        }
        Box { end() }
    }
}

/** What the words of a row keep free over and under themselves. */
private val ROOM = 10.dp

/** What divides two computers begins where their words do. */
@Composable
internal fun Between() = Rule(32.dp + 22.dp.grown())

/** Asks what a computer is called on this phone. Left empty it is what it calls itself. */
@Composable
internal fun RenameComputer(host: Computer, dismiss: () -> Unit) {
    val value = host.profile
    val own = host.neighbours.answer?.here?.name?.let(::labelled) ?: value.through.firstOrNull()?.title ?: value.endpoint.networkHost
    NameAlert(t(R.string.net_rename, visibleText(value.name)), value.name, own, { name ->
        val changed = host.profile.copy(name = labelled(name) ?: own)
        if (changed.valid) host.change(changed)
    }, dismiss, "computer-name")
}

/** What becomes of this phone on a computer that a person takes off it. */
internal enum class After(@param:StringRes val phone: Int, @param:StringRes val tablet: Int) {
    /** It is told, and removes the phone as well. */
    Forgets(R.string.net_forgets, R.string.net_forgets_tablet),
    /** It cannot be told: it is away. */
    Away(R.string.net_shows_on, R.string.net_shows_on_tablet),
    /** It cannot be told: its Moonship does not know that word yet. */
    Older(R.string.net_goes_on, R.string.net_goes_on_tablet),
}

/** Nothing is said of a computer that has no row for this phone: one that is only reached over another, and an older one where the phone just signs in. It is [listed]
 * where the computer knew it, or let it in by a code. */
internal fun after(own: Boolean, hears: Boolean, online: Boolean, listed: Boolean): After? = when {
    hears -> After.Forgets
    !own || !listed -> null
    !online -> After.Away
    else -> After.Older
}

/** Asks before a computer leaves this phone, and says what goes with it and what becomes of the phone there. */
@Composable
internal fun RemoveComputer(fleet: Fleet, host: Computer, dismiss: () -> Unit) {
    val value = host.profile
    val name = visibleText(value.name)
    val along = fleet.network.behind(host).map { visibleText(it.profile.name) }
    val stays = value.through.mapNotNull { fleet.lookup(it.by) }.map { visibleText(it.profile.name) }.distinct()
    val lines = buildList {
        if (value.own) add(t(R.string.forget_body))
        if (along.size == 1) add(t(here(R.string.net_along_one, R.string.net_along_one_tablet), along.single()))
        else if (along.isNotEmpty()) add(t(here(R.string.net_along_more, R.string.net_along_more_tablet), inWords(along)))
        if (stays.isNotEmpty()) add(t(R.string.net_stays, inWords(stays)))
        after(value.own, host.neighbours.hears, host.online, value.told.known != null || value.access != null || value.link != null)?.let { add(t(here(it.phone, it.tablet), name)) }
    }
    AskBeside(t(R.string.forget_title, name), listOf(Answer(t(R.string.remove), "computer-remove-now") { fleet.forget(host) }), dismiss, "computer-remove", lines)
}
