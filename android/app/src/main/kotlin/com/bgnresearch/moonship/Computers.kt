package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Failure
import kotlin.math.roundToLong

@Composable
internal fun Computer.status(): String = t(when (phase) {
    Phase.Idle -> R.string.disconnected
    Phase.Connecting -> R.string.connecting
    Phase.Verifying -> R.string.verifying
    Phase.Online -> R.string.connected
    Phase.Recovering -> R.string.reconnecting
    Phase.Waiting -> R.string.wait_network
    Phase.Stopped -> if (failure == Failure.Keeper) R.string.review_keeper else R.string.offline
})

@Composable
internal fun Computer.indicator(): Color = when {
    online -> ink.good
    connecting || phase == Phase.Stopped -> ink.warning
    else -> ink.quiet
}

@Composable
internal fun Computers(fleet: Fleet) {
    val allow = localNetwork()
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.computers), leading = {
            Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back)
        }) {
        }
        Column(
            Modifier.weight(1f).widthIn(max = 650.dp).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (fleet.saved.isEmpty()) CopyText(t(R.string.no_computers))
            for (host in fleet.saved) key(host.id) {
                val p = host.profile
                val count = host.sidebar.ordered.size
                val route = host.link?.label?.substringBefore(" · ")
                val subtitle = listOfNotNull(
                    host.status(),
                    if (count == 0) route else androidx.compose.ui.res.pluralStringResource(R.plurals.terminal_count, count, count),
                    p.endpoint.account.takeIf { fleet.saved.size > 1 || !host.online },
                ).joinToString(" · ")
                Group {
                    Detail(
                        p.name, Modifier.testTag("computer-${host.id}"), subtitle = subtitle,
                        icon = G.Laptop, tone = host.indicator(),
                        end = {
                            Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("options-${host.id}")) {
                                fleet.open(Panel.Manage(host))
                            }
                        },
                    ) {
                        if (host.phase == Phase.Stopped && host.failure == Failure.Keeper) fleet.show(host)
                        else if (p.needsLan() && !host.online && !host.connecting) allow { fleet.connect(host) }
                        else fleet.connect(host)
                    }
                }
            }
            Action(t(R.string.add_computer), Modifier.testTag("add-computer"), G.Plus, secondary = true) { fleet.open(Panel.Add) }
            Spacer(Modifier.height(8.dp))
        }
    }
}

@Composable
internal fun Manage(fleet: Fleet, host: Computer) {
    val p = host.profile
    var forget by remember { mutableStateOf(false) }
    var revoke by remember(host, p.access, host.connectionId) { mutableStateOf(false) }
    var removeDirect by remember(host, p.access) { mutableStateOf(false) }
    var authorize by remember(host.connectionId, p.greeting, p.access) { mutableStateOf(false) }
    var label by remember(p.name) { mutableStateOf(p.name) }
    val allow = localNetwork()
    val open: () -> Unit = {
        if (p.needsLan() && !host.online) allow { fleet.connect(host) } else fleet.connect(host)
    }
    Page(p.name, fleet::back, p.endpoint.account) {
        Group {
            Detail(host.status(), Modifier.testTag("manage-status"), subtitle = host.link?.label ?: p.mode.label, icon = G.Laptop,
                tone = host.indicator()) { fleet.open(Panel.Diagnostics(host)) }
        }
        if (host.failure != null && !host.connecting) ErrorNote(host.failure?.let { t(it.message()) })
        // The name keeps what is typed when the field is left.
        fun keep() {
            val changed = p.copy(name = label.trim())
            if (changed.valid && changed.name != host.profile.name) host.change(changed)
        }
        Field(label, t(R.string.name), Modifier.testTag("manage-name").onFocusChanged { if (!it.isFocused) keep() },
            submit = ::keep) { label = it }
        val latest by androidx.compose.runtime.rememberUpdatedState(::keep)
        androidx.compose.runtime.DisposableEffect(host) { onDispose { latest() } }
        Section(t(R.string.connection))
        Group {
            Toggle(t(R.string.connect_on_launch), p.automatic, Modifier.testTag("manage-launch"), icon = G.Plug) { host.change(p.copy(automatic = it)) }
            if (p.endpoint.fingerprints.isNotEmpty()) {
                Rule()
                Detail(t(R.string.sign_in_again), Modifier.testTag("manage-login"), icon = G.KeyRound) { fleet.signIn(host) }
            }
            Rule()
            Detail(t(R.string.connection_ssh), subtitle = p.endpoint.account, icon = G.Server) { fleet.open(Address(host)) }
            if (p.supportsAlternate) {
                Rule()
                Detail(t(R.string.address_alt), Modifier.testTag("manage-alternate"),
                    subtitle = p.alternate.ifEmpty { t(R.string.alternate_hint) }, icon = G.Network,
                ) { fleet.open(AlternateAddress(host)) }
            } else if (p.alternate.isNotEmpty()) {
                Rule()
                Detail(t(R.string.address_alt), subtitle = p.alternate, icon = G.Network)
            }
            if (p.isBridge && p.simpleRoute) {
                Rule()
                if (p.access != null) {
                    DirectSummary(fleet, host)
                } else if (p.canEnroll) {
                    Detail(t(R.string.pair_direct), Modifier.testTag("manage-direct"), subtitle = t(R.string.route_enroll_note), icon = G.Radio,
                        enabled = host.interactive && host.canUseSSH && !host.enrolling) { authorize = true }
                    if (host.enrolling) LinearProgressIndicator(Modifier.fillMaxWidth())
                } else Detail(t(R.string.route_direct), icon = G.Radio)
                if (p.access != null && p.canEnroll) {
                    Rule()
                    Detail(t(R.string.revoke), Modifier.testTag("manage-revoke"), icon = G.LinkBroken, enabled = host.interactive && host.canUseSSH && !host.revoking,
                        danger = true) { revoke = true }
                    if (host.revoking) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (host.revocationUnconfirmed) ErrorNote(t(R.string.direct_unconfirmed))
                    Rule()
                    Detail(t(R.string.forget_direct), Modifier.testTag("manage-forget-direct"),
                        icon = G.Trash, danger = true, enabled = !host.revoking) { removeDirect = true }
                }
            }
        }
        if (p.endpoint.fingerprints.isNotEmpty()) Fingerprints(p)
        if (host.wantsConnection) Action(t(R.string.disconnect), Modifier.testTag("manage-disconnect"), G.LogOut, secondary = true) { host.disconnect() }
        else Action(t(R.string.connect), icon = G.LogIn, onClick = open)
        Action(t(R.string.remove_computer), Modifier.testTag("manage-forget"), G.Trash, danger = true) { forget = true }
        if (forget) Confirm(t(R.string.forget_title, p.name), t(R.string.forget_body),
            t(R.string.remove), { forget = false }, danger = true) { fleet.forget(host) }
        if (authorize) Confirm(t(R.string.pair_direct), t(R.string.route_enroll_review, p.endpoint.account),
            t(R.string.pair_direct), { authorize = false }) {
            authorize = false
            if ((fleet.panel as? Panel.Manage)?.host === host && host.interactive && !fleet.locked) host.enroll(false)
        }
        if (revoke) Confirm(t(R.string.revoke_direct), p.endpoint.account,
            t(R.string.revoke), { revoke = false }, danger = true) {
            revoke = false
            if (host.profile.access == p.access && (fleet.panel as? Panel.Manage)?.host === host &&
                !fleet.locked && host.interactive) host.revoke(false)
        }
        if (removeDirect) Confirm(t(R.string.forget_direct), t(R.string.direct_forget_note, p.name),
            t(R.string.remove), { removeDirect = false }, danger = true) {
            removeDirect = false
            if (host.profile.access == p.access && (fleet.panel as? Panel.Manage)?.host === host &&
                !fleet.locked) host.revoke(true)
        }
    }
}

@Composable
internal fun Diagnostics(fleet: Fleet, host: Computer) {
    val context = LocalContext.current
    val health = host.health
    Page(t(R.string.diagnostics), fleet::back, host.profile.name) {
        Group {
            Detail(host.status(), subtitle = host.link?.label ?: host.profile.mode.label, icon = G.Activity, tone = host.indicator())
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
            val route = host.link?.host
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
