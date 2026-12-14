package com.bgnresearch.moonship

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.TailComputer
import kotlin.math.roundToLong

@Composable
internal fun DiscoveryScreen(page: DiscoveryPage) {
    val fleet = page.fleet
    val local = localNetwork()
    val focus = LocalFocusManager.current
    val context = LocalContext.current
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) page.readFile(context.applicationContext, it)
    }
    val tail = page.mode == DiscoveryMode.Tailscale
    val nearby = page.nearby
    val loaded = page.rows
    val search = remember(page.query) { ClientSearch(page.query) }
    val live = page.origin
    val expired = live?.valid == false
    LaunchedEffect(live, expired) {
        if (expired && page.origin === live) {
            page.hide()
            page.problem = R.string.discover_source_changed
        }
    }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.discover_title), leading = { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) })
        LazyColumn(
            Modifier.widthIn(max = 660.dp).fillMaxWidth().weight(1f).testTag("discovery-list"),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(16.dp, 8.dp, 16.dp, 26.dp),
        ) {
            item {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Action(t(R.string.discover_local), Modifier.weight(1f).testTag("discover-local"),
                        icon = if (largeText) null else G.Wifi, secondary = tail,
                    ) { page.selectMode(DiscoveryMode.Local) }
                    Action("Tailscale", Modifier.weight(1f).testTag("discover-tail"),
                        icon = if (largeText) null else G.Network, secondary = !tail,
                    ) { page.selectMode(DiscoveryMode.Tailscale) }
                }
            }
            if (!tail) {
                item {
                    CopyText(t(R.string.discover_local_hint))
                    if (nearby?.running == true) {
                        Spacer(Modifier.height(12.dp))
                        Action(t(R.string.discover_stop), Modifier.testTag("discover-stop"), G.CircleStop, secondary = true) {
                            page.hide()
                        }
                    } else {
                        Spacer(Modifier.height(12.dp))
                        Action(t(R.string.discover_start), Modifier.testTag("discover-start"), G.Wifi) {
                            local { page.startLocal() }
                        }
                    }
                }
                if (nearby?.running == true) {
                    if (nearby.services.isEmpty()) item {
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                        CopyText(t(R.string.discover_wait))
                    }
                    items(nearby.services.values.sortedWith(compareBy({ it.kind }, { it.name.lowercase() }))) { offer ->
                        val kind = when (offer.kind) {
                            BroadcastService.Moonship -> "Moonship Direct"
                            BroadcastService.SSH -> "SSH"
                            BroadcastService.VNC -> "OpenScreens · VNC"
                        }
                        Group {
                            Detail(offer.name, subtitle = kind,
                                icon = if (offer.kind == BroadcastService.Moonship) G.Radio else G.Laptop,
                                enabled = nearby.resolving == null,
                            ) { nearby.resolve(offer) }
                            if (nearby.resolving === offer) LinearProgressIndicator(Modifier.fillMaxWidth())
                        }
                    }
                }
                nearby?.problem?.let { problem -> item { ErrorNote(t(problem)) } }
            } else if (loaded == null) {
                item { CopyText(t(R.string.discover_tail_hint)) }
                if (page.busy) {
                    item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
                    item { Action(t(R.string.cancel), secondary = true) { page.hide() } }
                } else {
                    if (page.sources.isNotEmpty()) item { Section(t(R.string.discover_source)) }
                    items(page.sources, key = { it.id }) { source ->
                        Group {
                            Detail(source.profile.name, Modifier.testTag("discover-from-${source.id}"),
                                subtitle = if (source.link?.login != null) "SSH" else "Moonship Direct", icon = G.Laptop,
                            ) {
                                if (source.profile.needsLan()) local { page.load(source) } else page.load(source)
                            }
                        }
                    }
                    item {
                        Action(t(R.string.discover_import), Modifier.testTag("discover-import"), G.FolderOpen,
                            secondary = page.sources.isNotEmpty(),
                        ) { file.launch(arrayOf("application/json", "text/plain", "application/octet-stream")) }
                    }
                    item { CopyText(t(R.string.discover_import_hint, "tailscale status --json")) }
                }
            } else if (!expired) {
                item {
                    Group {
                        Detail(live?.host?.profile?.name ?: t(R.string.discover_imported),
                            Modifier.testTag("discover-change"), subtitle = t(R.string.discover_change), icon = G.RefreshCw,
                        ) { page.hide() }
                        if (live != null) {
                            Rule()
                            Detail(t(R.string.discover_servers), Modifier.testTag("discover-servers"), icon = G.Server) {
                                if (page.authorized) fleet.open(ServicesPage(live.host))
                            }
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                    Field(page.query, t(R.string.search), Modifier.testTag("discover-filter"),
                        icon = G.Search, submit = { focus.clearFocus() },
                    ) { page.query = it }
                    if (live != null) Toggle(t(R.string.discover_verified_only), page.onlyVerified,
                        Modifier.testTag("discover-verified"), icon = G.ShieldCheck,
                    ) { page.onlyVerified = it }
                    if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                computers(page, loaded, search, live != null)
            }
            page.problem?.let { error -> item { ErrorNote(t(error)) } }
            item {
                CopyText(t(R.string.discover_review))
                Spacer(Modifier.height(12.dp))
                Action(t(R.string.sign_in_ssh), Modifier.testTag("discover-manual"), G.KeyRound, secondary = true) {
                    fleet.open(Address())
                }
            }
        }
    }
    if (!expired) page.choice?.let { hint ->
        val known = page.computer?.let(page::confirm)
        val direct = hint.kind == BroadcastService.Moonship
        Sheet(hint.name, page::leaveChoice) {
            CopyText(hint.address)
            if (known != null) {
                Action(t(R.string.discover_open, known.host.profile.name), Modifier.testTag("discover-open"),
                    G.Laptop,
                ) {
                    if (known.host.profile.needsLan() && !known.host.interactive) local { page.openKnown(known.host) }
                    else page.openKnown(known.host)
                }
            }
            if (direct) {
                CopyText(t(R.string.discover_direct_hint))
                Action(t(R.string.pair_scan), Modifier.testTag("discover-pair"), G.ScanQrCode) {
                    if (page.authorized && page.choice === hint) fleet.open(Pairing(scanner = true))
                }
            }
            Action(t(R.string.discover_use), Modifier.testTag("discover-use"), G.ArrowRight,
                secondary = known != null || direct,
            ) { page.fill(hint) }
        }
    }
}

private fun LazyListScope.computers(
    page: DiscoveryPage, list: List<TailComputer>, search: ClientSearch, live: Boolean,
) {
    val shown = list.filter {
        search.score(it.name, "${it.address} ${it.system} ${it.dns.orEmpty()}") != null &&
            (!page.onlyVerified || page.confirm(it) != null)
    }
    item {
        Section(t(if (live) R.string.discover_online else R.string.discover_export))
        if (shown.isEmpty()) CopyText(t(R.string.no_results))
        else CopyText(t(if (live) R.string.discover_tail_services else R.string.discover_offline))
    }
    items(shown, key = { it.address }) { row ->
        val confirmed = page.confirm(row)
        val status = when {
            confirmed != null -> t(R.string.discover_confirmed, confirmed.transport) +
                (confirmed.latency?.let { " · " + t(R.string.time_ms, it.roundToLong()) } ?: "")
            !live -> t(R.string.discover_not_checked)
            row.publishedSSH -> t(R.string.discover_advertised)
            else -> t(R.string.discover_not_checked)
        }
        val details = listOf(row.address, row.system).filter(String::isNotEmpty).joinToString(" · ")
        Group {
            Detail(row.name, subtitle = "$details\n$status", icon = if (confirmed == null) G.Laptop else G.ShieldCheck,
                tone = if (confirmed == null) ink.muted else ink.tint,
            ) { page.choose(row) }
        }
    }
}
