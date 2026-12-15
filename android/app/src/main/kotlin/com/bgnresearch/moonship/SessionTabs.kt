package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Request

@Composable
internal fun RowScope.TerminalTabs(state: WorkspaceState, current: Int, ids: List<Int>) {
    val host = state.host
    val focus = LocalFocusManager.current
    val scroll = rememberLazyListState()
    val documents = host.projects.documents
    val document = host.selectedSession?.document
    LaunchedEffect(current, ids, documents, document) {
        val at = if (document == null) ids.indexOf(current) else ids.size + documents.indexOf(document)
        if (at < 0) return@LaunchedEffect
        val visible = scroll.layoutInfo.visibleItemsInfo.firstOrNull { it.index == at }
        if (visible == null || visible.offset < 0 || visible.offset + visible.size > scroll.layoutInfo.viewportEndOffset)
            scroll.scrollToItem(at)
    }
    LazyRow(Modifier.weight(1f).testTag("workspace-tabs"), state = scroll,
        contentPadding = PaddingValues(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        items(ids, key = { it }) { id ->
            val session = host.sessions[id] ?: return@items
            val active = current == id && document == null
            val pinned = id in host.sidebar.pins
            val close = active && ids.size > 1
            val title = visibleText(session.tabTitle)
            val options = t(R.string.pane_options, title)
            fun act(menu: Boolean) {
                if (host.sessions[id] !== session || id !in host.projects.tabs || session.closing) return
                focus.clearFocus()
                if (menu) state.tabOptions = Target(session) else host.select(id)
            }
            Box(contentAlignment = Alignment.Center) {
                if (active) Spacer(Modifier.matchParentSize().padding(vertical = 5.dp)
                    .clip(RoundedCornerShape(7.dp)).background(ink.raised))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.heightIn(min = 48.dp).testTag("workspace-tab-$id").semantics { selected = active }
                        .combinedClickable(enabled = !session.closing, role = Role.Tab,
                            onLongClickLabel = options, onLongClick = { act(true) },
                            onClickLabel = options.takeIf { active }, onClick = { act(active) },
                        ).padding(start = 9.dp, end = if (close) 0.dp else 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        SessionMark(session)
                        Text(title, Modifier.widthIn(max = if (active) 158.dp else 134.dp),
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            fontSize = 13.sp, lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            color = if (active) ink.text else ink.muted)
                        if (pinned) {
                            val label = t(R.string.pin)
                            Glyph(G.Pin, Modifier.semantics { contentDescription = label }, ink.muted, 13.dp)
                        }
                    }
                    if (close) {
                        val label = t(R.string.close_tab, title)
                        Box(Modifier.size(48.dp).testTag("tab-close-$id")
                            .semantics { contentDescription = label }
                            .clickable(host.interactive && !session.closing, role = Role.Button) {
                                val target = Target(session)
                                if (target.selected) state.closing = CloseIntent(target)
                            }, contentAlignment = Alignment.Center) {
                            Glyph(G.X, tint = ink.muted, size = 17.dp)
                        }
                    }
                }
            }
        }
        items(documents, key = { "document/" + it.absolute }) { tab ->
            val active = document === tab
            val label = remember(tab, documents) { visibleText(tab.title(documents)) }
            val path = visibleText(tab.path)
            Row(Modifier.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.heightIn(min = 48.dp).testTag("file-tab-${tab.path}")
                    .semantics { selected = active; contentDescription = path }
                    .clickable(role = Role.Tab) { focus.clearFocus(); tab.select() }
                    .padding(vertical = 5.dp).clip(RoundedCornerShape(7.dp))
                    .background(if (active) ink.raised else ink.layer)
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Glyph(G.FileCode, tint = if (active) ink.tint else ink.muted, size = 16.dp)
                    Text(label, Modifier.widthIn(max = 156.dp),
                        color = if (active) ink.text else ink.muted, fontSize = 13.sp,
                        lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    if (tab.dirty) {
                        val hint = t(R.string.file_draft)
                        Glyph(G.Pencil, Modifier.semantics { contentDescription = hint }, tint = ink.tint, size = 14.dp)
                    }
                }
                if (active) Tool(G.X, t(R.string.close_tab, label), Modifier.testTag("file-tab-close"),
                    color = ink.muted, enabled = !tab.saving) { tab.leaving = true }
            }
        }
    }
}

@Composable
internal fun TabActions(state: WorkspaceState, target: Target) {
    val session = target.session
    val host = target.host
    val close = { state.tabOptions = null }
    val pinned = target.id in host.sidebar.pins
    fun valid() = target.valid && state.fleet.panel == null && !state.fleet.locked &&
        state.fleet.selected === host && target.id in host.projects.tabs
    fun choose(action: () -> Unit) {
        close()
        if (!valid()) return
        if (!session.active || session.document != null) host.select(session.id)
        if (target.selected) action()
    }
    Sheet(visibleText(session.tabTitle), close) {
        CopyText(host.profile.name + " · " + visibleText(session.facts.folder))
        if (!valid()) ErrorNote(t(R.string.target_changed))
        else Group {
            if (session.facts.conversation) {
                val chat = session.showChat
                Detail(t(if (chat) R.string.terminal else R.string.agent_thread),
                    icon = if (chat) G.SquareTerminal else G.MessagesSquare) { choose { session.presentChat(!chat) } }
                Rule()
                if (session.chatOverride != null) {
                    Detail(t(R.string.agent_chat_reset), Modifier.testTag("tab-default"),
                        subtitle = t(if (prefs.openChat) R.string.agent_thread else R.string.terminal), icon = G.RotateCcw) {
                        choose { session.presentChat(null) }
                    }
                    Rule()
                }
            }
            Detail(t(if (pinned) R.string.unpin else R.string.pin), Modifier.testTag("tab-pin"),
                icon = if (pinned) G.PinOff else G.Pin) {
                if (valid() && pinned == (target.id in host.sidebar.pins)) host.perform(Request.pin(target.id, !pinned))
                close()
            }
            Rule()
            Detail(t(R.string.rename), Modifier.testTag("tab-rename"), icon = G.Pencil) { choose { state.rename = target } }
            Rule()
            Detail(t(R.string.more_tools), icon = G.Ellipsis) { choose { state.actions = target } }
            Rule()
            Detail(t(R.string.terminal_close), Modifier.testTag("tab-close"), icon = G.X, danger = true) {
                if (valid()) state.closing = CloseIntent(target)
                close()
            }
        }
    }
}
