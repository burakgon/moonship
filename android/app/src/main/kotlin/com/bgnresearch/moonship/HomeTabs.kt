package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The five tabs under the list (0.31), each a word under its icon, in one order on every size of screen. */
internal enum class HomeTab(val words: Int, val glyph: G, val tag: String) {
    Agents(R.string.tab_agents, G.Bot, "tab-agents"),
    Inbox(R.string.tab_inbox, G.Inbox, "tab-inbox"),
    Tasks(R.string.tab_tasks, G.Clock3, "tab-tasks"),
    Issues(R.string.tab_issues, G.CircleDot, "tab-issues"),
    More(R.string.tab_more, G.Ellipsis, "tab-more"),
}

/** A page shown as a tab: no arrow back, since nothing lies under it. */
internal val LocalAsTab = compositionLocalOf { false }

/** The tab's page of Tasks or Issues, made when the tab is chosen and let go when another is. */
internal fun Fleet.choose(tab: HomeTab) {
    if (tab == this.tab) return
    (tabPage as? java.io.Closeable)?.close()
    tabPage = when (tab) {
        HomeTab.Tasks -> TasksPage(this)
        HomeTab.Issues -> IssuesPage(this)
        else -> null
    }
    this.tab = tab
}

/** What a tab shows in the place of the list. */
@Composable
internal fun TabPage(fleet: Fleet, compact: Boolean, list: @Composable () -> Unit) {
    when (fleet.tab) {
        HomeTab.Agents -> list()
        HomeTab.Inbox -> InboxPage(fleet)
        HomeTab.Tasks -> (fleet.tabPage as? TasksPage)?.let { page ->
            androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { TasksScreen(fleet, page) }
        }
        HomeTab.Issues -> (fleet.tabPage as? IssuesPage)?.let { page ->
            androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { IssuesScreen(fleet, page) }
        }
        HomeTab.More -> MorePage(fleet, compact)
    }
}

/** The bar of the five tabs; Inbox with how many notices are unread, in a red badge after its word. */
@Composable
internal fun TabBar(fleet: Fleet) {
    val able = fleet.saved.filter { it.board.able }
    // The badge is the list's own count (0.31): read whenever a computer's list moved.
    LaunchedEffect(able.map { it.board.marks?.notices }) { for (host in able) host.board.noticeBook.readNotices() }
    val unread = able.sumOf { it.board.noticeBook.unread }
    Column(Modifier.fillMaxWidth().background(ink.base)) {
        HorizontalDivider(color = ink.hairline)
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 2.dp).testTag("tab-bar"), verticalAlignment = Alignment.CenterVertically) {
            for (tab in HomeTab.entries) {
                val chosen = fleet.tab == tab
                val tone = if (chosen) ink.tint else ink.muted
                val words = t(tab.words)
                val count = if (tab == HomeTab.Inbox && unread > 0) unread else 0
                Column(Modifier.weight(1f).heightIn(min = 56.dp).clip(RoundedCornerShape(12.dp))
                    .clickable(role = Role.Tab) { fleet.choose(tab) }
                    .semantics(mergeDescendants = true) {
                        selected = chosen
                        if (count > 0) contentDescription = words + ", " + count
                    }.testTag(tab.tag).padding(vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                    Glyph(tab.glyph, tint = tone, size = 21.dp)
                    Row(Modifier.padding(top = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(words, color = tone, fontSize = 11.5.sp, lineHeight = 14.sp, maxLines = 1,
                            fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium)
                        if (count > 0) Box(Modifier.padding(start = 4.dp).heightIn(min = 15.dp).widthIn(min = 15.dp).clip(CircleShape)
                            .background(ink.danger).padding(horizontal = 4.dp), contentAlignment = Alignment.Center) {
                            Text(if (count > 99) "99+" else count.toString(), color = Color.White, fontSize = 10.sp, lineHeight = 12.sp,
                                fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}
