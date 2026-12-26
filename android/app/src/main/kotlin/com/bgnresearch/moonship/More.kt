package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.launch

/** More: the places that are not a tab, the computers among them, each account's usage by its name, what is to be updated on them, the MCP servers of their agents, Settings. */
@Composable
internal fun MorePage(fleet: Fleet, compact: Boolean) {
    val hosts = fleet.saved
    LaunchedEffect(hosts.filter { it.interactive }.map { it.connectionId }) {
        for (host in hosts) if (host.interactive && host.agentProfiles != null) host.readPlans()
    }
    LaunchedEffect(hosts.filter { it.interactive && it.projects.hasServers }.map { it.connectionId }) { for (host in hosts) launch { fleet.mcp.readOnce(host) } }
    Column(Modifier.fillMaxSize().testTag("more-page")) {
        Top(t(R.string.frame_more))
        Column(Modifier.weight(1f).toEnd().fillMaxWidth().verticalScroll(rememberScrollState())
            .padding(horizontal = if (compact) 10.dp else 16.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Section(t(R.string.more_places))
            Group {
                val needs = hosts.sumOf { host -> host.board.pulls.values.count { it.needsYou } }
                Detail(t(R.string.more_pulls), Modifier.openBeside("pulls", card = true).testTag("more-pulls"), icon = G.GitPullRequest,
                    end = if (needs > 0) ({ Text(t(R.string.more_needs_you, needs), color = ink.warning, fontSize = 14.sp) }) else null) {
                    fleet.openRow(PullsPage(fleet))
                }
                Rule()
                val projects = hosts.sumOf { host -> host.projects.listing.workspaces.filter { it.id.isNotEmpty() }.distinctBy { it.root }.size }
                Detail(t(R.string.more_projects), Modifier.openBeside("projects", card = true).testTag("more-projects"), icon = G.Folder,
                    end = { Text(projects.toString(), color = ink.muted, fontSize = 14.sp) }) { fleet.openRow(ProjectsPage(fleet)) }
                Rule()
                Detail(t(R.string.computers), Modifier.openBeside("computers", card = true).testTag("more-computers"), icon = G.Monitor,
                    end = { Text(hosts.size.toString(), color = ink.muted, fontSize = 14.sp) }) { fleet.openRow(Panel.Computers) }
            }
            val usage = hosts.filter { it.interactive }.flatMap { host -> UsageList.shown(host.agentProfiles.orEmpty(), host.plans).map { host to it } }
            if (usage.isNotEmpty()) {
                Section(t(R.string.usage))
                Group {
                    val say = appWords()
                    usage.forEachIndexed { at, (host, profile) ->
                        if (at > 0) Rule()
                        UsageLine(fleet, host, profile, say, named = hosts.count { it.interactive } > 1)
                    }
                }
            }
            Group {
                val needs = fleet.updates.count
                Detail(t(R.string.updates_title), Modifier.openBeside("updates", card = true).testTag("more-updates"), if (fleet.updates.runItself) t(R.string.updates_itself_everything) else null,
                    G.Download, end = if (needs > 0) ({ Text(needs.toString(), color = ink.muted, fontSize = 14.sp) }) else null) { fleet.openRow(UpdatesPage(fleet)) }
                Rule()
                if (fleet.mcp.offered) {
                    val servers = fleet.mcp.count
                    Detail(t(R.string.panel_mcp), Modifier.openBeside("mcp", card = true).testTag("more-mcp"), icon = G.Server,
                        end = if (servers == null) null else ({ Text(servers.toString(), color = ink.muted, fontSize = 14.sp) })) { fleet.openRow(McpPage(fleet)) }
                    Rule()
                }
                Detail(t(R.string.settings), Modifier.openBeside("settings", card = true).testTag("more-settings"), icon = G.Settings) { fleet.openRow(Panel.Settings) }
            }
            Spacer(Modifier.height(12.dp + LocalEnd.current))
        }
    }
}

/** One account's plan in More: its ring, its name, and what it has left with when it starts anew; a press opens the
 * computer's Usage. */
@Composable
private fun UsageLine(fleet: Fleet, host: Computer, profile: com.bgnresearch.moonship.bridge.AgentProfile, say: Words, named: Boolean) {
    var open by remember { mutableStateOf(false) }
    val left = PlanWords.row(host.reading(profile), say)
    val clock = planClock(host.clockNow)
    val resets = host.reading(profile)?.shown?.let { LimitLine.of(it, clock.now, say, clock.zone, clock.locale).resets }.orEmpty()
    val name = profile.name.ifEmpty { profile.title }
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button) { open = true }
        .semantics(mergeDescendants = true) {}.testTag("more-usage-${profile.id}").padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        PlanRing(host.planLeft(profile, say), 18.dp)
        Column(Modifier.weight(1f)) {
            Text(visibleText(name), color = ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (named) Text(visibleText(host.profile.name), color = ink.quiet, fontSize = 13.sp, maxLines = 1)
        }
        val words = listOfNotNull(left?.first, resets.takeIf { it.isNotEmpty() }?.let { t(R.string.more_resets, it) }).joinToString(" · ")
        Text(words, color = ink.muted, fontSize = 14.sp, maxLines = 2)
    }
    if (open) UsageSheet(host) { open = false }
}

/** Whether version [a] comes before [b], by their first three numbers. */
internal fun olderThan(a: String, b: String): Boolean {
    fun parts(v: String) = v.split('.', '-', '+').take(3).map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
    val x = parts(a)
    val y = parts(b)
    for (i in 0 until 3) {
        val l = x.getOrElse(i) { 0 }
        val r = y.getOrElse(i) { 0 }
        if (l != r) return l < r
    }
    return false
}
