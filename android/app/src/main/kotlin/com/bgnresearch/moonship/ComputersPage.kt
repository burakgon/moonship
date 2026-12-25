package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.TurningRing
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

/** The computers: each with how it stands and what it needs, those that they have for this phone, and this phone by the name that they show. */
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
    val offers = fleet.network.offers
    val unreached = fleet.saved.filter { it.unreached }
    ComputersView(visibleText(phone.name), phone.kind, { naming = true }, offers.flatMap { offer ->
        offer.rows.map { row -> OfferedComputer(row.installation ?: row.name, row.name, visibleText(row.title), row.kind, visibleText(offer.host.profile.name), offer.comes(row),
            if (offer.ready) ({ fleet.network.use(offer, row) }) else null) }
    }, { for (offer in offers) if (offer.ready) fleet.network.use(offer) }, fleet::back, { fleet.open(Panel.Add) },
        unreached.map { visibleText(it.profile.name) }, { fleet.open(Panel.Why(unreached[it])) }, if (fleet.saved.isEmpty()) null else ({
        fleet.saved.forEachIndexed { at, host ->
            key(host.id) {
                if (at > 0) Between()
                ComputerRow(fleet, host, back)
            }
        }
    }))
    if (naming) NameAlert(t(here(R.string.net_name_phone, R.string.net_name_tablet)), phone.name, phone.own, fleet.network::rename, { naming = false }, "phone-name",
        t(R.string.net_name_about))
}

/** A computer that is not on this phone, though the one called [by] is connected with it, by the name [id]. While that one is away nothing can [add] it. */
internal class OfferedComputer(val key: String, val id: String, val name: String, val kind: DeviceKind, val by: String, val comes: Boolean, val add: (() -> Unit)?)

/** The page as it is seen: the computers on this phone in [rows], and [why] for those that are not reached, by their names; what one press each, or one for [all], would put
 * on it too; and this phone by its [name]. */
@Composable
internal fun ComputersView(name: String, kind: DeviceKind, rename: () -> Unit, offered: List<OfferedComputer>, all: () -> Unit, back: () -> Unit, add: () -> Unit,
    unreached: List<String>, why: (Int) -> Unit, rows: (@Composable () -> Unit)?) {
    Column(Modifier.fillMaxSize().testTag("computers-page"), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.computers), leading = { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.Plus, t(R.string.add_computer), Modifier.testTag("more-add-computer"), onClick = add)
        }
        Column(Modifier.weight(1f).toEnd().fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
            if (rows == null) CopyText(t(R.string.start_pair), Modifier.widthIn(max = Measure.page).padding(12.dp))
            else Group(Modifier.widthIn(max = Measure.page)) { rows() }
            if (unreached.isNotEmpty()) Group(Modifier.widthIn(max = Measure.page)) { WhyRow(unreached, why) }
            if (offered.isNotEmpty()) Group(Modifier.widthIn(max = Measure.page)) {
                offered.forEachIndexed { at, one ->
                    key(one.key) {
                        if (at > 0) Between()
                        ComputerFace(one.name, one.kind, Reach.Offered, t(R.string.net_has_it, one.by), ink.muted, "offered-" + one.id,
                            needs = t(R.string.net_add).takeIf { one.add != null }, spoken = t(R.string.net_add_one, one.name), busy = one.comes, act = { one.add?.invoke() })
                    }
                }
                val ready = offered.filter { it.add != null }
                if (ready.size > 1) Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 4.dp, bottom = 16.dp), Alignment.Center) {
                    MainAction(t(R.string.net_add_count, ready.size), tag = "computers-add-all", busy = ready.all { it.comes }, enabled = ready.none { it.comes }, onClick = all)
                }
            }
            if (rows != null) Column(Modifier.widthIn(max = Measure.page), Arrangement.spacedBy(8.dp)) {
                Group { Fact(t(here(R.string.net_this_phone, R.string.net_this_tablet)), name, Modifier.testTag("more-computer-phone"), kind.sign, rename) }
                CopyText(t(R.string.net_name_about), Modifier.padding(horizontal = 17.dp))
            }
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
        for (host in hosts) if (host.interactive && host.board.able) host.scope.launch {
            host.coreVersion = try { (host.request(Request.coreVersion()) as? Reply.Text)?.text?.trim()?.take(32) } catch (cancelled: CancellationException) { throw cancelled }
                catch (_: Exception) { null }
        }
    }
}

/** How it stands to this phone. While nothing can reach for it, for want of a network or of the computer in between, it is away, and so is one that does not answer. */
internal val Computer.reach: Reach get() = when {
    neighbours.joining || connecting && !silent && phase != Phase.Waiting -> Reach.Coming
    online -> Reach.Connected
    else -> Reach.Away
}

/** What a computer waits for from the person, where connecting it once more would not mend that. */
@Composable
private fun asks(host: Computer): String? = when {
    host.forgot -> t(here(R.string.net_forgot, R.string.net_forgot_tablet), visibleText(host.profile.name))
    host.online || host.connecting || host.first !== host -> null
    else -> when (host.wayBack) {
        WayBack.SignIn -> t(R.string.line_sign_in_needed)
        WayBack.Look -> t(R.string.line_another, host.profile.endpoint.networkHost)
        WayBack.Review -> t(R.string.net_restarted)
        else -> null
    }
}

/** The line under a computer's name, and its colour: what it waits for from the person, else how it stands and the [way] to it, and its Moonship once it is there. */
@Composable
internal fun standing(fleet: Fleet, host: Computer, way: Boolean = true): Pair<String, Color> {
    asks(host)?.let { return it to ink.warning }
    val through = if (way) host.through() else null
    val version = host.coreVersion?.takeIf { host.interactive && it.matches(Regex("""\d+\.\d+\.\d+.*""")) }
    val words = when {
        version != null -> runs(version, through != null)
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

/** Which Moonship a computer runs, and whether that is to be updated. That it need not be is left unsaid [behind] the way there, where the line would be too long with it. */
@Composable
internal fun runs(version: String, behind: Boolean): String = when {
    olderThan(version, BuildConfig.VERSION_NAME) -> t(R.string.more_version_update, version)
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

/** The row as it is seen: [reach] is said by a dot; [needs] is the word for the one thing it needs, called [spoken] for whoever does not see the row, or a ring while that
 * is [busy]. It stands beside the words, and under them where they have no room; [end] is always at the end of the row. */
@Composable
internal fun ComputerFace(name: String, kind: DeviceKind, reach: Reach, line: String, colour: Color, id: String, modifier: Modifier = Modifier, account: String? = null,
    needs: String? = null, spoken: String? = needs, busy: Boolean = false, act: () -> Unit = {}, open: (() -> Unit)? = null, end: (@Composable () -> Unit)? = null) {
    // What the dot says stands in words for whoever does not see it.
    val connected = t(R.string.connected).takeIf { reach == Reach.Connected && !line.startsWith(it) }
    Row(modifier.fillMaxWidth().then(if (open == null) Modifier else Modifier.clickable(role = Role.Button, onClick = open)).semantics(mergeDescendants = true) {}
        .testTag("more-computer-$id").padding(start = 17.dp, end = if (busy || needs != null || end != null) 0.dp else 17.dp), verticalAlignment = Alignment.CenterVertically) {
        Glyph(kind.sign, tint = if (reach == Reach.Connected) ink.text else ink.muted, size = 22.dp.grown())
        WordsAndEnd(Type.body, Modifier.weight(1f).padding(start = 15.dp), gap = 4.dp, around = ROOM, below = -ROOM, hang = Measure.margin, most = 3, end = if (!busy && needs == null) null else ({
            if (busy) t(R.string.connecting).let { words -> Box(Modifier.size(Measure.target).semantics { contentDescription = words }, Alignment.Center) { TurningRing(size = 18.dp) } }
            else if (needs != null) Word(needs, "computer-act-$id", spoken ?: needs, act)
        })) {
            Column(Modifier.heightIn(min = 60.dp).padding(vertical = ROOM), Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
                NameText(name, style = Type.body.copy(fontWeight = FontWeight.Medium, lineHeight = Type.row.lineHeight))
                if (account != null) NameText(account, color = ink.muted, style = Type.second)
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    // Beside the first line, however many there are.
                    val dot = reach.dot()
                    if (dot != null) Box(Modifier.height(with(LocalDensity.current) { Type.second.lineHeight.toDp() }), Alignment.Center) {
                        Box(Modifier.size(7.dp).background(dot, CircleShape).semantics { if (connected != null) contentDescription = connected })
                    }
                    NameText(line, Modifier.testTag("computer-line-$id"), color = colour, style = Type.second)
                }
            }
        }
        if (end != null) Box { end() }
    }
}

/** What the words of a row keep free over and under themselves. */
private val ROOM = 10.dp

/** What divides two computers begins where their words do. */
@Composable
internal fun Between() = Rule(32.dp + 22.dp.grown())

/** The dot of a computer beside words. One that is not on this phone has none. */
@Composable
internal fun Reach.dot(): Color? = when (this) {
    Reach.Connected -> ink.good
    Reach.Coming -> ink.warning
    Reach.Away -> ink.quiet
    Reach.Offered -> null
}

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
        after(value.own, host.neighbours.hears, host.online, value.told.known != null || value.access != null)?.let { add(t(here(it.phone, it.tablet), name)) }
    }
    AskBeside(t(R.string.forget_title, name), listOf(Answer(t(R.string.remove), "computer-remove-now") { fleet.forget(host) }), dismiss, "computer-remove", lines)
}
