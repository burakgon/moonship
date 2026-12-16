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
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException

@Composable
internal fun PreviewReview(visit: WebVisit, close: () -> Unit, approve: () -> Unit) {
    val host = visit.host
    val paired = !host.interactive && visit.choice != null
    val hasPorts = visit.sites.any { it.local }
    val title = R.string.web_preview
    Sheet(t(R.string.web_review), close) {
        Group {
            Detail(host.profile.name, subtitle = host.profile.endpoint.account, icon = G.Laptop)
            if (hasPorts) {
                Rule()
                Detail(if (visit.choice?.source?.path != null || host.link?.direct != null) "Direct · QUIC" else "SSH",
                    icon = G.ShieldCheck)
            }
        }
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
internal fun BrowserServers(page: BrowserPage, several: Boolean = false) {
    val host = page.host
    val browser = page.browser
    var found by remember { mutableStateOf<ServerInventory?>(null) }
    var failure by remember { mutableStateOf<Int?>(null) }
    var revision by remember { mutableIntStateOf(0) }
    if (host.canReadServices) {
        LaunchedEffect(host, host.connectionId, revision) {
            found = null
            failure = null
            try { found = host.inventory() }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (error: Exception) { failure = error.failure().message() }
        }
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
            Text(if (several) t(R.string.web_apps) + " · " + host.profile.name else t(R.string.web_apps), Modifier.weight(1f),
                color = ink.muted, fontSize = 14.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold)
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("server-refresh"), color = ink.muted) { revision++ }
        }
        ErrorNote(failure?.let { t(it) }) { revision++ }
        found?.takeIf { it.valid }?.let { report ->
            for (server in report.values) {
                val choice = ServerChoice(report, server, false)
                Detail(server.runtime, Modifier.testTag("server-" + server.port), subtitle = choice.url, icon = G.Globe) {
                    page.request = WebVisit(host, listOf(SavedPage(choice.url)), choice = choice)
                }
            }
        }
    }
    for (port in browser.ports) {
        Detail(port.label, icon = G.Cable, end = {
            androidx.compose.material3.TextButton({ browser.closePort(port) }) { Text(t(R.string.stop)) }
        })
    }
}
