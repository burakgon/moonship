package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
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
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Notice
import kotlinx.coroutines.delay
import java.util.Calendar

/** What a row's menu adds for the list's marks (0.29): Done or Mark as Not Done, Snooze… or Wake Now, Archive (Deletes
 * Nothing) for a workspace of its own, and Mute Notifications. Only on a computer that keeps them. */
internal fun listOffers(host: Computer, row: ListRow?, archivable: Boolean): List<Offer> {
    val board = host.board
    if (row == null || !board.able) return emptyList()
    val mark = board.mark(row)
    val muted = row.word in board.marks?.muted.orEmpty()
    return buildList {
        when (mark?.put) {
            ListMark.Put.Done -> add(Offer(R.string.list_mark_not_done, "row-not-done", G.RotateCcw) { board.notDone(row) })
            ListMark.Put.Snoozed -> add(Offer(R.string.list_wake, "row-wake", G.Bell) { board.wake(row) })
            else -> {
                add(Offer(R.string.list_done, "row-done", G.Check) { board.done(row) })
                add(Offer(R.string.list_snooze, "row-snooze", G.Clock3) { ListFoot.snoozing = host to row })
            }
        }
        if (archivable && row.workspace != null) add(Offer(R.string.list_archive, "row-archive", G.Archive) { board.archive(row.workspace!!) })
        add(Offer(if (muted) R.string.list_unmute else R.string.list_mute, "row-mute", if (muted) G.Bell else G.BellOff) { board.mute(row, !muted) })
    }
}

/** "Done · 3" or "Snoozed · 2" at a project's foot: a press opens it. */
@Composable
internal fun AwayLine(host: Computer, row: AwayRow, size: ListSize) {
    val key = row.kind + "/" + row.root
    Row(Modifier.padding(horizontal = 8.dp).fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(size.radius))
        .clickable(role = Role.Button) { host.board.open[key] = !row.open }.padding(start = 12.dp + size.step, end = 12.dp)
        .testTag("away-${row.kind}"), verticalAlignment = Alignment.CenterVertically) {
        Glyph(if (row.kind == "done") G.Check else G.Clock3, tint = ink.quiet, size = 15.dp)
        Spacer(Modifier.width(10.dp))
        Text(t(if (row.kind == "done") R.string.list_done_line else R.string.list_snoozed_line, row.count), Modifier.weight(1f),
            color = ink.muted, fontSize = 14.sp, maxLines = 1)
        Glyph(if (row.open) G.ChevronDown else G.ChevronRight, tint = ink.quiet, size = 13.dp)
    }
}

/** The mark of a workspace's pull request at its row's end: × #128 when checks fail, a dot while they run, a tick when they
 * pass, a warning when it conflicts with its base; merged and closed in their own words. */
@Composable
internal fun PullMark(host: Computer, workspace: String, open: () -> Unit = {}) {
    val pull = host.board.pulls[workspace] ?: return
    val number = (pull.opt("number") as? Number)?.toLong() ?: return
    val state = pull.optString("state").lowercase()
    val checks = pull.optString("checks")
    val conflict = pull.optBoolean("conflict")
    val (glyph, tint) = when {
        state == "merged" -> G.GitBranch to ink.quiet
        state == "closed" -> G.X to ink.quiet
        conflict -> G.TriangleExclamationPoint to ink.warning
        checks == "failing" -> G.X to ink.danger
        checks == "running" -> G.Circle to ink.warning
        checks == "passing" -> G.Check to ink.good
        else -> null to ink.quiet
    }
    val words = t(R.string.pull_mark, number) + when {
        state == "merged" -> ", " + t(R.string.pull_merged)
        state == "closed" -> ", " + t(R.string.pull_closed)
        conflict -> ", " + t(R.string.pull_conflict)
        checks == "failing" -> ", " + t(R.string.pull_failing)
        checks == "running" -> ", " + t(R.string.pull_running)
        checks == "passing" -> ", " + t(R.string.pull_passing)
        else -> ""
    }
    Row(Modifier.padding(start = 2.dp).heightIn(min = 40.dp).clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClick = open)
        .padding(horizontal = 4.dp).semantics(mergeDescendants = true) { contentDescription = words }.testTag("pull-mark-$workspace"),
        verticalAlignment = Alignment.CenterVertically) {
        if (glyph != null) Glyph(glyph, tint = tint, size = 12.dp)
        Text("#$number", Modifier.padding(start = 2.dp), color = if (checks == "failing" && !conflict) ink.danger else ink.quiet, fontSize = 12.5.sp,
            maxLines = 1)
    }
}

/** The funnel at the list's head: All, Needs You, Working, Mine Today; Hide Done; the archived workspaces. Its name stands
 * beside it while one holds. */
@Composable
internal fun ListFilter(fleet: Fleet, words: Boolean = false) {
    val prefs = prefs
    var open by remember { mutableStateOf(false) }
    var archived by remember { mutableStateOf(false) }
    val able = fleet.saved.any { it.board.able }
    if (!able) return
    val name = when (prefs.listFilter) {
        "needs" -> t(R.string.list_filter_needs)
        "working" -> t(R.string.list_filter_working)
        "today" -> t(R.string.list_filter_today)
        else -> null
    }
    val label = t(R.string.list_filter)
    Box {
        Row(Modifier.heightIn(min = 44.dp).clip(CircleShape).clickable(role = Role.Button) { open = true }
            .semantics { contentDescription = label + (name?.let { ", $it" } ?: "") }.padding(horizontal = 10.dp).testTag("list-filter"),
            verticalAlignment = Alignment.CenterVertically) {
            val on = name != null || prefs.hideDone || prefs.hideEmpty
            Glyph(G.ListFilter, tint = if (on) ink.tint else ink.muted, size = 19.dp)
            // In the list's head (0.31) the button says what it is: "Filter", or the filter that holds.
            if (name != null || words) Text(name ?: label, Modifier.padding(start = 6.dp), color = if (on) ink.tint else ink.text, fontSize = 15.sp, maxLines = 1)
        }
        Menu(open, { open = false }) {
            for ((value, words) in listOf("all" to R.string.list_filter_all, "needs" to R.string.list_filter_needs,
                "working" to R.string.list_filter_working, "today" to R.string.list_filter_today)) {
                Choice(if (prefs.listFilter == value) G.Check else G.Circle, words, "filter-$value") { open = false; prefs.listFilter(value) }
            }
            HorizontalDivider(color = ink.hairline)
            Choice(if (prefs.hideDone) G.Check else G.Circle, R.string.list_hide_done, "filter-hide-done") { open = false; prefs.hideDone(!prefs.hideDone) }
            Choice(if (prefs.hideEmpty) G.Check else G.Circle, R.string.list_hide_empty, "filter-hide-empty") { open = false; prefs.hideEmpty(!prefs.hideEmpty) }
            Choice(G.Archive, R.string.list_archived_title, "filter-archived") { open = false; archived = true }
        }
    }
    if (archived) ArchivedSheet(fleet) { archived = false }
}

/** The workspaces archived on each computer, each with Restore. */
@Composable
private fun ArchivedSheet(fleet: Fleet, dismiss: () -> Unit) {
    Sheet(t(R.string.list_archived_title), dismiss) {
        var any = false
        for (host in fleet.saved.filter { it.board.able }) {
            val archived = host.board.marks?.marks.orEmpty().filter { (_, mark) -> mark.put == ListMark.Put.Archived }.keys.mapNotNull { it.workspace }
            if (archived.isEmpty()) continue
            any = true
            Text(host.profile.name, color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            for (id in archived) {
                val ws = host.projects.listing.workspaces.firstOrNull { it.id == id }
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(visibleText(ws?.name ?: id.take(8)), color = ink.text, fontSize = 15.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (ws != null) Text(visibleText(ws.project), color = ink.muted, fontSize = 13.sp, maxLines = 1)
                    }
                    Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) {
                        host.board.restore(ListRow(workspace = id))
                    }.padding(horizontal = 12.dp).testTag("restore-$id"), contentAlignment = Alignment.Center) {
                        Text(t(R.string.list_restore), color = ink.tint, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                    }
                }
            }
        }
        if (!any) Text(t(R.string.list_archived_none), color = ink.muted, fontSize = 15.sp)
    }
}

/** The bell at the list's head with how many are unread on every computer; a press opens the list. */
@Composable
internal fun Bell(fleet: Fleet) {
    val able = fleet.saved.filter { it.board.able }
    if (able.isEmpty()) return
    val unread = able.sumOf { it.board.unread }
    var open by remember { mutableStateOf(false) }
    val label = t(R.string.bell) + if (unread > 0) ", " + t(R.string.bell_unread, unread) else ""
    Box(Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button) { open = true }
        .semantics { contentDescription = label }.testTag("bell"), contentAlignment = Alignment.Center) {
        Glyph(G.Bell, tint = ink.muted, size = 19.dp)
        if (unread > 0) Box(Modifier.align(Alignment.TopEnd).offset((-6).dp, 6.dp).heightIn(min = 16.dp).clip(CircleShape)
            .background(ink.danger).padding(horizontal = 4.dp), contentAlignment = Alignment.Center) {
            Text(if (unread > 99) "99+" else unread.toString(), color = androidx.compose.ui.graphics.Color.White, fontSize = 10.sp,
                fontWeight = FontWeight.SemiBold, lineHeight = 12.sp)
        }
    }
    if (open) BellSheet(fleet) { open = false }
}

/** Every computer's notifications, newest first: a press goes where it happened and reads it; a long press marks it unread or
 * read; Mark All Read reads them all. */
@Composable
private fun BellSheet(fleet: Fleet, dismiss: () -> Unit) {
    Sheet(t(R.string.bell_title), dismiss) { InboxList(fleet, dismiss) }
}

/** The notifications of every computer, newest first, with Mark All Read: the bell's sheet and the Inbox tab (0.31). */
@Composable
internal fun InboxList(fleet: Fleet, dismiss: () -> Unit) {
    val hosts = fleet.saved.filter { it.board.able }
    LaunchedEffect(hosts.map { it.board.marks?.notices }) { for (host in hosts) host.board.readNotices() }
    val uri = LocalUriHandler.current
    Column {
        val all = hosts.flatMap { host -> host.board.notices?.list.orEmpty().map { host to it } }.sortedByDescending { it.second.at }
        if (all.any { !it.second.read }) Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
            .clickable(role = Role.Button) { for (host in hosts) host.board.readAll() }.padding(horizontal = 8.dp).testTag("bell-read-all"),
            contentAlignment = Alignment.CenterStart) {
            Text(t(R.string.bell_read_all), color = ink.tint, fontSize = 15.sp, fontWeight = FontWeight.Medium)
        }
        if (all.isEmpty()) Text(t(R.string.bell_none), color = ink.muted, fontSize = 15.sp)
        for ((host, notice) in all.take(300)) NoticeRow(host, notice, hosts.size > 1) {
            dismiss()
            if (!notice.read) host.board.read(notice.number, true)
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
                host.board.read(notice.number, !notice.read)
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

/** When a row comes back: In 1 Hour, In 3 Hours, This Evening (before six in the evening), Tomorrow, Next Week. */
internal fun snoozeChoices(now: Long): List<Pair<Int, Long>> {
    val at = Calendar.getInstance().apply { timeInMillis = now * 1000 }
    fun day(plus: Int, hour: Int) = Calendar.getInstance().apply {
        timeInMillis = now * 1000
        add(Calendar.DAY_OF_YEAR, plus)
        set(Calendar.HOUR_OF_DAY, hour); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    }.timeInMillis / 1000
    val monday = Calendar.getInstance().apply {
        timeInMillis = now * 1000
        do add(Calendar.DAY_OF_YEAR, 1) while (get(Calendar.DAY_OF_WEEK) != Calendar.MONDAY)
        set(Calendar.HOUR_OF_DAY, 9); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    }.timeInMillis / 1000
    return buildList {
        add(R.string.snooze_hour to now + 3600)
        add(R.string.snooze_hours to now + 3 * 3600)
        if (at.get(Calendar.HOUR_OF_DAY) < 17) add(R.string.snooze_evening to day(0, 18))
        add(R.string.snooze_tomorrow to day(1, 9))
        add(R.string.snooze_week to monday)
    }
}

/** The times a row can sleep until, each with when that is. */
@Composable
internal fun SnoozeSheet() {
    val (host, row) = ListFoot.snoozing ?: return
    val now = System.currentTimeMillis() / 1000
    val clock = planClock(now)
    Sheet(t(R.string.snooze_title), { ListFoot.snoozing = null }) {
        for ((words, until) in snoozeChoices(now)) {
            val time = ResetWords.at(until, now * 1000, clock.zone, clock.locale, ending = false)
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) {
                ListFoot.snoozing = null
                host.board.snooze(row, until - now, time)
            }.padding(horizontal = 4.dp).testTag("snooze-$words"), verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.Clock3, tint = ink.muted, size = 17.dp)
                Spacer(Modifier.width(12.dp))
                Text(t(words), Modifier.weight(1f), color = ink.text, fontSize = 16.sp)
                Text(time, color = ink.muted, fontSize = 14.sp)
            }
        }
        var picking by remember { mutableStateOf(false) }
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { picking = true }
            .padding(horizontal = 4.dp).testTag("snooze-until"), verticalAlignment = Alignment.CenterVertically) {
            Glyph(G.Clock3, tint = ink.muted, size = 17.dp)
            Spacer(Modifier.width(12.dp))
            Text(t(R.string.snooze_until), Modifier.weight(1f), color = ink.text, fontSize = 16.sp)
        }
        Text(t(R.string.snooze_line), color = ink.quiet, fontSize = 13.5.sp, lineHeight = 18.sp)
        if (picking) UntilATime(now, { picking = false }) { until ->
            picking = false
            ListFoot.snoozing = null
            host.board.snooze(row, until - now, ResetWords.at(until, now * 1000, clock.zone, clock.locale, ending = false))
        }
    }
}

/** A time of day on this phone's clock: today if it is still to come, else tomorrow; when that is stands under it before the
 * press. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun UntilATime(now: Long, dismiss: () -> Unit, snooze: (Long) -> Unit) {
    val clock = planClock(now)
    val later = Calendar.getInstance().apply { timeInMillis = (now + 3600) * 1000 }
    // Its hours as Moonship writes them, 0 to 23, as the time under it says.
    val state = androidx.compose.material3.rememberTimePickerState(later.get(Calendar.HOUR_OF_DAY), 0, is24Hour = true)
    val until = Calendar.getInstance().apply {
        timeInMillis = now * 1000
        set(Calendar.HOUR_OF_DAY, state.hour); set(Calendar.MINUTE, state.minute); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
        if (timeInMillis / 1000 <= now + 59) add(Calendar.DAY_OF_YEAR, 1)
    }.timeInMillis / 1000
    androidx.compose.material3.AlertDialog(onDismissRequest = dismiss, title = { Text(t(R.string.snooze_title)) },
        text = {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                androidx.compose.material3.TimePicker(state)
                Text(ResetWords.at(until, now * 1000, clock.zone, clock.locale, ending = false), color = ink.muted, fontSize = 15.sp)
            }
        },
        confirmButton = { androidx.compose.material3.TextButton({ snooze(until) }, Modifier.testTag("snooze-at")) { Text(t(R.string.snooze_at)) } },
        dismissButton = { androidx.compose.material3.TextButton(dismiss) { Text(t(R.string.cancel)) } })
}

/** A struck bell after a row's name where its notifications are muted. */
@Composable
internal fun MutedMark(host: Computer, row: ListRow?) {
    if (row == null || !host.board.able) return
    val muted = host.board.marks?.muted.orEmpty()
    if (row.word !in muted) return
    val words = t(R.string.list_muted_mark)
    Box(Modifier.padding(start = 6.dp).semantics { contentDescription = words }) { Glyph(G.BellOff, tint = ink.quiet, size = 13.dp) }
}

/** What was just done to the list, at its foot, with Undo; it goes after eight seconds. */
@Composable
internal fun ListFootLine() {
    val note = ListFoot.note ?: return
    LaunchedEffect(note) {
        delay(8_000)
        if (ListFoot.note === note) ListFoot.note = null
    }
    Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.card)
        .padding(start = 16.dp, end = 4.dp).heightIn(min = 48.dp).testTag("list-foot"), verticalAlignment = Alignment.CenterVertically) {
        Text(said(note.words), Modifier.weight(1f), color = ink.text, fontSize = 14.5.sp, lineHeight = 19.sp, maxLines = 3)
        note.undo?.let { undo ->
            Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { ListFoot.note = null; undo() }
                .padding(horizontal = 12.dp).testTag("list-undo"), contentAlignment = Alignment.Center) {
                Text(t(R.string.undo), color = ink.tint, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** Swipes on a row of the list: toward the end, Done; toward the start, Snooze. A swipe never deletes. */
internal class ListSwipe(val done: () -> Unit, val snooze: () -> Unit)

internal fun Computer.swipe(row: ListRow?): ListSwipe? {
    if (row == null || !board.able || board.mark(row) != null) return null
    return ListSwipe({ board.done(row) }, { ListFoot.snoozing = this to row })
}
