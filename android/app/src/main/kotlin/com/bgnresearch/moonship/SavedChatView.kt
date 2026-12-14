package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.SavedChat

@Composable
internal fun SavedChatView(fleet: Fleet, page: AgentLibrary, item: SavedChat, back: () -> Unit) {
    val host = page.host
    val current = page.transcript
    val entries = remember(current) { current?.entries().orEmpty() }
    val state = rememberLazyListState()
    var pinned by remember { mutableStateOf(true) }
    var options by remember { mutableStateOf(false) }
    if (page.searching) {
        ConversationSearch(entries, back) {
            page.searching = false
            page.jump = it
        }
        return
    }
    val context = LocalContext.current
    LaunchedEffect(state) {
        snapshotFlow { state.isScrollInProgress }.collect { moving ->
            if (!moving) pinned = !state.canScrollForward
        }
    }
    LaunchedEffect(current, page.jump) {
        if (entries.isNotEmpty()) {
            val index = entries.indexOfFirst { it.id == page.jump }
            if (index >= 0) {
                state.scrollToItem(index)
                page.jump = null
                pinned = !state.canScrollForward
            } else if (pinned) state.scrollToItem(entries.size)
        }
    }
    Column(Modifier.fillMaxSize()) {
        Top(item.title.ifEmpty { item.program.label }, item.program.label + " · " + item.project,
            { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.TextSearch, t(R.string.search), Modifier.testTag("saved-find"), enabled = entries.isNotEmpty()) {
                page.searching = true
            }
            Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("saved-options"), enabled = !page.busy) { options = true }
        }
        if (page.reading || page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (page.following) Row(Modifier.fillMaxWidth().padding(horizontal = 17.dp), verticalAlignment = Alignment.CenterVertically) {
            Glyph(G.AudioLines, tint = ink.good)
            CopyText(t(R.string.saved_following), Modifier.weight(1f).padding(start = 8.dp), color = ink.good)
            TextButton(page::stop, Modifier.testTag("saved-stop")) { Text(t(R.string.stop)) }
        }
        if (current?.partial == true) CopyText(t(R.string.saved_partial), Modifier.padding(16.dp), color = ink.warning)
        page.problem?.let { issue ->
            ErrorNote(t(issue)) {
                if (page.uncertain) fleet.open(Panel.Terminals(host))
                else if (issue == R.string.saved_verify_failed) page.load()
                else page.read(item)
            }
        }
        if (current != null && entries.isEmpty()) CopyText(t(R.string.saved_no_messages), Modifier.padding(20.dp))
        Box(Modifier.weight(1f).fillMaxWidth()) {
            ReadAloud(item.key) {
                LazyColumn(Modifier.fillMaxSize(), state, contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(20.dp)) {
                    itemsIndexed(entries, key = { _, row -> row.id }) { index, row ->
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            if (row.prompt.isNotEmpty()) SelectionContainer(Modifier.align(Alignment.End)) {
                                Text(row.prompt, Modifier.padding(start = 24.dp).clip(RoundedCornerShape(20.dp))
                                    .background(ink.tint.copy(alpha = 0.12f)).padding(16.dp, 12.dp),
                                    fontSize = 16.sp, lineHeight = 23.sp)
                            }
                            if (row.answer.isNotEmpty()) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Glyph(G.Bot, size = 19.dp)
                                    Text(item.program.label, Modifier.padding(start = 9.dp), fontWeight = FontWeight.SemiBold)
                                }
                                Answer(host, row.answer)
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Tool(G.Copy, t(R.string.copy)) {
                                        context.copy(row.answer)
                                        host.notice = R.string.copied
                                    }
                                    Speak(row.id, row.answer, index)
                                }
                                VoiceProblem(row.id)
                            }
                        }
                    }
                    item { Spacer(Modifier.height(5.dp)) }
                }
            }
            if (!pinned && state.canScrollForward && entries.isNotEmpty()) SmallFloatingActionButton(
                onClick = { page.jump = entries.last().id; pinned = true },
                modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp),
            ) { Text(t(R.string.saved_latest), Modifier.padding(horizontal = 16.dp)) }
        }
    }
    if (options) Sheet(t(R.string.options), { options = false }) {
        Group {
            Detail(t(R.string.saved_refresh), icon = G.RefreshCw) { options = false; page.read(item) }
            Rule()
            Detail(t(if (page.following) R.string.saved_stop else R.string.saved_follow),
                Modifier.testTag("saved-follow"), icon = if (page.following) G.CirclePause else G.AudioLines) {
                options = false
                if (page.following) page.stop() else page.read(item, true)
            }
            if (host.profile.isBridge) {
                Rule()
                Detail(t(R.string.saved_resume), Modifier.testTag("saved-resume"), icon = G.SquareTerminal,
                    enabled = page.current && current != null && page.problem == null && !page.reading) {
                    options = false
                    page.review()
                }
                Rule()
                Detail(t(R.string.saved_elsewhere), icon = G.List) { options = false; fleet.open(Panel.Terminals(host)) }
            }
        }
    }
    page.review?.let { snapshot ->
        Sheet(t(R.string.saved_resume), back) {
            Group {
                Detail(host.profile.name, subtitle = item.program.label, icon = G.Laptop)
                Rule()
                Detail(t(R.string.folder), subtitle = snapshot.folder, icon = G.Folder)
                Rule()
                Detail(t(R.string.saved_id), subtitle = snapshot.session, icon = G.KeyRound)
            }
            CopyText(t(R.string.saved_resume_hint, host.profile.name))
            Action(t(R.string.saved_resume), Modifier.testTag("confirm-resume"), G.SquareTerminal,
                enabled = page.current && !page.busy) { page.resume(fleet, snapshot) }
            Action(t(R.string.saved_elsewhere), icon = G.List, secondary = true) { fleet.open(Panel.Terminals(host)) }
        }
    }
}
