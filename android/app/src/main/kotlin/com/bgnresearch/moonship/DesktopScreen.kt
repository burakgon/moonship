package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChromiumAction.Page as Command
import com.bgnresearch.moonship.bridge.ChromiumPage
import com.bgnresearch.moonship.bridge.ChromiumReport

@Composable
internal fun DesktopTabsLink(fleet: Fleet, source: Session, dismiss: () -> Unit = {}) {
    Detail(t(R.string.desktop_tabs), Modifier.testTag("desktop-tabs"), icon = G.AppWindow,
        enabled = Target(source).selected && source.host.profile.isBridge) {
        dismiss()
        fleet.open(DesktopPage(source))
    }
}

private val ChromiumPage.label get() = title.trim().lineSequence().firstOrNull()?.take(160)
    ?.takeIf { it.isNotBlank() && !it.startsWith("https://") && !it.startsWith("http://") }
    ?: site.ifBlank { "Chromium #$id" }

@Composable
internal fun DesktopScreen(fleet: Fleet, page: DesktopPage) {
    BackHandler { page.back(fleet) }
    val detail = page.detail
    when {
        !page.connected -> Invitation(fleet, page)
        detail != null -> DesktopReportScreen(fleet, page, detail)
        page.immersive -> DesktopImage(fleet, page, false)
        else -> TwoPanes(page.selected != null, master = { expanded -> DesktopTabs(fleet, page, expanded) },
            detail = { expanded -> DesktopImage(fleet, page, expanded) })
    }
    if (page.menu) DesktopActions(fleet, page)
    if (page.confirmRecording) Confirm(t(R.string.desktop_record), t(R.string.desktop_record_hint),
        t(R.string.movie_start), { page.confirmRecording = false }) { page.perform(Command.Record, fleet) }
    if (page.confirmLeave) Confirm(t(R.string.desktop_abandon), t(R.string.desktop_record_hint),
        t(R.string.desktop_leave), { page.confirmLeave = false }, danger = true, confirm = fleet::back)
}

@Composable
private fun Invitation(fleet: Fleet, page: DesktopPage) {
    val host = page.host
    Page(t(R.string.desktop_tabs), fleet::back, host.profile.name) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.size(68.dp).clip(RoundedCornerShape(20.dp)).background(ink.tint.copy(alpha = .12f)),
                contentAlignment = Alignment.Center) { Glyph(G.AppWindow, tint = ink.tint, size = 38.dp) }
            Column {
                Text("Chromium", fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
                CopyText(host.profile.endpoint.account)
            }
        }
        CopyText(t(R.string.desktop_intro))
        Group {
            Detail(t(R.string.terminal) + " #${page.source.id}", subtitle = page.source.facts.label, icon = G.SquareTerminal)
            Rule()
            Detail(t(R.string.desktop_ssh), icon = G.ShieldCheck)
        }
        if (!page.available) ErrorNote(t(R.string.desktop_need_ssh))
        page.problem?.let { ErrorNote(t(it)) }
        Action(t(R.string.desktop_connect), Modifier.testTag("desktop-connect"), G.Plug,
            enabled = page.available, busy = page.busy, onClick = page::connect)
        if (!host.canUseSSH) Action(t(R.string.manage_computers), icon = G.Laptop,
            secondary = true) { fleet.open(Panel.Manage(host)) }
    }
}

@Composable
private fun DesktopTabs(fleet: Fleet, page: DesktopPage, expanded: Boolean) {
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.desktop_tabs), page.helper?.let { t(R.string.desktop_status, it) }, {
            Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("desktop-exit")) {
                if (page.recording) page.confirmLeave = true else fleet.back()
            }
        }) {
            Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("desktop-list-refresh"),
                enabled = page.enabled && !page.recording, onClick = page::tabs)
        }
        if (page.selected == null) {
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            page.problem?.let { ErrorNote(t(it)) }
        }
        LazyColumn(Modifier.fillMaxWidth().weight(1f), contentPadding = PaddingValues(14.dp),
            verticalArrangement = Arrangement.spacedBy(9.dp)) {
            if (page.rows.isEmpty() && !page.busy) item { CopyText(t(R.string.desktop_none)) }
            items(page.rows, key = { it.id }) { item ->
                val current = expanded && item === page.selected
                val badges = listOfNotNull(
                    if (item.recording) t(R.string.desktop_recording) else if (item.visible) t(R.string.desktop_active) else null,
                    if (item.selected) t(R.string.checked) else null,
                    if (item.feedback) t(R.string.desktop_feedback) else null,
                )
                val info = (listOf(item.site, t(R.string.terminal) + " #${item.terminal}") + badges)
                    .filter(String::isNotBlank).joinToString(" · ")
                Group {
                    Detail(item.label, Modifier.testTag("desktop-page-${item.id}")
                        .background(if (current) ink.tint.copy(alpha = .12f) else ink.layer),
                        info, if (item.recording) G.Video else G.Globe, enabled = page.enabled && !page.recording) {
                        page.show(item)
                    }
                }
            }
        }
    }
}

@Composable
private fun DesktopImage(fleet: Fleet, page: DesktopPage, expanded: Boolean) {
    val item = page.selected
    if (item == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Glyph(G.AppWindow, size = 64.dp, tint = ink.quiet) }
        return
    }
    val enabled = page.enabled
    val bitmap = page.photo
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            if (!page.immersive) {
                Top(item.label, item.site, leading = if (expanded) null else ({
                    Tool(G.ArrowLeft, t(R.string.desktop_all), Modifier.testTag("desktop-return")) { page.back(fleet) }
                })) {
                    Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("desktop-refresh"), enabled = enabled) {
                        page.show(item, page.full)
                    }
                    Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("desktop-options"),
                        enabled = enabled && bitmap != null) { page.menu = true }
                }
                if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                page.problem?.let { ErrorNote(t(it)) }
                if (page.recording) Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    CopyText(t(R.string.desktop_recording) + " · ${page.seconds} s", Modifier.weight(1f), ink.danger)
                    Tool(G.CircleStop, t(R.string.movie_end), Modifier.testTag("desktop-record-stop"),
                        enabled = enabled, color = ink.danger) { page.finishMovie(fleet) }
                }
            }
            if (bitmap != null) ZoomPicture(bitmap, item.label, Modifier.weight(1f).fillMaxWidth()
                .background(ink.raised).testTag("desktop-image"))
            else Spacer(Modifier.weight(1f))
            if (!page.immersive) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceEvenly) {
                val ready = enabled && bitmap != null
                Tool(G.ChevronLeft, t(R.string.back), Modifier.testTag("desktop-back"), enabled = ready) {
                    page.perform(Command.Back, fleet)
                }
                Tool(G.ChevronRight, t(R.string.next), Modifier.testTag("desktop-forward"), enabled = ready) {
                    page.perform(Command.Forward, fleet)
                }
                Tool(G.ArrowUp, t(R.string.desktop_up), Modifier.testTag("desktop-up"), enabled = ready) {
                    page.perform(Command.Up, fleet)
                }
                Tool(G.ArrowDown, t(R.string.desktop_down), Modifier.testTag("desktop-down"), enabled = ready) {
                    page.perform(Command.Down, fleet)
                }
                Tool(G.MousePointer2, t(R.string.desktop_elements), Modifier.testTag("desktop-elements"), enabled = ready) {
                    page.inspect(null)
                }
                Tool(G.Camera, t(R.string.markup_capture), Modifier.testTag("desktop-mark"),
                    enabled = ready && !page.recording) { page.mark(fleet) }
                Tool(G.Maximize, t(R.string.full_screen), Modifier.testTag("desktop-fullscreen"),
                    enabled = ready && !page.recording) { page.immersive = true }
            }
        }
        if (page.immersive) Tool(G.Minimize, t(R.string.exit_full_screen), Modifier.align(Alignment.BottomEnd)
            .padding(12.dp).clip(RoundedCornerShape(24.dp)).background(ink.layer).testTag("desktop-restore")) {
            page.immersive = false
        }
    }
}

@Composable
private fun DesktopActions(fleet: Fleet, page: DesktopPage) {
    val item = page.selected ?: return
    val close = { page.menu = false }
    @Composable fun command(key: Int, name: String, icon: G, action: Command) {
        Detail(t(key), Modifier.testTag("desktop-$name"), icon = icon) { page.perform(action, fleet) }
    }
    Sheet(item.label, close) {
        Group {
            Detail(t(if (page.full) R.string.desktop_frame else R.string.desktop_full),
                Modifier.testTag("desktop-fullpage"), icon = G.ScanLine) { page.show(item, !page.full) }
            Rule()
            command(R.string.desktop_show, "show", G.Monitor, Command.Show)
            Rule()
            command(R.string.desktop_reload, "reload", G.RefreshCw, Command.Reload)
            Rule()
            command(R.string.desktop_stop, "stop", G.CircleStop, Command.Stop)
            Rule()
            command(R.string.desktop_developer, "devtools", G.SquareTerminal, Command.DevTools)
            Rule()
            Detail(t(if (page.recording) R.string.movie_end else R.string.movie_start), Modifier.testTag("desktop-record"),
                subtitle = when {
                    page.recording -> null
                    item.recording -> t(R.string.desktop_recording)
                    !item.visible -> t(R.string.desktop_show_first)
                    else -> null
                },
                icon = if (page.recording) G.CircleStop else G.Video,
                enabled = page.recording || item.visible && !item.recording) {
                close()
                if (page.recording) page.finishMovie(fleet) else page.confirmRecording = true
            }
        }
        Section(t(R.string.desktop_viewport))
        Group {
            command(R.string.desktop_phone, "phone", G.Smartphone, Command.Phone)
            Rule()
            command(R.string.desktop_tablet, "tablet", G.Tablet, Command.Tablet)
            Rule()
            command(R.string.desktop_reset, "reset", G.Monitor, Command.Reset)
        }
        Section(t(R.string.desktop_report))
        Group {
            for ((index, report) in ChromiumReport.entries.withIndex()) {
                if (index > 0) Rule()
                Detail(t(report.label), Modifier.testTag("desktop-report-${report.name.lowercase()}"),
                    icon = report.icon) { page.inspect(report) }
            }
        }
    }
}
