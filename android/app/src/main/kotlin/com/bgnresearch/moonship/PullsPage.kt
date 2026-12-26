package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject

/** Every pull request a workspace of a connected computer has, as each computer's watcher last saw them, those that need the
 * person first: checks that fail, a conflict, changes asked for. A press opens the request's page. */
internal class PullsPage(val fleet: Fleet) : Panel { override val subject get() = "pulls" }

/** Whether a watched pull request waits on the person: its checks fail, it conflicts with its base, or changes were asked. */
internal val JSONObject.needsYou: Boolean
    get() = optString("state").lowercase() == "open" &&
        (optString("checks") == "failing" || optBoolean("conflict") || optString("review") == "changes")

@Composable
internal fun PullsScreen(fleet: Fleet, page: PullsPage) {
    val hosts = fleet.saved.filter { it.board.able }
    LaunchedEffect(hosts.map { it.connectionId }) { for (host in hosts) host.board.readPulls(force = true) }
    val rows = hosts.flatMap { host ->
        host.board.pulls.mapNotNull { (id, pull) -> host.projects.listing.workspaces.holding(id)?.let { WatchedPull(host, it, id, pull) } }
    }.sortedWith(compareByDescending<WatchedPull> { it.pull.needsYou }
        .thenByDescending { it.pull.optString("state").lowercase() == "open" }
        .thenByDescending { (it.pull.opt("number") as? Number)?.toLong() ?: 0L })
    Column(Modifier.fillMaxSize().testTag("pulls-page")) {
        Top(t(R.string.more_pulls), null, { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 24.dp)) {
            when {
                hosts.isEmpty() -> item("older") {
                    val old = fleet.saved.firstOrNull { it.interactive && it.profile.isBridge }
                    if (old == null) Quiet(t(R.string.pulls_older)) else UpdateSentence(t(R.string.pulls_older), Modifier.padding(horizontal = 8.dp, vertical = 16.dp)) { fleet.openUpdates(old) }
                }
                rows.isEmpty() -> item("none") { Quiet(t(R.string.pulls_none)) }
            }
            for (one in rows) item(one.host.id + "/" + one.of) { PullRow(fleet, one, hosts.size > 1) }
        }
    }
}

/** One of the list: that of a workspace, or [of] one repository of several there. */
private class WatchedPull(val host: Computer, val row: WorkspaceInfo, val of: String, val pull: JSONObject)

@Composable
private fun Quiet(words: String) = Text(words, Modifier.padding(horizontal = 8.dp, vertical = 16.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)

/** A pull request: its number and its workspace's name, its state in words, and where it is. */
@Composable
private fun PullRow(fleet: Fleet, one: WatchedPull, named: Boolean) {
    val (host, ws, pull) = Triple(one.host, one.row, one.pull)
    val number = (pull.opt("number") as? Number)?.toLong() ?: return
    val called = ws.called(number, one.of)
    val state = pull.optString("state").lowercase()
    val (words, tone) = when {
        state == "merged" -> t(R.string.pull_merged) to ink.quiet
        state == "closed" -> t(R.string.pull_closed) to ink.quiet
        pull.optBoolean("conflict") -> t(R.string.pull_conflict) to ink.danger
        pull.optString("checks") == "failing" -> t(R.string.pull_failing) to ink.danger
        pull.optString("review") == "changes" -> t(R.string.pulls_changes_asked) to ink.warning
        pull.optString("checks") == "running" -> t(R.string.pull_running) to ink.muted
        pull.optString("checks") == "passing" -> t(R.string.pull_passing) to ink.good
        else -> t(R.string.pulls_open) to ink.muted
    }
    val where = listOfNotNull(visibleText(ws.project), host.profile.name.takeIf { named }?.let(::visibleText)).joinToString(" · ")
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { fleet.open(PullPage(host, ws, number, one.of)) }
        .semantics(mergeDescendants = true) {}.testTag("pulls-row-" + called.removePrefix("#")).padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Glyph(G.GitPullRequest, tint = tone, size = 18.dp)
        val stands: @Composable () -> Unit = { Text(words, color = tone, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val aloud = visibleText(ws.headed(number, one.of, whole = true))
            Text(visibleText(ws.headed(number, one.of)), Modifier.semantics { contentDescription = aloud }, color = ink.text, fontSize = 16.sp, maxLines = 2,
                overflow = TextOverflow.Ellipsis)
            Text(where, color = ink.quiet, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // Beside large words the name would have no room left.
            if (largeText) stands()
        }
        if (!largeText) stands()
    }
}
