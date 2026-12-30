package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Type
import kotlin.math.roundToLong

/** How one that is not there stands, in a word or two. While its Moonship is updated it is away for a moment, and nobody has to do anything. */
@get:StringRes
internal val Computer.awayWord get() = if (renews) R.string.changes_updating else if (connecting) R.string.home_connecting else R.string.not_connected

@Composable
internal fun Computer.status(): String = t(if (renews && !online) awayWord else when (phase) {
    Phase.Idle -> R.string.not_connected
    Phase.Connecting -> R.string.connecting
    Phase.Verifying -> R.string.verifying
    Phase.Online -> R.string.connected
    Phase.Recovering -> R.string.reconnecting
    // One that waits for the computer in between has a network all the same.
    Phase.Waiting -> if (awaits != null) R.string.not_connected else R.string.wait_network
    Phase.Stopped -> if (failure == Failure.Keeper) R.string.review_keeper else R.string.not_connected
})

@Composable
internal fun Computer.indicator(): Color = when {
    online -> ink.good
    connecting && !silent || phase == Phase.Stopped -> ink.warning
    else -> ink.quiet
}

/** One computer: how it stands and the way to it, what it needs, and all that can be changed about it. What carries its connection stands on a page of its own. */
@Composable
internal fun Manage(fleet: Fleet, host: Computer) {
    val p = host.profile
    val name = visibleText(p.name)
    var forget by remember { mutableStateOf(false) }
    var clear by remember { mutableStateOf(false) }
    var label by remember(p.name) { mutableStateOf(p.name) }
    val connect = connecting(fleet, fleet::connect)
    val back = waysBack(fleet)
    Page(name, fleet::back) {
        val (line, colour) = standing(fleet, host, whole = true)
        val matter = if (host.online && host.forgot) t(here(R.string.net_forgot, R.string.net_forgot_tablet), name) else if (!host.online && !host.connecting) why(host) else null
        Group {
            // What it waits for from the person stands under this in full.
            val stands = host.standing()
            Detail(stands, Modifier.testTag("manage-status"), subtitle = line.takeIf { it != stands && (matter == null || colour != ink.warning) }, icon = p.device.sign, tone = host.indicator())
            if (p.isBridge) {
                Rule()
                Fact(t(R.string.connection), host.through() ?: t(R.string.net_directly), Modifier.testTag("manage-connection"), G.Network)
                fleet.updates.standing(host)?.let {
                    Rule()
                    Fact("Moonship", said(it), Modifier.testTag("manage-moonship"), G.Download) { fleet.openUpdates(host) }
                }
            }
            Rule()
            Detail(t(R.string.net_details), Modifier.testTag("manage-details"), icon = G.Activity) { fleet.open(Panel.Details(host)) }
            if (host.unreached) {
                Rule()
                Detail(t(R.string.net_why), Modifier.testTag("manage-why"), icon = G.CircleQuestionMark) { fleet.open(Panel.Why(host)) }
            }
            if (host.pageProfiles.list != null) {
                Rule()
                Detail(t(R.string.web_profiles), Modifier.testTag("manage-page-profiles"), icon = G.User) { fleet.open(PageProfilesPage(host)) }
            }
            Rule()
            Detail(t(R.string.web_clear), Modifier.testTag("manage-clear"), icon = G.Globe) { clear = true }
        }
        ErrorNote(matter)
        if (host.online && host.forgot) Action(t(R.string.net_again), Modifier.testTag("manage-again"), G.RefreshCw, busy = host.neighbours.joining) { fleet.network.again(host) }
        if (host.hidesScreens) CopyText(t(here(R.string.net_screens, R.string.net_screens_tablet), name), Modifier.testTag("manage-screens"))
        if (host.online && host.neighbours.older) UpdateSentence(t(R.string.net_older, name), Modifier.testTag("manage-older"), style = Type.second) { fleet.openUpdates(host) }
        // The name keeps what is typed when the field is left.
        fun keep() {
            val changed = p.copy(name = label.trim())
            if (changed.valid && changed.name != host.profile.name) host.change(changed)
        }
        Field(label, t(R.string.name), Modifier.testTag("manage-name").onFocusChanged { if (!it.isFocused) keep() },
            submit = ::keep) { label = it }
        val latest by rememberUpdatedState(::keep)
        DisposableEffect(host) { onDispose { latest() } }
        Group {
            Toggle(t(R.string.connect_on_launch), p.automatic, Modifier.testTag("manage-launch"), icon = G.Plug) { host.change(p.copy(automatic = it)) }
            Rule()
            // One that is reached over another computer gets an address of its own here, and stays the one it is.
            Detail(t(if (p.own) R.string.net_address else R.string.net_address_enter), Modifier.testTag("manage-address"), subtitle = p.endpoint.account.takeIf { p.own }, icon = G.Server) {
                fleet.open(Address(host))
            }
            if (p.own && (p.supportsAlternate || p.alternate.isNotEmpty())) {
                Rule()
                Detail(t(R.string.address_alt), Modifier.testTag("manage-alternate"), subtitle = p.alternate.ifEmpty { t(R.string.alternate_hint) }, icon = G.Network,
                    onClick = if (p.supportsAlternate) ({ fleet.open(AlternateAddress(host)) }) else null)
            }
            if (p.endpoint.fingerprints.isNotEmpty()) {
                Rule()
                Detail(t(R.string.sign_in_again), Modifier.testTag("manage-login"), icon = G.KeyRound) { fleet.signIn(host) }
            }
        }
        if (!host.wantsConnection || host.silent) {
            // What there is to look at stands on this very page.
            val way = host.wayBack.takeUnless { it == WayBack.Look && host.first === host } ?: WayBack.Connect
            Action(t(way.words), Modifier.testTag("manage-connect"), G.LogIn) { if (way == WayBack.Connect) connect(host) else back(host) }
        }
        if (host.wantsConnection) Action(t(R.string.disconnect), Modifier.testTag("manage-disconnect"), G.LogOut, secondary = true) { host.disconnect() }
        Action(t(R.string.remove_computer), Modifier.testTag("manage-forget"), G.Trash, danger = true) { forget = true }
        if (forget) RemoveComputer(fleet, host) { forget = false }
        if (clear) AskBeside(t(R.string.web_clear_title), listOf(Answer(t(R.string.clear), "clear-now") { PageStore.clear(fleet.app, host.id) }), { clear = false }, "clear",
            listOf(t(here(R.string.web_clear_about, R.string.web_clear_about_tablet), name)))
    }
}

/** What carries the connection, by its own name. */
internal val Connected.carrier: String get() = if (direct != null) "Direct · QUIC" else "SSH"

/** The same of the one that a computer has now, and whether a relay hands on what this phone and the computer say to each other. */
internal val Computer.carrier: String? get() = link?.let { if (overRelay) "Relay · QUIC" else it.carrier }

/** Where that leads: an address, or the relay that hands it on. */
internal val Computer.leadsTo: String? get() = link?.let { value -> value.host.ifEmpty { if (value.through == null) roadBy.orEmpty() else "" } }?.ifEmpty { null }

/** What carries a computer's connection, and what this phone may do there by itself: for whoever wants to know it exactly. */
@Composable
internal fun Details(fleet: Fleet, host: Computer) {
    val p = host.profile
    val here = (fleet.panel as? Panel.Details)?.host === host && !fleet.locked
    var revoke by remember(host, p.access, host.connectionId) { mutableStateOf(false) }
    var removeDirect by remember(host, p.access) { mutableStateOf(false) }
    var authorize by remember(host.connectionId, p.greeting, p.access) { mutableStateOf(false) }
    Page(t(R.string.net_details), fleet::back, visibleText(p.name)) {
        val link = host.link
        // Over another computer it goes as the connection with that one does.
        val carries = if (link?.through == null) host else host.hop
        Group {
            Detail(if (link == null) host.standing() else listOfNotNull(host.through(), carries?.carrier).joinToString(" · "), Modifier.testTag("details-carrier"),
                subtitle = carries?.leadsTo ?: p.mode.label, icon = G.Network, tone = host.indicator())
            Rule()
            Detail(t(R.string.diagnostics), Modifier.testTag("details-diagnostics"), icon = G.Activity) { fleet.open(Panel.Diagnostics(host)) }
        }
        if (p.isBridge && p.own && p.simpleRoute && (p.link != null || p.access != null || p.canEnroll)) Group {
            if (p.link != null) {
                // The computer lists this phone, and takes it away there.
                DirectSummary(fleet, host)
            } else if (p.access != null) {
                DirectSummary(fleet, host)
                if (p.canEnroll) {
                    Rule()
                    Detail(t(R.string.revoke), Modifier.testTag("manage-revoke"), icon = G.LinkBroken, enabled = host.interactive && host.canUseSSH && !host.revoking,
                        danger = true) { revoke = true }
                    if (host.revoking) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (host.revocationUnconfirmed) ErrorNote(t(R.string.direct_unconfirmed))
                    Rule()
                    Detail(t(R.string.forget_direct), Modifier.testTag("manage-forget-direct"),
                        icon = G.Trash, danger = true, enabled = !host.revoking) { removeDirect = true }
                }
            } else {
                Detail("Moonship Direct", Modifier.testTag("manage-direct"), subtitle = t(R.string.route_enroll_note), icon = G.Radio,
                    enabled = host.interactive && host.canUseSSH && !host.enrolling) { authorize = true }
                if (host.enrolling) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
        if (p.endpoint.fingerprints.isNotEmpty()) Fingerprints(p)
        if (authorize) Confirm("Moonship Direct", t(R.string.route_enroll_review, p.endpoint.account),
            t(R.string.connect), { authorize = false }) {
            authorize = false
            if (here && host.interactive) host.enroll(false)
        }
        if (revoke) Confirm(t(R.string.revoke_direct), p.endpoint.account,
            t(R.string.revoke), { revoke = false }, danger = true) {
            revoke = false
            if (host.profile.access == p.access && here && host.interactive) host.revoke(false)
        }
        if (removeDirect) Confirm(t(R.string.forget_direct), t(R.string.direct_forget_note, visibleText(p.name)),
            t(R.string.remove), { removeDirect = false }, danger = true) {
            removeDirect = false
            if (host.profile.access == p.access && here) host.revoke(true)
        }
    }
}

@Composable
internal fun Diagnostics(fleet: Fleet, host: Computer) {
    val context = LocalContext.current
    val health = host.health
    Page(t(R.string.diagnostics), fleet::back, host.profile.name) {
        Group {
            Detail(host.status(), subtitle = host.link?.let { listOfNotNull(host.through(), host.carrier.takeIf { _ -> it.through == null }).joinToString(" · ") } ?: host.profile.mode.label, icon = G.Activity, tone = host.indicator())
            host.keeperLoss?.let { (since, mac) ->
                var late by remember(since) { mutableStateOf(false) }
                LaunchedEffect(since) {
                    kotlinx.coroutines.delay((since + 10001L - android.os.SystemClock.elapsedRealtime()).coerceAtLeast(0L))
                    late = true
                }
                val here = if (mac) "this Mac" else "this computer"
                val hint = if (late) " If this stays, quit Moonship and open it again: your Terminals keep running." else ""
                Text("Moonship lost touch with its background program on $here. Reconnecting…$hint")
            }
            val route = host.leadsTo
            if (route != null) {
                Rule()
                Detail(t(R.string.active_route), subtitle = route, icon = G.Network)
            }
            if (host.profile.usesStandby) {
                Rule()
                Detail(t(R.string.standby_status, t(host.standby.state.label)), icon = G.Network)
            }
            val steps = listOf(
                R.string.round_trip to health.latency?.roundToLong(),
                R.string.verified_login to health.authenticated,
                R.string.terminal_list to health.listed,
                R.string.first_screen to health.firstGrid,
                R.string.recovery_time to health.recovered,
                R.string.events_quiet to health.lastSilence,
            )
            for ((key, time) in steps) if (time != null) {
                Rule()
                Detail(t(key), icon = G.Timer, end = { Text(t(R.string.time_ms, time), color = ink.muted) })
            }
            Rule()
            Detail(t(R.string.interruptions), icon = G.WifiOff, end = { Text(health.interruptions.toString()) })
            for ((label, count) in listOf(
                R.string.restored_views to health.restoredViews,
                R.string.restored_lists to health.restoredLists,
                R.string.path_handovers to health.handovers,
                R.string.stalled_input to health.stalledInput,
                R.string.stalled_scroll to health.stalledScroll,
            )) if (count > 0) {
                Rule()
                Detail(t(label), icon = G.RefreshCw, end = { Text(count.toString()) })
            }
            host.bridge?.let { link ->
                Rule()
                val bytes = listOf(link.receivedBytes, link.sentBytes)
                    .joinToString(" / ") { Formatter.formatShortFileSize(context, it) }
                Detail(t(R.string.transfer_size), subtitle = bytes, icon = G.ArrowUpRight)
            }
        }
        ConnectionCard(host)
        CopyText(t(R.string.privacy_note))
    }
}
