package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Failure
import kotlin.math.roundToLong

@Composable
private fun Sky(centerX: Float = 0.5f, centerY: Float = 0.29f) {
    val accent = ink.tint
    val dark = ink.dark
    Canvas(Modifier.fillMaxSize()) {
        val anchor = Offset(size.width * centerX, size.height * centerY)
        val dawn = (if (dark) Color(0xFF6876FF) else Color(0xFF8595FF)).copy(alpha = if (dark) 0.24f else 0.21f)
        val padding = 90.dp.toPx()
        drawRect(
            Brush.radialGradient(listOf(dawn, Color.Transparent), center = anchor, radius = 398.dp.toPx()),
            Offset(-padding, -padding), Size(size.width + 2 * padding, size.height + 2 * padding),
        )
        for (i in 0 until 116) {
            val x = ((i * i * 307 + i * 43) % 997) / 997f
            val y = ((i * 79 + 23) % 163) / 163f
            val point = Offset(size.width * x, size.height * y)
            val radius = if (i % 11 == 0) 1.1.dp else 0.68.dp
            drawCircle(accent.copy(alpha = if (y < 0.48) 0.44f else 0.12f), radius.toPx(), point)
        }
        rotate(-21f, anchor) {
            for (distance in listOf(155, 223, 329, 457)) {
                val radius = distance.dp.toPx()
                drawOval(
                    accent.copy(alpha = if (distance == 155) 0.15f else 0.095f),
                    anchor - Offset(radius, radius * 0.38f), Size(radius * 2f, radius * 0.76f),
                    style = Stroke(width = 0.8.dp.toPx()),
                )
            }
        }
    }
}

@Composable
private fun Brand(short: Boolean, compact: Boolean = false) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        val width = if (compact) 118.dp else if (short) 156.dp else 250.dp
        Image(
            painterResource(R.drawable.moonship_mark), null,
            Modifier.size(width, width * 0.54f).wrapContentSize(unbounded = true).requiredSize(width),
        )
        Spacer(Modifier.height(if (short) 4.dp else 14.dp))
        Text("Moonship", Modifier.semantics { heading() }, fontSize = if (largeText) 30.sp else if (compact) 34.sp else 39.sp,
            lineHeight = if (largeText || compact) 38.sp else 46.sp, fontWeight = FontWeight.Bold, letterSpacing = (-1.25).sp)
        Spacer(Modifier.height(if (compact) 4.dp else 9.dp))
        Text(
            t(R.string.welcome_tag), Modifier.widthIn(max = 306.dp).padding(horizontal = 8.dp),
            color = ink.muted, fontSize = if (compact) 15.sp else 17.sp,
            lineHeight = if (compact) 20.sp else 24.sp, textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun NewConnection(fleet: Fleet, primary: Boolean, compact: Boolean = false) {
    val scan = { fleet.open(Pairing(scanner = true)) }
    if (primary) {
        CopyText(t(R.string.start_pair), Modifier.padding(horizontal = 4.dp))
        Action(t(R.string.pair_scan), icon = G.ScanQrCode, modifier = Modifier.testTag("welcome-pair"), onClick = scan)
    }
    Group {
        if (!primary) {
            Detail(t(R.string.pair_scan), subtitle = t(R.string.pair_hint), icon = G.ScanQrCode, onClick = scan)
            Rule()
        }
        Detail(t(R.string.pair_paste), icon = G.ClipboardPaste, modifier = Modifier.testTag("paste-card")) {
            fleet.open(Pairing())
        }
        Rule()
        Detail(t(R.string.sign_in_ssh), subtitle = if (compact) null else t(R.string.ssh_hint), icon = G.KeyRound, modifier = Modifier.testTag("sign-in-ssh")) {
            fleet.open(Address())
        }
        Rule()
        Detail(t(R.string.discover_title), Modifier.testTag("welcome-discover"),
            subtitle = if (compact) null else t(R.string.discover_hint), icon = G.Wifi,
        ) { fleet.open(DiscoveryPage(fleet)) }
    }
}

@Composable
internal fun Welcome(fleet: Fleet) {
    if (fleet.saved.isNotEmpty()) {
        Computers(fleet, home = true)
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val sideBySide = maxWidth > 720.dp && (maxHeight < 620.dp || maxWidth >= 900.dp) && !largeText
        val short = maxHeight < 716.dp || largeText
        val compact = maxHeight < 636.dp || largeText
        val height = maxHeight
        Sky(if (sideBySide) 0.27f else 0.5f, if (sideBySide) 0.4f else if (short) 0.26f else 0.29f)
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.Center) {
            if (sideBySide) {
                Row(
                    Modifier.widthIn(max = 1060.dp).fillMaxWidth().heightIn(min = height)
                        .padding(horizontal = 44.dp, vertical = 48.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(46.dp),
                ) {
                    Box(Modifier.weight(1f)) { Brand(height < 460.dp) }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(13.dp)) {
                        NewConnection(fleet, primary = true)
                    }
                }
            } else {
                Column(
                    Modifier.widthIn(max = 454.dp).fillMaxWidth().heightIn(min = height)
                        .padding(horizontal = if (largeText) 16.dp else 24.dp, vertical = if (compact) 14.dp else 38.dp),
                    verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Brand(short, compact)
                    Spacer(Modifier.height(if (compact) 14.dp else if (short) 28.dp else 52.dp))
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(if (compact) 10.dp else 14.dp)) {
                        NewConnection(fleet, primary = true, compact = compact)
                    }
                }
            }
        }
        Tool(G.Settings, t(R.string.settings), Modifier.align(Alignment.TopEnd).padding(10.dp),
            color = ink.muted) { fleet.open(Panel.Settings) }
    }
}

@Composable
internal fun Add(fleet: Fleet) {
    Page(t(R.string.add_computer), fleet::back) {
        Section("Moonship Direct")
        CopyText(t(R.string.pair_direct_hint))
        NewConnection(fleet, primary = true)
    }
}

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
internal fun Computers(fleet: Fleet, home: Boolean = false) {
    var query by remember { mutableStateOf("") }
    val allow = localNetwork()
    val search = remember(query) { ClientSearch(query) }
    val shown = fleet.saved.filter { search.matches(it.profile, it.phase) }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.computers), leading = {
            if (home) Image(painterResource(R.drawable.moonship_mark), null, Modifier.size(50.dp))
            else Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back)
        }) {
            ActivityTool(fleet, onlyWaiting = true)
            Tool(G.Settings, t(R.string.settings)) { fleet.open(Panel.Settings) }
            Tool(G.Plus, t(R.string.add_computer)) { fleet.open(Panel.Add) }
        }
        Column(
            Modifier.weight(1f).widthIn(max = 650.dp).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                QuickTool(G.MessagesSquare, R.string.inbox, "all-mail") { fleet.open(Mailbox(fleet)) }
                QuickTool(G.Activity, R.string.activity, "all-activity") { fleet.open(Panel.Activity) }
                QuickTool(G.Server, R.string.servers, "all-servers", enabled = fleet.saved.any { it.canReadServices }) {
                    allow { fleet.open(ServicesPage()) }
                }
            }
            if (fleet.saved.size > 2 || query.isNotEmpty()) Field(query, t(R.string.search), Modifier.testTag("computer-filter"), icon = G.Search) { query = it }
            if (shown.isEmpty()) CopyText(t(if (fleet.saved.isEmpty()) R.string.no_computers else R.string.no_results))
            for (host in shown) key(host.id) {
                val p = host.profile
                Group {
                    Detail(
                        p.name, Modifier.testTag("computer-${host.id}"), subtitle = p.endpoint.account,
                        icon = G.Laptop, tone = host.indicator(),
                        end = { Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("options-${host.id}")) { fleet.open(Panel.Manage(host)) } },
                    ) {
                        if (p.needsLan() && !host.online && !host.connecting) allow { fleet.connect(host) }
                        else fleet.connect(host)
                    }
                    Rule()
                    val count = host.sidebar.ordered.size
                    Detail(host.status(), subtitle = host.link?.let { link ->
                        listOfNotNull(link.label, host.health.latency?.roundToLong()?.let { t(R.string.time_ms, it) })
                            .joinToString(" · ")
                    }, icon = G.CircleDot, tone = host.indicator(), end = if (count == 0) null else ({
                        TextButton(onClick = { fleet.open(Panel.Terminals(host)) }) {
                            Text(androidx.compose.ui.res.pluralStringResource(R.plurals.terminal_count, count, count))
                        }
                    })) {
                        if (host.phase == Phase.Stopped && host.failure == Failure.Keeper) fleet.show(host)
                        else if (p.needsLan() && !host.online) allow { fleet.connect(host) }
                        else fleet.connect(host)
                    }
                    if (host.interactive && host.profile.isBridge) {
                        Destinations(fleet, host, LaunchPoint.Computer)
                        Spacer(Modifier.height(5.dp))
                    }
                    if (host.canReadVideo) {
                        Rule()
                        Detail(t(R.string.live_screens), Modifier.testTag("computer-live-${host.id}"), icon = G.Monitor) {
                            allow { fleet.open(LivePage(host)) }
                        }
                    }
                }
            }
            Action(t(R.string.add_computer), icon = G.Plus, secondary = true) { fleet.open(Panel.Add) }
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
            Detail(host.status(), subtitle = host.link?.label ?: p.mode.label, icon = G.Laptop, tone = host.indicator(), onClick = open)
            Rule()
            Detail(t(R.string.diagnostics), icon = G.Activity) { fleet.open(Panel.Diagnostics(host)) }
        }
        if (host.failure != null && !host.connecting) ErrorNote(host.failure?.let { t(it.message()) })
        Row(verticalAlignment = Alignment.CenterVertically) {
            Field(label, t(R.string.name), Modifier.weight(1f).testTag("manage-name")) { label = it }
            val changed = p.copy(name = label.trim())
            Tool(G.Check, t(R.string.save), Modifier.testTag("manage-name-save"), enabled = changed.valid && changed.name != p.name) { host.change(changed) }
        }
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
        }
        if (p.isBridge && p.simpleRoute) {
            Section(t(R.string.connection_route))
            Group {
                if (p.access != null) {
                    DirectSummary(fleet, host)
                } else if (p.canEnroll) {
                    Detail(t(R.string.pair_direct), Modifier.testTag("manage-direct"), subtitle = t(R.string.route_enroll_note), icon = G.Radio,
                        enabled = host.interactive && host.canUseSSH && !host.enrolling) { authorize = true }
                    if (host.enrolling) LinearProgressIndicator(Modifier.fillMaxWidth())
                } else Detail(t(R.string.route_direct), icon = G.Radio)
                if (p.supportsStandby && host.online && host.hasLogin) {
                    Rule()
                    val title = if (p.usesStandby) t(R.string.standby_status, t(host.standby.state.label))
                        else t(R.string.standby_enable)
                    Toggle(title, p.usesStandby, subtitle = t(R.string.standby_explanation), icon = G.Network,
                        modifier = Modifier.testTag("manage-standby")) { host.change(p.copy(standby = it)) }
                }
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
        if (host.canReadServices) Group {
            if (host.canReadVideo) {
                Detail(t(R.string.live_screens), Modifier.testTag("manage-live"), icon = G.Monitor) {
                    allow { fleet.open(LivePage(host)) }
                }
                Rule()
            }
            Detail(t(R.string.web_apps), Modifier.testTag("manage-servers"),
                subtitle = if (host.interactive) null else t(R.string.web_tunnel_private), icon = G.Server) {
                allow { fleet.open(ServicesPage(host)) }
            }
        }
        if (p.endpoint.fingerprints.isNotEmpty()) Fingerprints(p)
        if (host.wantsConnection) Action(t(R.string.disconnect), Modifier.testTag("manage-disconnect"), G.LogOut, secondary = true) { host.disconnect() }
        else Action(t(R.string.connect), icon = G.LogIn, onClick = open)
        Action(t(R.string.forget), Modifier.testTag("manage-forget"), G.Trash, danger = true) { forget = true }
        if (forget) Confirm(t(R.string.forget_title, p.name), t(R.string.forget_body),
            t(R.string.forget), { forget = false }, danger = true) { fleet.forget(host) }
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
