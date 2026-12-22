package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Notice

/** Inbox: every computer's notifications as a page of its own, with Mark All Read. */
@Composable
internal fun InboxPage(fleet: Fleet) {
    Column(Modifier.fillMaxSize().testTag("inbox-page")) {
        Top(t(R.string.tab_inbox))
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp)) {
            if (fleet.saved.none { it.board.able }) Text(t(R.string.inbox_older), Modifier.padding(8.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
            else InboxList(fleet)
        }
    }
}

/** The notifications of every computer, newest first, with Mark All Read. */
@Composable
internal fun InboxList(fleet: Fleet) {
    val hosts = fleet.saved.filter { it.board.able }
    LaunchedEffect(hosts.map { it.board.marks?.notices }) { for (host in hosts) host.board.noticeBook.readNotices() }
    val uri = LocalUriHandler.current
    Column {
        val all = hosts.flatMap { host -> host.board.noticeBook.notices?.list.orEmpty().map { host to it } }.sortedByDescending { it.second.at }
        if (all.any { !it.second.read }) Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
            .clickable(role = Role.Button) { for (host in hosts) host.board.noticeBook.readAll() }.padding(horizontal = 8.dp).testTag("bell-read-all"),
            contentAlignment = Alignment.CenterStart) {
            Text(t(R.string.bell_read_all), color = ink.tint, fontSize = 15.sp, fontWeight = FontWeight.Medium)
        }
        if (all.isEmpty()) Text(t(R.string.bell_none), color = ink.muted, fontSize = 15.sp)
        for ((host, notice) in all.take(300)) NoticeRow(host, notice, hosts.size > 1) {
            if (!notice.read) host.board.noticeBook.read(notice.number, true)
            when {
                notice.terminal > 0 && notice.terminal in host.sessions -> fleet.show(host, notice.terminal)
                notice.workspace.isNotEmpty() -> host.projects.listing.workspaces.firstOrNull { it.id == notice.workspace }
                    ?.let { host.projects.activate(fleet, it) }
            }
            if (notice.link.isNotEmpty() && notice.terminal == 0) try { uri.openUri(notice.link) } catch (_: Exception) {}
        }
    }
}

@Composable
private fun NoticeRow(host: Computer, notice: Notice, named: Boolean, press: () -> Unit) {
    var menu by remember(notice.number) { mutableStateOf(false) }
    val (glyph, tint) = when (notice.kind) {
        "asks" -> G.CircleQuestionMark to ink.warning
        "failed" -> G.CircleExclamationPoint to ink.danger
        // A plan's stop (0.29): the clock, never a failure's mark.
        "limit" -> G.Clock3 to ink.warning
        "checks" -> G.GitBranch to ink.muted
        "tasks" -> G.Clock3 to ink.muted
        // 0.31: a limit that ran out renewed, green; a banked reset about to end, red; both the turning arrow.
        "renewed" -> G.RotateCw to ink.good
        "resets" -> G.RotateCw to ink.danger
        else -> G.CircleCheck to ink.good
    }
    Box {
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(10.dp))
            .combinedClickable(onClick = press, onLongClick = { menu = true }).padding(vertical = 6.dp).testTag("notice-${notice.number}"),
            verticalAlignment = Alignment.Top) {
            // The two kinds of 0.31 say what they are to TalkBack.
            val kindWords = when (notice.kind) { "renewed" -> t(R.string.notice_renewed); "resets" -> t(R.string.notice_resets); else -> null }
            Box(Modifier.padding(top = 2.dp, end = 12.dp).then(if (kindWords != null) Modifier.semantics { contentDescription = kindWords } else Modifier)) {
                Glyph(glyph, tint = tint, size = 17.dp)
            }
            Column(Modifier.weight(1f)) {
                // The kind of the two of 0.31 stands over the Core's words, in its colour, as on the iPhone.
                if (kindWords != null) Text(kindWords, color = tint, fontSize = 12.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                Text(said(notice.title), color = ink.text, fontSize = 15.sp, fontWeight = if (notice.read) FontWeight.Normal else FontWeight.SemiBold,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
                // A pull request's news may be several sentences: each is said on its own.
                if (notice.body.isNotEmpty()) Text(saidSentences(notice.body), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp, maxLines = 3,
                    overflow = TextOverflow.Ellipsis)
                val about = listOfNotNull(host.profile.name.takeIf { named }, notice.about.ifEmpty { null }, ago(notice.at)).joinToString(" · ")
                Text(about, color = ink.quiet, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (!notice.read) Box(Modifier.padding(top = 6.dp, start = 8.dp).size(8.dp).clip(CircleShape).background(ink.tint))
        }
        Menu(menu, { menu = false }) {
            MenuChoice(if (notice.read) R.string.bell_mark_unread else R.string.bell_mark_read, "notice-toggle") {
                menu = false
                host.board.noticeBook.read(notice.number, !notice.read)
            }
        }
    }
}

/** "4 min ago", "2 h ago", "3 d ago" by this phone's clock. */
@Composable
private fun ago(at: Long): String? {
    if (at <= 0) return null
    val seconds = (System.currentTimeMillis() / 1000 - at).coerceAtLeast(0)
    return when {
        seconds < 60 -> t(R.string.ago_now)
        seconds < 3600 -> t(R.string.ago_minutes, seconds / 60)
        seconds < 86_400 -> t(R.string.ago_hours, seconds / 3600)
        else -> t(R.string.ago_days, seconds / 86_400)
    }
}
