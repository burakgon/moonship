package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException

/** What the computer serves, a tap away. */
@Composable
internal fun BrowserServers(page: BrowserPage, several: Boolean = false) {
    val host = page.host
    var found by remember { mutableStateOf<ServerInventory?>(null) }
    var failure by remember { mutableStateOf<Int?>(null) }
    var revision by remember { mutableIntStateOf(0) }
    if (!host.canReadServices) return
    LaunchedEffect(host, host.connectionId, revision) {
        found = null
        failure = null
        try { found = host.inventory() }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) { failure = error.failure().message() }
    }
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
        Text(if (several) t(R.string.web_apps) + " · " + host.profile.name else t(R.string.web_apps), Modifier.weight(1f),
            color = ink.muted, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
        Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("server-refresh"), color = ink.muted) { revision++ }
    }
    ErrorNote(failure?.let { t(it) }) { revision++ }
    for (server in found?.takeIf { it.valid }?.values.orEmpty()) {
        val address = "http://" + server.address
        Detail(server.runtime, Modifier.testTag("server-" + server.port), subtitle = address, icon = G.Globe) { page.visit(address) }
    }
}
