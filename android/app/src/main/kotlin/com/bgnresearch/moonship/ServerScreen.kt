package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException

@Composable
internal fun ServicesScreen(fleet: Fleet, page: ServicesPage) {
    val hosts = page.host?.let(::listOf) ?: fleet.saved
    val available = hosts.filter { it.canReadServices && it in fleet.saved }
    for (host in hosts) key(host.id) {
        LaunchedEffect(host, host.connectionId, host.canReadServices, page.refresh) {
            page.reports.remove(host.id)
            page.issues.remove(host.id)
            if (host !in available) return@LaunchedEffect
            try {
                page.reports[host.id] = host.inventory()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (host.canReadServices) page.issues[host.id] = error.failure().message()
            }
        }
    }
    val terms = page.query.trim().split(Regex("\\s+")).filter(String::isNotEmpty)
    Page(t(R.string.web_apps), fleet::back, page.host?.profile?.name ?: t(R.string.all_computers), tools = {
        Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("server-refresh")) { page.refresh++ }
    }) {
        Field(page.query, t(R.string.web_search), Modifier.testTag("server-search"), icon = G.Search) {
            page.query = it.take(128)
        }
        Group { Toggle(t(R.string.web_secure), page.tls, icon = G.LockKeyhole) { page.tls = it } }
        CopyText(t(R.string.web_apps_hint))
        if (available.isEmpty()) CopyText(t(R.string.web_no_host))
        var matches = 0
        for (host in available) {
            val result = page.reports[host.id]?.takeIf { it.valid }
            val issue = page.issues[host.id]
            val name = host.profile.name + " · " + host.profile.endpoint.account
            val entries = result?.values?.filter { app ->
                val text = "$name ${app.runtime} ${app.address}"
                terms.all { text.contains(it, ignoreCase = true) }
            }.orEmpty()
            if (terms.isNotEmpty() && result != null && entries.isEmpty()) continue
            matches++
            Section(name)
            when {
                issue != null -> ErrorNote(t(issue)) { page.refresh++ }
                result == null -> LinearProgressIndicator(Modifier.fillMaxWidth())
                entries.isEmpty() -> CopyText(t(R.string.web_none))
                else -> Group {
                    entries.forEachIndexed { i, app ->
                        if (i != 0) Rule()
                        val choice = ServerChoice(result, app, page.tls)
                        Detail(app.runtime, Modifier.testTag("server-${host.id}-${app.port}"),
                            subtitle = choice.url, icon = G.Globe, end = {
                                CopyText(if (result.path == null) "SSH" else "Direct")
                            }) { page.choice = choice }
                    }
                }
            }
        }
        if (matches == 0 && available.isNotEmpty()) CopyText(t(R.string.no_results))
    }
    ServerReview(fleet, page)
}

@Composable
internal fun ServerReview(fleet: Fleet, page: ServicesPage) {
    page.choice?.let { chosen ->
        val host = chosen.source.host
        val visit = remember(chosen) { WebVisit(host, listOf(SavedPage(chosen.url)), choice = chosen) }
        PreviewReview(visit, null, { page.choice = null }) {
            if (chosen.valid && visit.valid) {
                page.choice = null
                val browser = BrowserPage(host, chosen.takeUnless { host.interactive })
                fleet.open(browser)
                browser.start(visit)
            }
        }
    }
}

@Composable
internal fun PreviewReview(visit: WebVisit, group: SavedTabs?, close: () -> Unit, approve: () -> Unit) {
    val host = visit.host
    val paired = !host.interactive && visit.choice != null
    val hasPorts = visit.sites.any { it.local }
    val title = if (group != null) R.string.web_open_group else R.string.web_preview
    Sheet(t(R.string.web_review), close) {
        Group {
            Detail(host.profile.name, subtitle = host.profile.endpoint.account, icon = G.Laptop)
            if (hasPorts) {
                Rule()
                Detail(if (visit.choice?.source?.path != null || host.link?.direct != null) "Direct · QUIC" else "SSH",
                    icon = G.ShieldCheck)
            }
        }
        if (group != null) Section(group.title)
        for (target in visit.sites) SelectionContainer {
            Text(target.url, color = ink.tint, fontFamily = FontFamily.Monospace)
        }
        if (hasPorts) CopyText(t(if (paired) R.string.web_tunnel_private else R.string.web_tunnel))
        if (visit.sites.any { it.local && it.tls }) CopyText(t(R.string.web_exposed), color = ink.warning)
        if (!visit.valid) ErrorNote(t(R.string.target_changed))
        Action(t(title), Modifier.testTag("preview-start"), G.Globe, enabled = visit.valid, onClick = approve)
    }
}

@Composable
internal fun PortsScreen(fleet: Fleet, page: PortsPage) {
    val host = page.host
    val browser = host.browser
    val context = LocalContext.current
    val filtered = browser.ports.filter {
        val text = page.query.trim()
        it.local.toString().contains(text) || it.remote.toString().contains(text)
    }
    Page(t(R.string.web_forwarding), fleet::back, host.profile.name, tools = {
        Tool(G.Plus, t(R.string.web_manual), Modifier.testTag("add-forward"), enabled = page.ssh) {
            page.adding = true
        }
    }) {
        if (!page.adding) ErrorNote(page.problem?.let { t(it) })
        if (browser.ports.isNotEmpty() || page.query.isNotEmpty()) {
            Field(page.query, t(R.string.web_port_search), Modifier.testTag("port-query"), icon = G.Search,
                keyboard = KeyboardType.Number) { page.query = it.filter(Char::isDigit).take(5) }
        }
        if (filtered.isEmpty()) CopyText(t(if (browser.ports.isEmpty()) R.string.web_ports_empty else R.string.no_results))
        for (port in filtered) key(port.link.id) {
            val local = "127.0.0.1:${port.local}"
            val label = t(if (port.preview) R.string.web_preview_label else R.string.web_ssh_label)
            Group {
                Detail(label, subtitle = local + " → " + port.label,
                    icon = if (port.preview) G.Globe else G.Cable, tone = if (port.active) ink.good else ink.warning,
                    end = {
                        Tool(G.X, t(R.string.close), Modifier.testTag("port-close-${port.remote}"), color = ink.warning) {
                            page.removing = port
                        }
                    })
                if (!port.active) {
                    Rule()
                    Detail(t(R.string.web_wait), icon = G.Clock3)
                } else {
                    Rule()
                    val tab = browser.tabs.firstOrNull { it.port === port }
                    if (tab != null) {
                        Detail(tab.label, Modifier.testTag("port-preview-${port.remote}"), icon = G.AppWindow,
                            subtitle = tab.address.authority) {
                            if (port.active && tab in browser.tabs) {
                                browser.choose(tab)
                                fleet.open(BrowserPage(host))
                            }
                        }
                    } else if (!port.preview) {
                        Detail(t(R.string.web_copy), icon = G.Copy) {
                            if (port.active && port in browser.ports) {
                                context.copy(local)
                                fleet.notice = R.string.copied
                            }
                        }
                    }
                }
            }
        }
        if (page.ssh) Action(t(R.string.web_manual), Modifier.testTag("port-new"), G.Plus, secondary = true) {
            page.adding = true
        } else CopyText(t(R.string.web_ssh_required))
    }
    if (page.adding) Sheet(t(R.string.web_manual), { if (!page.busy) page.adding = false }) {
        CopyText(t(R.string.web_forward_hint))
        Field(page.remote, t(R.string.web_remote), Modifier.testTag("port-remote"),
            keyboard = KeyboardType.Number, enabled = !page.busy) { page.remote = it.filter { c -> c in '0'..'9' }.take(5) }
        Field(page.local, t(R.string.web_local), Modifier.testTag("port-local"),
            keyboard = KeyboardType.Number, enabled = !page.busy) { page.local = it.filter { c -> c in '0'..'9' }.take(5) }
        Group {
            Toggle(t(R.string.web_v6), page.v6, enabled = !page.busy) { page.v6 = it }
            Rule()
            Toggle(t(R.string.web_retain), page.keep, subtitle = t(R.string.web_retain_hint), enabled = !page.busy) { page.keep = it }
        }
        ErrorNote(page.problem?.let { t(it) })
        Action(t(R.string.web_port_review), Modifier.testTag("port-review"), G.ShieldCheck, enabled = page.valid,
            busy = page.busy, onClick = page::review)
    }
    page.creating?.let { request ->
        val name = host.profile.name + " · " + host.profile.endpoint.account
        val local = if (request.local == 0) t(R.string.web_auto) else request.local.toString()
        val remote = if (request.v6) "[::1]" else "localhost"
        Confirm(t(R.string.web_open_port), "$name\n127.0.0.1:$local → $remote:${request.remote}\n\n" +
            t(R.string.web_exposed), t(R.string.web_open_port), { page.creating = null }) { page.create(request) }
    }
    page.removing?.let { port ->
        Confirm(t(if (port.preview) R.string.web_close_preview else R.string.web_close_port),
            "${host.profile.name}\n127.0.0.1:${port.local} → ${port.label}", t(R.string.close),
            { page.removing = null }, danger = true) {
            page.removing = null
            browser.closePort(port)
        }
    }
}
