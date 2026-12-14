package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Side

internal val Session.paneLabel get() = "#$id ${facts.label}"

internal val Side.paneIcon get() = when (this) {
    Side.Left -> G.MoveLeft
    Side.Right -> G.MoveRight
    Side.Up -> G.MoveUp
    Side.Down -> G.MoveDown
}

internal val Side.paneName get() = when (this) {
    Side.Left -> R.string.pane_left
    Side.Right -> R.string.pane_right
    Side.Up -> R.string.pane_up
    Side.Down -> R.string.pane_down
}

@Composable
internal fun MovePanelScreen(fleet: Fleet, page: MovePanel) {
    val move = page.move
    val host = move.host
    val source = move.origin.session
    val other = page.destination
    val current = move.allowed(fleet, page) && (other == null || move.accepts(other))
    val back = { if (other != null && current) page.destination = null else fleet.back() }
    BackHandler { back() }
    fun submit(side: Side? = null) {
        if (move.perform(fleet, page, other, side)) fleet.back()
        else fleet.notice = R.string.pane_lost
    }
    if (other != null || !current) {
        Page(t(R.string.pane_move), back, host.profile.name) {
            if (!current || other == null) {
                ErrorNote(t(R.string.pane_lost))
                Action(t(R.string.back), icon = G.ArrowLeft, onClick = fleet::back)
            } else {
                CopyText(t(R.string.pane_choose_side, source.paneLabel, other.paneLabel), color = ink.text)
                Group {
                    for (side in Side.entries) {
                        if (side != Side.Left) Rule()
                        Detail(t(side.paneName), Modifier.testTag("move-side-${side.name}"), icon = side.paneIcon) {
                            submit(side)
                        }
                    }
                }
                Action(t(R.string.pane_change), icon = G.List, secondary = true, onClick = back)
            }
        }
        return
    }

    val search = remember(page.filter) { ClientSearch(page.filter) }
    val matches = move.others.filter {
        search.score(it.facts, host.profile.name, host.sidebar, host.online) != null
    }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.pane_move), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) })
        LazyColumn(
            Modifier.weight(1f).widthIn(max = 620.dp).fillMaxWidth().testTag("move-list"),
            contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (move.detachable) item {
                Group {
                    Detail(t(R.string.detach_pane), Modifier.testTag("move-detach"), icon = G.PanelsTopLeft,
                        subtitle = source.paneLabel) { submit() }
                }
            }
            item { CopyText(t(R.string.pane_choose_neighbor, source.paneLabel), color = ink.text) }
            if (move.others.size > 6) item {
                Field(page.filter, t(R.string.terminal_filter), Modifier.testTag("move-search"), G.Search) { page.filter = it }
            }
            if (matches.isEmpty()) item { CopyText(t(R.string.no_results)) }
            items(matches, key = { it.id }) { terminal ->
                Group {
                    Detail(terminal.paneLabel, Modifier.testTag("move-to-${terminal.id}"), icon = G.Terminal,
                        subtitle = terminal.facts.folder.ifBlank { null }, enabled = move.accepts(terminal)) {
                        if (move.allowed(fleet, page) && move.accepts(terminal)) page.destination = terminal
                    }
                }
            }
            item { CopyText(t(R.string.pane_drag_guide)) }
        }
    }
}
