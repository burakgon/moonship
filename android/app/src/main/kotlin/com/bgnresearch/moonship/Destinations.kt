package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.waiting

internal enum class LaunchPoint(val tag: String) { Workspace("workspace"), Sessions("sessions"), Computer("computer") }

/** Keep the paths to the user's work visible without taking a row away
 * from the terminal when the software keyboard has very little space. */
@Composable
internal fun Destinations(fleet: Fleet, host: Computer, point: LaunchPoint) {
    val active = host.selectedSession
    val bridge = host.profile.isBridge
    val project = active?.let { !it.raw && !it.closing && !it.ended &&
        it.facts.exitStatus == null && it.facts.folder.startsWith('/') &&
        (host.interactive || it.projectDrafts.isNotEmpty()) } == true
    val waiting = bridge && host.interactive &&
        (host.facts.values.any { it.exitStatus == null && it.openAsyncQuestions > 0 } ||
            (host.agents.fresh && host.agents.previews.any { it.waiting }))
    val prefix = point.tag + "-"
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
        val scale = LocalDensity.current.fontScale
        val wide = maxWidth >= 740.dp && scale < 1.3f
        val symbols = maxWidth >= (if (point == LaunchPoint.Sessions) 380.dp else 333.dp) && scale < 1.14f
        val count = if (maxWidth.value / scale < 246) 2 else if (wide) 6 else 3
        FlowRow(
            Modifier.fillMaxWidth(), maxItemsInEachRow = count,
            horizontalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            if (point != LaunchPoint.Sessions) {
                Destination(t(R.string.start_sessions), prefix + "sessions", if (symbols) G.List else null) {
                    fleet.open(Panel.Terminals(host))
                }
            } else {
                Destination(t(R.string.new_terminal), prefix + "new", if (symbols) G.Plus else null,
                    enabled = host.interactive) {
                    fleet.show(host)
                    host.newTerminal()
                }
            }
            if (bridge) {
                Destination(t(R.string.agents), prefix + "agents", if (symbols) G.Bot else null,
                    featured = true, waiting = waiting) { fleet.openAgents(host) }
            }
            if (project) {
                Destination(t(R.string.doc_open), prefix + "project", if (symbols) G.TextSearch else null) {
                    if (active.active && host.sessions[active.id] === active) {
                        if (fleet.selected !== host) fleet.show(host)
                        fleet.open(ProjectFilesPage(active))
                    }
                }
            } else if (host.canUseFiles) {
                Destination(t(R.string.files), prefix + "files", if (symbols) G.Folder else null,
                    enabled = host.interactive) { fleet.open(FileBrowser(host, active)) }
            }
            if (wide && point == LaunchPoint.Workspace) {
                if (project) {
                    Destination(t(R.string.changes), prefix + "changes", G.GitPullRequest, enabled = host.interactive) {
                        if (active.active && host.sessions[active.id] === active) fleet.open(ReviewPage(active))
                    }
                }
                Destination(t(R.string.browser), prefix + "browser", G.Globe) { fleet.open(BrowserPage(host)) }
            }
        }
    }
}

@Composable
private fun RowScope.Destination(
    text: String, tag: String, icon: G?, enabled: Boolean = true,
    featured: Boolean = false, waiting: Boolean = false, click: () -> Unit,
) {
    val color = if (!enabled) ink.quiet else if (featured) ink.tint else ink.text
    Row(
        Modifier.weight(1f).heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp))
            .testTag(tag).clickable(enabled, role = Role.Button, onClick = click)
            .padding(vertical = 5.dp).clip(RoundedCornerShape(12.dp))
            .background(if (featured) ink.tint.copy(alpha = 0.13f) else ink.raised)
            .padding(horizontal = 4.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
    ) {
        if (icon != null) Glyph(icon, tint = color, size = 17.dp)
        Text(text, Modifier.weight(1f, fill = false), color = color, fontSize = 13.sp, lineHeight = 17.sp,
            fontWeight = if (featured) FontWeight.SemiBold else FontWeight.Medium, textAlign = TextAlign.Center)
        if (waiting) {
            val hint = t(R.string.agent_waiting_badge)
            Spacer(Modifier.size(7.dp).clip(RoundedCornerShape(4.dp)).background(ink.warning)
                .semantics { contentDescription = hint })
        }
    }
}
