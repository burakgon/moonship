package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject

/** Every pull request a workspace of a connected computer has, as each computer's watcher last saw them, those that need the
 * person first: checks that fail, a conflict, changes asked for. A press opens the request's page. */
internal class PullsPage(val fleet: Fleet) : Panel

/** Whether a watched pull request waits on the person: its checks fail, it conflicts with its base, or changes were asked. */
internal val JSONObject.needsYou: Boolean
    get() = optString("state").lowercase() == "open" &&
        (optString("checks") == "failing" || optBoolean("conflict") || optString("review") == "changes")

@Composable
internal fun PullsScreen(fleet: Fleet, page: PullsPage) {
    val hosts = fleet.saved.filter { it.board.able }
    LaunchedEffect(hosts.map { it.connectionId }) { for (host in hosts) host.board.readPulls(force = true) }
    val rows = hosts.flatMap { host ->
        host.board.pulls.mapNotNull { (id, pull) -> host.projects.listing.workspaces.firstOrNull { it.id == id }?.let { Triple(host, it, pull) } }
    }.sortedWith(compareByDescending<Triple<Computer, WorkspaceInfo, JSONObject>> { it.third.needsYou }
        .thenByDescending { it.third.optString("state").lowercase() == "open" }
        .thenByDescending { (it.third.opt("number") as? Number)?.toLong() ?: 0L })
    Column(Modifier.fillMaxSize().testTag("pulls-page")) {
        Top(t(R.string.more_pulls), null, { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 24.dp)) {
            when {
                hosts.isEmpty() -> item("older") { Quiet(t(R.string.pulls_older)) }
                rows.isEmpty() -> item("none") { Quiet(t(R.string.pulls_none)) }
            }
            for ((host, ws, pull) in rows) item(host.id + "/" + ws.id) { PullRow(fleet, host, ws, pull, hosts.size > 1) }
        }
    }
}

@Composable
private fun Quiet(words: String) = Text(words, Modifier.padding(horizontal = 8.dp, vertical = 16.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)

/** A pull request: its number and its workspace's name, its state in words, and where it is. */
@Composable
private fun PullRow(fleet: Fleet, host: Computer, ws: WorkspaceInfo, pull: JSONObject, named: Boolean) {
    val number = (pull.opt("number") as? Number)?.toLong() ?: return
    val state = pull.optString("state").lowercase()
    val (words, tone) = when {
        state == "merged" -> t(R.string.pull_merged) to ink.quiet
        state == "closed" -> t(R.string.pull_closed) to ink.quiet
        pull.optBoolean("conflict") -> t(R.string.pull_conflict) to ink.warning
        pull.optString("checks") == "failing" -> t(R.string.pull_failing) to ink.danger
        pull.optString("review") == "changes" -> t(R.string.pulls_changes_asked) to ink.warning
        pull.optString("checks") == "running" -> t(R.string.pull_running) to ink.muted
        pull.optString("checks") == "passing" -> t(R.string.pull_passing) to ink.good
        else -> t(R.string.pulls_open) to ink.muted
    }
    val where = listOfNotNull(visibleText(ws.project), host.profile.name.takeIf { named }?.let(::visibleText)).joinToString(" · ")
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { fleet.open(PullPage(host, ws, number)) }
        .semantics(mergeDescendants = true) {}.testTag("pulls-row-$number").padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Glyph(G.GitPullRequest, tint = tone, size = 18.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("#$number " + visibleText(ws.name), color = ink.text, fontSize = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(where, color = ink.quiet, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(words, color = tone, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

/** Every project of the connected computers with how many workspaces it has, New Workspace in each, and Open a Folder. */
internal class ProjectsPage(val fleet: Fleet) : Panel

@Composable
internal fun ProjectsScreen(fleet: Fleet, page: ProjectsPage) {
    val hosts = fleet.saved.filter { it.interactive && it.profile.isBridge }
    Column(Modifier.fillMaxSize().testTag("projects-page")) {
        Top(t(R.string.more_projects), null, { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 24.dp)) {
            if (hosts.isEmpty()) item("none") { Quiet(t(R.string.projects_none)) }
            for (host in hosts) {
                val all = host.projects.listing.workspaces.filter { it.id.isNotEmpty() }
                val roots = all.filter { it.folder == it.root }.distinctBy { it.root }.ifEmpty { all.distinctBy { it.root } }
                if (hosts.size > 1) item("h/" + host.id) { Section(visibleText(host.profile.name), Modifier.padding(start = 6.dp, top = 8.dp)) }
                for (root in roots) item(host.id + "/" + root.root) {
                    val count = all.count { it.root == root.root }
                    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 6.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Box(Modifier.size(34.dp).clip(RoundedCornerShape(9.dp)).background(ink.group), contentAlignment = Alignment.Center) {
                            Text(letters(root.project), color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(visibleText(root.project), color = ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(androidx.compose.ui.res.pluralStringResource(R.plurals.projects_workspaces, count, count), color = ink.quiet,
                                fontSize = 13.5.sp, maxLines = 1)
                        }
                        androidx.compose.material3.TextButton({ fleet.newWorkspace(host, root) }, Modifier.testTag("projects-new-${root.id}")) {
                            Glyph(G.Plus, tint = ink.tint, size = 16.dp)
                            Text(t(R.string.projects_new), Modifier.padding(start = 6.dp), color = ink.tint, fontSize = 15.sp)
                        }
                    }
                }
                item("open/" + host.id) {
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { fleet.open(AddProject(host)) }
                        .padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Glyph(G.FolderPlus, tint = ink.tint, size = 18.dp)
                        Text(t(R.string.open_folder_here), color = ink.tint, fontSize = 15.sp)
                    }
                }
            }
        }
    }
}
