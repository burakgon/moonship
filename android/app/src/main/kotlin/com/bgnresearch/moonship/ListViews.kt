package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TimeInput
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDialog
import androidx.compose.material3.TimePickerLayoutType
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.PullRequest
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import java.util.Calendar
import kotlinx.coroutines.delay

/** How a workspace's pull request stands, as its watcher last saw it. */
internal class PullNote(val number: Long, val state: String, val checks: String, val conflict: Boolean, val review: String = "",
    /** What it is called, and its page on GitHub; empty where the computer does not say. */
    val title: String = "", val link: String = "",
    /** Whose it is: the workspace's id or that of one repository of several. */
    val of: String = "") {
    /** As the look at a branch names it. */
    constructor(pull: PullRequest, of: String) : this(pull.number.toLong(), pull.state, pull.checks, conflict = false, of = of)

    /** It cannot go on without somebody: it is open, and its checks fail, it conflicts with its base or changes are asked for. */
    val waits get() = (state == "open" || state == "draft") && (checks == "failing" || conflict || review == "changes")

    /** What fails needs a look first, then what is in conflict with its base, what waits for a person, what is on its way, what is open and what is over. */
    private val need get() = when {
        state == "merged" -> 5
        state == "closed" -> 6
        checks == "failing" -> 0
        conflict -> 1
        checks == "waiting" -> 2
        checks == "running" -> 3
        else -> 4
    }

    companion object {
        /** The one of several that needs a look first; of two alike the one that comes first. */
        fun first(notes: List<PullNote>): PullNote? = notes.minByOrNull { it.need }
    }
}

/** That of a workspace by its id, or of one repository of several by its own. */
internal fun ListBoard.pull(id: String): PullNote? {
    val pull = pulls[id] ?: return null
    val number = (pull.opt("number") as? Number)?.toLong() ?: return null
    return PullNote(number, pull.optString("state").lowercase(), pull.optString("checks"), pull.optBoolean("conflict"), pull.optString("review"),
        pull.text("title", 600), pull.text("url", 2000), id)
}

/** The one a row has a mark for: of several repositories that of the one that needs a look first. */
internal fun ListBoard.pull(row: WorkspaceInfo): PullNote? = PullNote.first(row.ids.mapNotNull(::pull))

/** The one that a row's one way there leads to: of several repositories the chosen one's, or that of the one that needs a look first. */
internal fun Computer.request(row: WorkspaceInfo): PullNote? {
    val several = ships.repositories(row.id)
    fun of(id: String) = board.pull(id) ?: (several?.looks?.get(id)?.pull ?: ships.answers[id]?.pr)?.let { PullNote(it, id) }
    return of(ships.stands(row)) ?: several?.let { PullNote.first(it.all.mapNotNull { one -> of(one.id) }) }
}

/** The colour of how a pull request stands: red where its checks fail or it conflicts with its base, amber while they run, green once they pass. */
@Composable
private fun tint(pull: PullNote) = when {
    pull.state == "merged" -> if (ink.dark) Color(0xFFBE8FFF) else Color(0xFF7A3FD1)
    pull.state == "closed" -> ink.quiet
    pull.conflict || pull.checks == "failing" -> ink.danger
    pull.checks == "running" -> ink.warning
    pull.checks == "passing" -> ink.good
    else -> ink.muted
}

/** The number of a pull request on the line of its folder in the list. It is told by the row, and opened from its menu. */
@Composable
internal fun PullNumber(pull: PullNote) = Text("#${pull.number}", color = tint(pull), style = ListType.line.copy(fontFeatureSettings = "tnum"), maxLines = 1, softWrap = false)

/** A pull request at the end of a repository's line: its number with the mark of how it stands. */
@Composable
internal fun PullMark(pull: PullNote) {
    val tint = tint(pull)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        Glyph(if (pull.state == "merged") G.GitMerge else G.GitPullRequest, tint = tint, size = 13.dp.grown())
        Text(pull.number.toString(), color = tint, style = Type.small.copy(fontWeight = FontWeight.Medium, fontFeatureSettings = "tnum"), maxLines = 1, softWrap = false)
    }
}

/** The same as TalkBack says it in its row. */
@Composable
internal fun PullNote.said(): String = t(R.string.pull_mark, number) + when {
    state == "merged" -> ", " + t(R.string.pull_merged)
    state == "closed" -> ", " + t(R.string.pull_closed)
    conflict -> ", " + t(R.string.pull_conflict)
    checks == "failing" -> ", " + t(R.string.pull_failing)
    checks == "running" -> ", " + t(R.string.pull_running)
    checks == "passing" -> ", " + t(R.string.pull_passing)
    else -> ""
}

/** This phone's clock in ms, going on once a minute while it is seen, and not at all while it is not. */
@Composable
internal fun minutes(): Long {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                now = System.currentTimeMillis()
                delay(60_000 - now % 60_000)
            }
        }
    }
    return now
}

/** When a row comes back, asked at [now] (in seconds): In 1 Hour, In 3 Hours, This Evening while six o'clock is more than half an hour away, Tomorrow and
 * Next Week at nine. */
internal fun snoozeChoices(now: Long): List<Pair<Int, Long>> {
    fun day(hour: Int, next: Calendar.() -> Unit) = Calendar.getInstance().apply {
        timeInMillis = now * 1000
        next()
        set(Calendar.HOUR_OF_DAY, hour); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    }.timeInMillis / 1000
    val evening = day(18) {}
    return buildList {
        add(R.string.snooze_hour to now + 3600)
        add(R.string.snooze_hours to now + 3 * 3600)
        if (evening - now > 30 * 60) add(R.string.snooze_evening to evening)
        add(R.string.snooze_tomorrow to day(9) { add(Calendar.DAY_OF_YEAR, 1) })
        add(R.string.snooze_week to day(9) { do add(Calendar.DAY_OF_YEAR, 1) while (get(Calendar.DAY_OF_WEEK) != Calendar.MONDAY) })
    }
}

/** The next time after [now] (in seconds) at which a clock says [hour] and [minute]: today if that is still to come, else tomorrow. */
internal fun nextAt(now: Long, hour: Int, minute: Int): Long = Calendar.getInstance().apply {
    timeInMillis = now * 1000
    set(Calendar.HOUR_OF_DAY, hour); set(Calendar.MINUTE, minute); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    if (timeInMillis / 1000 <= now + 59) add(Calendar.DAY_OF_YEAR, 1)
}.timeInMillis / 1000

/** The computer is told for how long a row sleeps, and the person said until when: what is left of that at the press, however long the question was open. */
internal fun ListBoard.snoozeUntil(row: ListRow, until: Long, words: String) =
    snooze(row, (until - System.currentTimeMillis() / 1000).coerceAtLeast(1), words)

/** What the list asks that has no place at a row: a time on a clock, a new name, whether a tab is to close, and whether an agent may lose something by its
 * sleep. They are asked over the window, for the row they are about can leave the list meanwhile, and what is typed stays while the device is folded. A page
 * that comes to the front takes the question away. */
@Composable
internal fun ListQuestions(fleet: Fleet) {
    ListFoot.snoozing?.let { ask ->
        val over = { if (ListFoot.snoozing === ask) ListFoot.snoozing = null }
        if (stands(fleet, ask, over)) UntilATime(over) { until, words ->
            over()
            ask.host.board.snoozeUntil(ask.row, until, words)
        }
    }
    ListFoot.closing?.let { ask ->
        val over = { if (ListFoot.closing === ask) ListFoot.closing = null }
        if (stands(fleet, ask, over)) TerminalClosePrompt(fleet, ask.intent, over)
    }
    ListFoot.losing?.let { ask ->
        val over = { if (ListFoot.losing === ask) ListFoot.losing = null }
        if (stands(fleet, ask, over)) LosingQuestion(fleet, ask, over)
    }
    val ask = ListFoot.renaming ?: return
    val done = { if (ListFoot.renaming === ask) ListFoot.renaming = null }
    if (!stands(fleet, ask, done)) return
    if (ask.tab != null) RenameTab(ask.tab, done)
    val workspace = ask.workspace ?: return
    val name = visibleText(workspace.name)
    // Left empty it keeps the name it has.
    NameAlert(t(R.string.home_rename_title), name, name, { given -> if (given.isNotEmpty()) ask.host.projects.rename(fleet, workspace, given) }, done, tag = "rename",
        confirm = t(R.string.session_rename_now), problem = { given -> if (given.toByteArray().size > 512) t(R.string.home_name_long) else null })
}

/** Whether the person is still where [ask] was asked, and its computer still among theirs. Where not, it is [over]. */
@Composable
private fun stands(fleet: Fleet, ask: RowQuestion, over: () -> Unit): Boolean {
    val here = fleet.spot == ask.spot && ask.host in fleet.saved
    LaunchedEffect(ask, here) { if (!here) over() }
    return here
}

/** A time of day on this phone's clock, with the day it falls on under it before the press. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun UntilATime(dismiss: () -> Unit, snooze: (Long, String) -> Unit) {
    val now = minutes() / 1000
    val clock = planClock(now)
    // Its hours as Moonship writes them, 0 to 23, as the time under it says.
    val begin = remember { Calendar.getInstance().apply { timeInMillis = System.currentTimeMillis() + 3_600_000 }.get(Calendar.HOUR_OF_DAY) }
    val state = rememberTimePickerState(begin, 0, is24Hour = true)
    val until = nextAt(now, state.hour, state.minute)
    val words = ResetWords.at(until, now * 1000, clock.zone, clock.locale, ending = false)
    val window = LocalWindowInfo.current.containerSize
    val (wide, high) = with(LocalDensity.current) { window.width.toDp() to window.height.toDp() }
    // A dial where the window has room for the whole question, else its two fields. In a window that lies the dial stands beside the hour.
    val lies = wide > high
    val dial = if (lies) wide >= 560.dp && high >= 380.dp + 24.dp.grown() else high >= 500.dp + 112.dp.grown()
    TimePickerDialog(dismiss, confirmButton = { DialogAnswer(t(R.string.snooze_at), "snooze-at") { snooze(until, words) } },
        title = { NameText(t(R.string.home_snooze_until), Modifier.padding(bottom = 20.dp), style = Type.title) },
        dismissButton = { DialogAnswer(t(R.string.cancel), "snooze-cancel", onClick = dismiss) }, containerColor = ink.layer) {
        UnderClock({
            Box { if (dial) TimePicker(state, layoutType = if (lies) TimePickerLayoutType.Horizontal else TimePickerLayoutType.Vertical) else TimeInput(state) }
        }) { NameText(words, color = ink.muted, align = TextAlign.Center) }
    }
}

/** A clock in a dialog, and [words] in the middle under it. The dialog is as wide as what it holds and its margins, so neither may ask for the whole width:
 * the words take what the clock has, and the question stays as wide as it is whatever they say. */
@Composable
private fun UnderClock(clock: @Composable () -> Unit, words: @Composable () -> Unit) = Layout(contents = listOf(clock, words)) { (clocks, lines), space ->
    val most = (space.maxWidth - 48.dp.roundToPx()).coerceAtLeast(0)
    val face = clocks.first().measure(Constraints(maxWidth = most, maxHeight = space.maxHeight))
    // Two fields alone are narrower than the answers under them in large text.
    val wide = maxOf(face.width, minOf(most, 256.dp.roundToPx()))
    val line = lines.first().measure(Constraints(maxWidth = wide))
    layout(wide, face.height + line.height) {
        face.place((wide - face.width) / 2, 0)
        line.place((wide - line.width) / 2, face.height)
    }
}
