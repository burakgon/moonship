package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.draw.clip
import com.bgnresearch.moonship.bridge.*
import java.io.Closeable
import kotlinx.coroutines.CancellationException

internal class LivePage(val host: Computer) : Panel, PrivatePanel, Closeable {
    val kinds = listOf(ScreenKind.Display, ScreenKind.Browser, ScreenKind.Simulator, ScreenKind.Window)
    var query by mutableStateOf("")
    var refresh by mutableIntStateOf(0)
    var playback by mutableStateOf<LivePlayback?>(null)
        private set
    var catalog by mutableStateOf<ScreenCatalog?>(null)
        private set
    var issue by mutableStateOf<Failure?>(null)
        private set
    private var route: Direct? = null
    private var stamp = 0L
    private var generation = 0L

    suspend fun load() {
        val token = ++generation
        catalog = null
        issue = null
        route = null
        if (!host.canReadVideo || playback != null) return
        stamp = host.connectionId
        try {
            val result = host.readPaired { it.screenCatalog() }
            if (token != generation || playback != null || stamp != host.connectionId) return
            route = result.path
            catalog = result.value
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (token == generation) issue = error.failure()
        }
    }

    fun choose(source: SharedScreen) {
        val path = route ?: return
        val inventory = catalog ?: return
        if (source !in inventory.sources || playback != null || !host.canReadVideo ||
            !host.allows(path) || stamp != host.connectionId
        ) return
        val session = LivePlayback(source, VideoRoutes(host, path, stamp), inventory.allowsInput)
        playback = session
        session.play()
    }

    fun dismiss() {
        playback?.close()
        playback = null
        refresh++
    }

    override fun hide() {
        generation++
        dismiss()
        query = ""
        route = null
        catalog = null
        issue = null
    }

    override fun close() = hide()
}

internal val ScreenKind.icon get() = when (this) {
    ScreenKind.Display -> G.Monitor
    ScreenKind.Browser -> G.Globe
    ScreenKind.Simulator -> G.Smartphone
    ScreenKind.Window -> G.AppWindow
}

private val ScreenKind.section get() = when (this) {
    ScreenKind.Display -> R.string.live_displays
    ScreenKind.Browser -> R.string.live_browsers
    ScreenKind.Simulator -> R.string.live_simulators
    ScreenKind.Window -> R.string.live_windows
}

@Composable
internal fun LiveScreens(fleet: Fleet, page: LivePage) {
    val playback = page.playback
    if (playback != null) {
        BackHandler(onBack = page::dismiss)
        key(playback) { LiveViewer(playback, page::dismiss) }
        return
    }
    val host = page.host
    val ready = host.canReadVideo && host in fleet.saved
    LaunchedEffect(ready, host.connectionId, page.refresh) { if (host in fleet.saved) page.load() }
    val catalog = page.catalog
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.space_screens), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
            if (ready) Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("live-refresh"),
                enabled = catalog != null || page.issue != null) { page.refresh++ }
        }
        LazyColumn(
            Modifier.weight(1f).widthIn(max = 720.dp).fillMaxWidth().testTag("live-sources"),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            when {
                // It was connected by its code and is away now.
                !ready && (host.profile.access != null || host.profile.link != null) -> item { ErrorNote(why(host) ?: host.status()) }
                !ready -> item {
                    Status(G.ScanQrCode, R.string.live_need_direct, t(R.string.live_need_direct_body))
                    if (host in fleet.saved) Action(t(R.string.pair_scan), Modifier.testTag("live-scan"), G.ScanQrCode) { fleet.open(Pairing(scanner = true)) }
                }
                page.issue != null -> item {
                    Status(G.WifiOff, R.string.live_no_response, t(R.string.live_no_response_body))
                    ErrorNote(page.issue?.let { t(it.message()) }) { page.refresh++ }
                }
                catalog == null -> item {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                    CopyText(t(R.string.live_loading), Modifier.padding(vertical = 15.dp))
                }
                catalog.state == SharingState.Off -> item {
                    // An older Mac has the switch where nobody can be sent to.
                    Status(G.EyeOff, R.string.live_off, if (host.neighbours.older) t(R.string.live_off_older, visibleText(host.profile.name)) else t(R.string.live_off_body))
                    if (host.neighbours.older) Action(t(R.string.updates_way), Modifier.testTag(UPDATE_TAG), G.Download) { fleet.openUpdates(host) }
                }
                catalog.state == SharingState.Permission -> item {
                    Status(G.ShieldOff, R.string.live_permission, t(R.string.live_permission_body))
                }
                else -> {
                    item("access") {
                        CopyText(t(if (catalog.allowsInput) R.string.live_control_allowed else R.string.live_view_only),
                            Modifier.padding(horizontal = 4.dp, vertical = 4.dp))
                    }
                    if (catalog.sources.size > 8) item("search") {
                        Field(page.query, t(R.string.live_filter), Modifier.testTag("live-search"), icon = G.Search) {
                            page.query = it.take(512)
                        }
                    }
                    val query = page.query.trim()
                    val results = catalog.sources.filter {
                        it.name.contains(query, true) || it.title.contains(query, true)
                    }
                    if (results.isEmpty()) item {
                        CopyText(t(if (query.isEmpty()) R.string.live_empty else R.string.no_results),
                            Modifier.padding(horizontal = 5.dp, vertical = 11.dp))
                    }
                    for (kind in page.kinds) {
                        val rows = results.filter { it.kind == kind }
                        if (rows.isEmpty()) continue
                        item(kind) { Section(t(kind.section)) }
                        items(rows, key = { "source-${it.id}" }) { source ->
                            ScreenRow(source, catalog.sources.indexOf(source)) { page.choose(source) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Status(icon: G, title: Int, body: String) {
    Group(Modifier.padding(bottom = 10.dp)) {
        Detail(t(title), subtitle = body, icon = icon)
    }
}

@Composable
private fun ScreenRow(screen: SharedScreen, index: Int, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(12.dp))
        .testTag("live-item-$index").clickable(role = Role.Button, onClick = choose)
        .padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(13.dp)) {
        Glyph(screen.kind.icon, tint = ink.muted, size = 20.dp)
        Column(Modifier.weight(1f)) {
            Text(visibleText(screen.name), fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val detail = listOfNotNull(screen.title.takeIf { it.isNotBlank() && it != screen.name }, "${screen.width} × ${screen.height}")
            Text(visibleText(detail.joinToString(" · ")), color = ink.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
