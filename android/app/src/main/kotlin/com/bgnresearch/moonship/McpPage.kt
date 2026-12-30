package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.lacking
import com.bgnresearch.moonship.bridge.serverNames
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.CardPress
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.card
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tells
import com.bgnresearch.moonship.kit.toEnd
import java.io.Closeable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** MCP Servers: which server is on which of the computers, and a switch that puts it there or takes it away. What was begun is known by the Fleet ([FleetMcp]), so it goes on,
 * and is told, whether the page is open or not. */
internal class McpPage(val fleet: Fleet) : Panel, Closeable {
    override val subject get() = "mcp"
    override fun close() = fleet.mcp.leave()
}

@Composable
internal fun McpScreen(fleet: Fleet) {
    val mcp = fleet.mcp
    val back = waysBack(fleet)
    // One that is reached over SSH alone has no Moonship there.
    val hosts = fleet.saved.filter { it.profile.isBridge }
    val lone = hosts.singleOrNull()
    val away = buildSet { for (host in hosts) key(host.id) { if (isAway(host)) add(host.id) } }
    // As the page opens, as the app comes back to it, and once another computer is there.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(hosts.filter { it.interactive && mcp.place(it).able == true }.map { it.id to it.connectionId }) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { for (host in hosts) launch { mcp.read(host) } }
    }
    val computers = hosts.map { host ->
        McpComputer(mcp.place(host, here = host.id !in away), host.profile.name, host.awayWord, mcp.failure(host.id), before = host.versions.ability?.moonship == false)
    }
    val places = computers.map { it.place }
    val reads = places.any { it.here && it.able != false && !it.failed && it.list == null }
    // They come together, so that none steps in between others under the finger. A computer that takes long is not waited for.
    var drawn by remember { mutableStateOf(!reads) }
    LaunchedEffect(reads) {
        if (reads) delay(TOGETHER)
        drawn = true
    }
    val groups = if (!drawn) emptyList() else places.serverNames().map { name -> mcpGroup(name, computers, { mcp.doing(it, name) }, { mcp.refusal(it, name) }) }
    val alone = if (!drawn || groups.isNotEmpty() || lone != null && lone.id in away) emptyList() else computers.mapNotNull { it.alone() }
    var pulled by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    McpView(groups, alone, { group, row, on -> fleet.lookup(row.id)?.let { if (on) mcp.put(group.name, listOf(it)) else mcp.remove(it, group.name) } },
        { group -> mcp.put(group.name, places.lacking(group.name).mapNotNull { fleet.lookup(it.id) }) }, { fleet.openRow(UpdatesPage(fleet, fleet.lookup(it))) }, fleet::back,
        lone?.takeIf { it.id in away }?.let { t(it.awayWord) }, pulled, {
            scope.launch {
                pulled = true
                try {
                    coroutineScope { for (host in hosts) launch { mcp.read(host) } }
                } finally {
                    pulled = false
                }
            }
        }, when {
            groups.isNotEmpty() -> null
            hosts.isEmpty() || lone != null && lone.id in away -> ({ NoServers(lone, back) })
            reads -> ({ PlaceState(PlaceState.Reading, "", tag = "mcp-place", failed = "", empty = PlaceWords("")) })
            places.any { it.reads } -> ({ NoServers(null, back, some = true) })
            else -> null
        })
    mcp.asks?.let { McpQuestion(mcp, it) }
}

/** What is asked before a server goes to other computers, by the names and the places of what goes along; and before it is taken away. */
@Composable
private fun McpQuestion(mcp: FleetMcp, ask: McpAsk) = when (ask) {
    is McpAsk.Put -> {
        val along = ask.along
        AskBeside(said(along.asked(ask.to.map { visibleText(it.profile.name) })), along.answers().map { (words, keys) ->
            Answer(t(words), if (keys) "mcp-ask-keys" else "mcp-ask-put", danger = false) { mcp.put(ask, keys) }
        }, mcp::dismiss, "mcp-ask", along.lines(visibleText(ask.source.profile.name), here(R.string.mcp_goes, R.string.mcp_goes_tablet)).map { said(it) })
    }
    is McpAsk.Remove -> AskBeside(t(R.string.mcp_remove_ask, ask.name, visibleText(ask.host.profile.name)), listOf(Answer(t(R.string.remove), "mcp-remove-yes") { mcp.remove(ask) }),
        mcp::dismiss, "mcp-remove", listOfNotNull(t(R.string.mcp_remove_about), if (ask.last) t(R.string.mcp_remove_last) else null))
}

/** The page as it is seen: a card for each server with a row for each computer. [alone] are the computers that have something to say while there is no server to say it at, and
 * [place] is what stands where there is none. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun McpView(groups: List<McpGroup>, alone: List<McpRow>, turn: (McpGroup, McpRow, Boolean) -> Unit, all: (McpGroup) -> Unit, update: (String) -> Unit, back: () -> Unit,
    subtitle: String? = null, pulled: Boolean = false, pull: () -> Unit = {}, place: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxSize().testTag("mcp-page")) {
        PageHead(t(R.string.panel_mcp), subtitle = subtitle, back = back)
        PullToRefreshBox(pulled, pull, Modifier.weight(1f).fillMaxWidth()) {
            LazyColumn(Modifier.fillMaxSize().toEnd().testTag("mcp-list"), contentPadding = PaddingValues(bottom = 12.dp + LocalEnd.current)) {
                for (group in groups) cardOf(group, { row, on -> turn(group, row, on) }, { all(group) }, update)
                if (alone.isNotEmpty()) card("alone") { for (row in alone) row(row.id) { ComputerRow(row, "mcp-alone-" + row.id, {}, update) } }
                if (place != null) item("place") { Box(Modifier.fillParentMaxHeight(if (alone.isEmpty()) .75f else .5f)) { place() } }
            }
        }
    }
}

private fun LazyListScope.cardOf(group: McpGroup, turn: (McpRow, Boolean) -> Unit, all: () -> Unit, update: (String) -> Unit) {
    item(group.id + "/name", "name") {
        Column(Modifier.inPage().padding(top = 18.dp, bottom = 6.dp).padding(horizontal = Measure.margin + Measure.inset).semantics(mergeDescendants = true) { heading() }) {
            NameText(visibleText(group.name), style = Type.row.copy(fontWeight = FontWeight.SemiBold))
            if (group.shown.isNotEmpty()) NameText(visibleText(group.shown), color = ink.muted, style = Type.second)
        }
    }
    card(group.id, apart = 0.dp) {
        for (row in group.rows) row(row.id) { ComputerRow(row, "mcp-${group.id}-${row.id}", { turn(row, it) }, update) }
        if (group.all) row("all") { CardPress(t(R.string.mcp_put_all), "mcp-all-" + group.id, onClick = all) }
    }
}

/** A computer under a server: its name, how the server is there, and the switch for that. What was refused there last stands under it. */
@Composable
private fun ComputerRow(row: McpRow, tag: String, turn: (Boolean) -> Unit, update: (String) -> Unit) = Column {
    val updates = row.update
    val refused = row.refused
    val whole = if (row.on == null) Modifier else Modifier.toggleable(row.on, !row.waits, Role.Switch, onValueChange = turn)
    val end: (@Composable () -> Unit)? = when {
        row.on != null -> ({ OnOff(row.on, enabled = !row.waits) })
        updates != null && refused == null -> ({ Word(t(R.string.updates_way), UPDATE_TAG) { update(updates) } })
        else -> null
    }
    // A word that is pressed brings its own room at the end.
    WordsAndEnd(Type.body, Modifier.fillMaxWidth().then(whole).testTag(tag).padding(start = Measure.inset, end = if (row.on == null && end != null) 0.dp else Measure.inset),
        gap = if (row.on == null) 0.dp else 16.dp, around = ROOM, below = 0.dp, hang = if (row.on == null) Measure.margin else 0.dp, most = 99, end = end) {
        Column(Modifier.heightIn(min = 56.dp).padding(vertical = ROOM).then(if (row.on == null) Modifier.semantics(mergeDescendants = true) {} else Modifier),
            Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
            NameText(row.computer, style = Type.body.copy(lineHeight = Type.row.lineHeight))
            NameText(said(row.line), color = when (row.tone) {
                UpdateLine.Tone.Quiet -> ink.muted
                UpdateLine.Tone.Asks -> ink.warning
                UpdateLine.Tone.Failed -> ink.danger
            }, style = Type.second)
            if (row.why != null) NameText(said(row.why), color = ink.muted, style = Type.second)
        }
    }
    if (refused != null) said(refused).let { words ->
        val at = Modifier.testTag("$tag-refused").tells(words).padding(start = Measure.inset)
        if (updates != null) UpdateSentence(words, at.padding(bottom = 4.dp), ink.danger, Type.second) { update(updates) }
        else NameText(words, at.padding(end = Measure.inset, bottom = ROOM + 2.dp), ink.danger, Type.second)
    }
}

/** The page where no computer has a server, or none can tell of any: [lone] is the only one, while it is away. */
@Composable
private fun NoServers(lone: Computer?, back: (Computer) -> Unit, some: Boolean = false) =
    PlaceState(if (lone?.connecting == true) PlaceState.Dialing else PlaceState.Empty, visibleText(lone?.profile?.name.orEmpty()), tag = "mcp-place", failed = "",
        empty = if (lone != null) awayWords(lone, back) else PlaceWords(t(R.string.mcp_empty), t(if (some) R.string.mcp_empty_how else R.string.tasks_from), icon = G.Server))

/** What the words of a row keep free over and under themselves. */
private val ROOM = 9.dp
/** So long, in ms, the computers are waited for before the servers are shown that came. */
private const val TOGETHER = 2_500L
