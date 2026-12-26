package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Capsule
import com.bgnresearch.moonship.kit.CardPress
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.card
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** What can be pressed wherever Tailscale stands. */
internal class TailnetActs(val signIn: () -> Unit = {}, val use: (Boolean) -> Unit = {}, val again: () -> Unit = {}, val copy: (String) -> Unit = {}, val signOut: () -> Unit = {},
    val add: () -> Unit = {})

/** How it stands now. */
@Composable
internal fun PhoneTailnet.stand(): TailnetStand {
    val state by Tailnet.state.collectAsStateWithLifecycle()
    return TailnetStand(state, signingIn, paused, broken, leaving)
}

@Composable
internal fun tailnetActs(fleet: Fleet): TailnetActs {
    val context = LocalContext.current
    val tailnet = fleet.app.tailnet
    return remember(fleet, context) {
        TailnetActs(tailnet::signIn, tailnet::use, tailnet::again, { context.copy(it); fleet.notice = R.string.copied }, tailnet::signOut) {
            fleet.open(DiscoveryPage(fleet, DiscoveryMode.Tailscale))
        }
    }
}

/** Tailscale in the app: one press signs in, and the computers of that network are reached from anywhere. Then who is signed in, how it stands, and the way out. */
@Composable
internal fun TailnetScreen(fleet: Fleet) {
    val tailnet = fleet.app.tailnet
    TailnetView(tailnet.stand(), tailnetActs(fleet), fleet::back)
    if (tailnet.untold) SignedOutUntold { tailnet.untold = false }
}

/** The page as it is seen. */
@Composable
internal fun TailnetView(stand: TailnetStand, acts: TailnetActs, back: () -> Unit) {
    var asks by rememberSaveable { mutableStateOf(false) }
    val state = stand.state
    val own = here(R.string.tailscale_phone, R.string.tailscale_phone_tablet)
    Column(Modifier.fillMaxSize().testTag("tailscale-page")) {
        PageHead("Tailscale", back = back)
        LazyColumn(Modifier.weight(1f).fillMaxWidth().then(if (stand.signedIn) Modifier.toEnd() else Modifier),
            contentPadding = PaddingValues(bottom = if (stand.signedIn) 12.dp + LocalEnd.current else FOOT_FADE)) {
            if (!stand.signedIn) card("about", apart = Measure.gap) {
                row("about") {
                    Column(Modifier.padding(horizontal = Measure.inset, vertical = 16.dp), Arrangement.spacedBy(Measure.gap)) {
                        NameText(t(R.string.tailscale_anywhere), style = Type.heading)
                        NameText(t(here(R.string.tailscale_about, R.string.tailscale_about_tablet)), color = ink.muted)
                        Trouble(stand)
                    }
                }
            } else {
                card("use", apart = Measure.gap) {
                    row("use") { UseRow(stand, acts.use) }
                    if (stand.need != null) row("need") { Need(stand, acts, Modifier.padding(horizontal = Measure.inset, vertical = 12.dp)) }
                }
                card("who") {
                    if (state.account.isNotEmpty()) fact("account", R.string.panel_account, visibleText(state.account))
                    if (state.name.isNotEmpty()) fact("name", own, visibleText(state.name))
                    if (state.address.isNotEmpty()) fact("address", R.string.net_address, state.address)
                }
                if (stand.on) card("add") { row("add") { CardPress(t(R.string.tailscale_add), "tailscale-add", onClick = acts.add) } }
                card("out") { row("out") { SignOutRow(!stand.leaving) { asks = true } } }
            }
        }
        if (!stand.signedIn) PageFoot { MainAction(t(stand.signIn), tag = SIGN_IN, busy = stand.signingIn, onClick = acts.signIn) }
    }
    if (asks) AskBeside(t(R.string.tailscale_leave), listOf(Answer(t(R.string.tailscale_sign_out), "tailscale-out-now", run = acts.signOut)), { asks = false }, "tailscale-out",
        listOf(t(here(R.string.tailscale_leave_about, R.string.tailscale_leave_about_tablet))))
}

/** The switch, and under its name how it stands. */
@Composable
private fun UseRow(stand: TailnetStand, use: (Boolean) -> Unit) =
    WordsAndEnd(Type.body, Modifier.fillMaxWidth().toggleable(stand.used, !stand.leaving, Role.Switch, onValueChange = use).testTag("tailscale-use").padding(horizontal = Measure.inset, vertical = 10.dp),
        gap = 16.dp, end = { OnOff(stand.used, enabled = !stand.leaving) }) {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            NameText(t(R.string.tailscale_use), style = Type.body)
            StandLine(stand)
        }
    }

@Composable
private fun SignOutRow(enabled: Boolean, press: () -> Unit) =
    Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).clickable(enabled, role = Role.Button, onClick = press).testTag("tailscale-sign-out").padding(horizontal = Measure.inset, vertical = 12.dp),
        contentAlignment = Alignment.CenterStart) { NameText(t(R.string.tailscale_sign_out), color = if (enabled) ink.danger else ink.muted, style = Type.body) }

/** Here nothing of it is left; the network goes on listing this phone. */
@Composable
private fun SignedOutUntold(read: () -> Unit) = AlertDialog(read, { DialogAnswer(t(R.string.ok), "tailscale-untold-ok", onClick = read) }, Modifier.testTag("tailscale-untold"),
    title = { NameText(t(here(R.string.tailscale_left, R.string.tailscale_left_tablet)), style = Type.title) },
    text = { NameText(t(here(R.string.tailscale_untold, R.string.tailscale_untold_tablet)), color = ink.muted) })

/** How it stands, with its dot. */
@Composable
private fun StandLine(stand: TailnetStand) = DotLine(t(stand.words), if (stand.on && stand.used) ink.good else if (stand.asks) ink.warning else ink.quiet, Modifier.testTag("tailscale-stand"),
    if (stand.asks) ink.warning else ink.muted)

/** A dot, and beside it in words what it says. */
@Composable
internal fun DotLine(words: String, dot: Color, modifier: Modifier = Modifier, colour: Color = ink.muted, spoken: String? = null) = Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
    // Beside the first line, however many there are.
    Box(Modifier.height(with(LocalDensity.current) { Type.second.lineHeight.toDp() }), Alignment.Center) {
        Box(Modifier.size(7.dp).background(dot, CircleShape).semantics { if (spoken != null) contentDescription = spoken })
    }
    NameText(words, modifier, color = colour, style = Type.second)
}

/** The way to the page, and how it stands there. Whoever never signed in reads what it is good for. */
@Composable
internal fun TailnetRow(stand: TailnetStand, open: () -> Unit) =
    Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = open).semantics(mergeDescendants = true) {}.testTag("computers-tailscale").heightIn(min = 60.dp)
        .padding(horizontal = 17.dp, vertical = 10.dp), Arrangement.spacedBy(15.dp), Alignment.CenterVertically) {
        Glyph(G.Network, tint = ink.text, size = 22.dp.grown())
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            NameText("Tailscale", style = Type.body.copy(fontWeight = FontWeight.Medium, lineHeight = Type.row.lineHeight))
            if (stand.signedIn || stand.signingIn) StandLine(stand) else NameText(t(R.string.tailscale_anywhere), color = ink.muted, style = Type.second)
        }
        Glyph(G.ChevronRight, tint = ink.quiet, size = 17.dp)
    }

/** Where a computer is not reached that one of its [hosts] says to be of a Tailscale network: what brings this phone there. Nothing where it is there, or on its way. */
@Composable
internal fun TailnetOffer(fleet: Fleet, hosts: List<String>, modifier: Modifier = Modifier) {
    val stand = fleet.app.tailnet.stand()
    if (!stand.on && ofTailnet(hosts)) TailnetOffer(stand, tailnetActs(fleet), modifier)
}

@Composable
private fun ofTailnet(hosts: List<String>): Boolean {
    val ours by produceState(false, hosts) {
        value = withContext(Dispatchers.IO) { try { hosts.any(Tailnet::has) } catch (_: LinkException) { false } }
    }
    return ours
}

/** The same as it is seen. */
@Composable
internal fun TailnetOffer(stand: TailnetStand, acts: TailnetActs, modifier: Modifier = Modifier) {
    if (stand.signedIn) TailnetAway(stand, acts, modifier)
    else Offered(modifier) {
        Quiet(t(here(R.string.tailscale_apart, R.string.tailscale_apart_tablet)))
        Way(t(stand.signIn), SIGN_IN, stand.signingIn, acts.signIn)
        Trouble(stand)
    }
}

/** Signed in, and yet not in the network: what brings the phone there. */
@Composable
internal fun TailnetAway(stand: TailnetStand, acts: TailnetActs, modifier: Modifier = Modifier) {
    if (stand.need != null) Need(stand, acts, modifier)
    else if (!stand.used) Offered(modifier) {
        Quiet(t(R.string.tailscale_off))
        Way(t(R.string.tailscale_use), "tailscale-use") { acts.use(true) }
    }
}

/** Signing in, where that is what a place is for. */
@Composable
internal fun TailnetSignIn(stand: TailnetStand, acts: TailnetActs) = Offered(Modifier) {
    Quiet(t(here(R.string.tailscale_once, R.string.tailscale_once_tablet)))
    MainAction(t(stand.signIn), Modifier.align(Alignment.CenterHorizontally), SIGN_IN, stand.signingIn, onClick = acts.signIn)
    Trouble(stand)
}

/** What a person has to do before the network lets the phone reach anything. */
@Composable
private fun Need(stand: TailnetStand, acts: TailnetActs, modifier: Modifier) = Offered(modifier.testTag("tailscale-need")) {
    when (stand.need) {
        TailnetNeed.Approval -> Quiet(t(here(R.string.tailscale_approval, R.string.tailscale_approval_tablet)))
        TailnetNeed.Signature -> {
            Quiet(t(here(R.string.tailscale_signature, R.string.tailscale_signature_tablet)))
            if (stand.state.command.isNotEmpty()) {
                SelectionContainer { Text(stand.state.command, Modifier.testTag("tailscale-command"), color = ink.text, style = Type.code) }
                Way(t(R.string.chat_copy_command), "tailscale-copy") { acts.copy(stand.state.command) }
            }
        }
        TailnetNeed.SignIn -> {
            Quiet(t(R.string.tailscale_expired))
            Way(t(stand.signIn), SIGN_IN, stand.signingIn, acts.signIn)
            Trouble(stand)
        }
        TailnetNeed.Again -> {
            Trouble(stand)
            Way(t(R.string.kit_try_again), "tailscale-again", press = acts.again)
        }
        null -> Unit
    }
}

@Composable
private fun Offered(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) = Column(modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), content = content)

@Composable
private fun Quiet(words: String) = NameText(words, color = ink.muted, style = Type.second)

/** A quiet button under words, as wide as its own. */
@Composable
private fun Way(words: String, tag: String, busy: Boolean = false, press: () -> Unit) =
    Capsule(words, ink.text.copy(alpha = .12f), ink.text, Modifier, tag, enabled = !busy, busy = busy, wide = false, onClick = press)

/** Why it did not begin. */
@Composable
private fun Trouble(stand: TailnetStand) {
    val words = stand.trouble?.let { t(it) } ?: return
    val whole = listOf(words, visibleText(stand.state.why)).filter(String::isNotEmpty).joinToString(" ")
    NameText(whole, Modifier.testTag("tailscale-trouble").tells(whole), color = ink.danger, style = Type.second)
}

/** What nothing answered is tried [again] by itself as soon as the phone is in the person's network: nobody presses once more. */
@Composable
internal fun GoesOn(fleet: Fleet, form: TaskPanel, again: () -> Unit) {
    val on = fleet.app.tailnet.stand().on
    LaunchedEffect(on, form.silent) {
        if (!form.silent) return@LaunchedEffect
        if (!on) form.waits = true
        else if (form.waits) again()
    }
}

/** Of the button that opens the page which signs in, wherever it stands. */
internal const val SIGN_IN = "tailscale-sign-in"

/** The computers of the network as this phone sees them itself, those that are online first; [saved]: one that is on this phone already. Under them the way to the page that
 * says whose network it is: a person who has no computer yet has no other. */
internal fun LazyListScope.tailnetComputers(stand: TailnetStand, acts: TailnetActs, query: String, search: (String) -> Unit, saved: (Tailnet.Machine) -> Boolean,
    choose: (Tailnet.Machine) -> Unit, open: () -> Unit) {
    val all = stand.state.choices
    val wanted = ClientSearch(query)
    val rows = all.filter { wanted.score(it.name, it.address) != null }
    // More of them than fit on a screen: only then they are worth a filter.
    if (all.size > MANY) item("filter") { Field(query, t(R.string.search), Modifier.testTag("discover-filter"), icon = G.Search, change = search) }
    items(rows, key = { "tailnet/" + it.id }) { one ->
        val here = saved(one)
        Group(if (one.online) Modifier else Modifier.alpha(.6f)) {
            Detail(visibleText(one.name), Modifier.testTag("tailnet-" + one.name), subtitle = one.address + " · " + t(one.words(here)), icon = if (here) G.CircleCheck else G.Laptop,
                tone = ink.muted) { choose(one) }
        }
    }
    if (!stand.on) item("stand") {
        if (stand.used && stand.need == null) Row(Modifier.fillMaxWidth().heightIn(min = Measure.target), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            TurningRing(size = 18.dp, tint = ink.muted)
            NameText(t(R.string.home_connecting), color = ink.muted)
        } else TailnetAway(stand, acts)
    } else if (rows.isEmpty()) item("none") { Quiet(t(if (all.isEmpty()) R.string.tailscale_none else R.string.tailscale_no_match)) }
    item("whose") { Group { TailnetRow(stand, open) } }
}

private const val MANY = 8
