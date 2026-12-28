package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown

/** The place of what tells that a conversation was put away, among the lines of its chat. */
internal const val PUT_AWAY = "put away"

/** What the conversation in [terminal] was put away with comes back: itself, or all of the work it is in. */
private fun Computer.comesBack(terminal: Int) {
    val work = projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && terminal in it.terminals }
    listOfNotNull(ListRow(terminal = terminal), work?.let { ListRow(workspace = it.id) }).firstOrNull { board.mark(it) != null }?.let { board.restore(it) }
}

/** The same of a chat's tab as its row in the list has it: first of all, for a while out of the way, done. */
internal fun MenuRows.putRows(host: Computer, terminal: Int, clock: PlanClock) {
    if (!host.board.able) return
    val put = host.putOf(terminal, System.currentTimeMillis() / 1000)
    val row = host.rowOf(terminal)
    group {
        val pinned = terminal in host.sidebar.pins
        item(t(if (pinned) R.string.home_unpin else R.string.pin), if (pinned) G.PinOff else G.Pin, "tab-pin") { if (terminal in host.sessions) host.perform(Request.pin(terminal, !pinned)) }
        if (put != null) item(t(R.string.put_back), G.RotateCcw, "tab-back") { host.comesBack(terminal) }
        else {
            more(t(R.string.home_snooze), G.Clock3, "tab-snooze") {
                group(t(R.string.home_snooze_until)) {
                    val now = System.currentTimeMillis()
                    for ((words, until) in snoozeChoices(now / 1000)) {
                        val at = ResetWords.at(until, now, clock.zone, clock.locale, ending = false)
                        item(t(words), note = at, tag = "tab-snooze-$words") { host.board.snoozeUntil(row, until, at) }
                    }
                }
            }
            item(t(R.string.list_mark_done), G.CircleCheck, "tab-done") { host.board.done(row) }
        }
    }
}

/** At the end of a conversation that was put away: until when, or that it is done, with the way back. */
@Composable
internal fun PutAwayLine(host: Computer, terminal: Int) {
    val mark = host.putOf(terminal, System.currentTimeMillis() / 1000) ?: return
    val clock = planClock(mark.until)
    val words = when (mark.put) {
        ListMark.Put.Snoozed -> t(R.string.put_snoozed, ResetWords.at(mark.until, System.currentTimeMillis(), clock.zone, clock.locale, ending = false))
        ListMark.Put.Done -> t(R.string.put_done)
        ListMark.Put.Archived -> t(R.string.put_archived)
    }
    WordsAndEnd(Type.row, Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("chat-put-away"), end = { WaitAction(t(R.string.put_back), "chat-put-back") { host.comesBack(terminal) } }) {
        Row(horizontalArrangement = Arrangement.spacedBy(Work.gap)) {
            AtFirstLine(Type.row, width = Work.sign) { Glyph(if (mark.put == ListMark.Put.Snoozed) G.Clock3 else if (mark.put == ListMark.Put.Done) G.CircleCheck else G.Archive, tint = ink.muted, size = Work.mark.grown()) }
            Text(words, color = ink.muted, style = Type.row)
        }
    }
}
