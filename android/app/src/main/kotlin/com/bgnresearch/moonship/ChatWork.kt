package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Placeable
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.stopper
import com.bgnresearch.moonship.bridge.Printed
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.More
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.delay

/** The lines of a conversation that say what was done in it: how a turn ended, what an agent did and thought, what a person allowed. All of them are of
 * one height, their signs under each other and their words too, and what belongs to one of them stands under its words. */
internal object Work {
    /** The room of a sign, and the sign in it. */
    val sign = 18.dp
    val mark = 16.dp
    /** From a sign to the words beside it. */
    val gap = 10.dp
    /** Over and under the first of its words. */
    val over = 10.dp
    /** Where the words begin. */
    val words: Dp @Composable get() = sign.grown() + gap
    val name = Type.row.copy(fontWeight = FontWeight.Medium)
    /** Counts and times: each figure is as wide as any other. */
    val count = Type.small.merge(FIGURES)
}

/** What is pressed is seen [out] beyond its words on both sides, and these stay in line with what stands over and under them. */
internal fun Modifier.hangs(out: Dp): Modifier = layout { measurable, constraints ->
    val more = out.roundToPx()
    val placed = measurable.measure(constraints.offset(horizontal = more * 2))
    layout((placed.width - more * 2).coerceAtLeast(0), placed.height) { placed.placeRelative(-more, 0) }
}

/** One of these lines: its [sign], and then its words. [over]: what stands free over and under the first of them. */
@Composable
internal fun WorkRow(modifier: Modifier, sign: (@Composable () -> Unit)?, press: (() -> Unit)? = null, state: String? = null, over: Dp = Work.over, held: More? = null,
    words: @Composable RowScope.() -> Unit) =
    Row(modifier.hangs(SEEN).clip(RoundedCornerShape(10.dp))
        .then(if (press == null && held == null) Modifier.semantics(mergeDescendants = true) {}
            else Modifier.combinedClickable(role = if (press == null) null else Role.Button, onLongClickLabel = held?.name, onLongClick = held?.open, onClick = press ?: {}))
        .semantics { if (state != null) stateDescription = state }.padding(horizontal = SEEN, vertical = over), horizontalArrangement = Arrangement.spacedBy(Work.gap)) {
        if (sign != null) AtFirstLine(Type.row, width = Work.sign, content = sign)
        words()
    }

/** How far a pressed line is seen beyond its words. */
private val SEEN = 8.dp

@Composable
internal fun folded(open: Boolean): String = t(if (open) R.string.chat_opened else R.string.chat_folded)

/** How the words of such a line lie. */
internal enum class WorkFit {
    /** All in one line. */
    Beside,
    /** What was acted on has a line of its own, under the name. */
    Under,
    /** So has the end, under both. */
    Apart,
}

/** The name of what was done is never cut, nor is what came of it, the [end]: the lines it changed, its time, whose answer it was. What it acted on stands
 * between them where all of it has room there, or at least as much of it as [least], and else under the name. With very large words the end has no room
 * beside the name either: [word] is the longest word of that. All in pixels, 0 for a piece that is not there. */
internal fun workFit(name: Int, word: Int, what: Int, end: Int, gap: Int, room: Int, least: Int): WorkFit {
    val left = room - if (end > 0) end + gap else 0
    return when {
        word > left -> WorkFit.Apart
        what == 0 || name + gap + minOf(what, least) <= left -> WorkFit.Beside
        else -> WorkFit.Under
    }
}

/** The [name] of what was done, [what] it acted on and what came of it, the [end], laid as [workFit] says. A [path] is one line and keeps its own end, the
 * file's name; what a sub-agent was given is no code but words ([told]). While it [runs], what it acted on is whole beside the name or on two lines under
 * it, and does not move as its time grows: there is room for the widest from the start. [near]: the end comes right after the rest, as in a sentence. The name
 * is of two lines at most, or [whole]. */
@Composable
internal fun WorkWords(name: String, what: String, modifier: Modifier = Modifier, tint: Color = ink.text, path: Boolean = false, told: Boolean = false, runs: Boolean = false,
    near: Boolean = false, tag: String = "", whole: Boolean = false, end: @Composable () -> Unit) {
    val style = if (told) Type.row else Type.code
    val widest = if (runs) rememberTextMeasurer().measure(duration(3_599_000), Work.count).size.width else 0
    Layout(listOf(
        { LitText(name, Modifier, tint, Work.name, if (whole) Int.MAX_VALUE else 2, TextOverflow.Ellipsis) },
        { if (what.isNotEmpty()) LitText(what, Modifier.tagged(tag), ink.muted, style, if (runs && !path) 2 else 1, if (path) TextOverflow.StartEllipsis else TextOverflow.Ellipsis) },
        end,
    ), modifier) { (names, whats, ends), constraints ->
        val gap = Measure.gap.roundToPx()
        val room = constraints.maxWidth
        val named = names.first()
        val acted = whats.firstOrNull()
        val last = ends.firstOrNull()?.measure(Constraints(maxWidth = room))
        val far = last?.width ?: 0
        // What has lines of its own while it runs has them under the name.
        val wide = if (acted == null) 0 else if (runs && '\n' in what) room else acted.maxIntrinsicWidth(Constraints.Infinity)
        val fit = workFit(named.maxIntrinsicWidth(Constraints.Infinity), named.minIntrinsicWidth(Constraints.Infinity), wide, maxOf(far, widest), gap, room,
            // Some eighteen signs of it say something.
            least = if (runs) Int.MAX_VALUE else (style.fontSize.toPx() * 11).toInt())
        val left = if (last == null || fit == WorkFit.Apart) room else (room - far - gap).coerceAtLeast(0)
        val title = named.measure(Constraints(maxWidth = left))
        val said = acted?.measure(Constraints(maxWidth = if (fit == WorkFit.Beside) (left - title.width - gap).coerceAtLeast(0) else room))
        // Beside each other they stand on one line, whatever their sizes; and a line with something in it is no higher than one without.
        val line = title.base()
        val after = title.width + gap
        val under = title.height + if (fit == WorkFit.Beside || said == null) 0 else said.height
        layout(room, under + if (fit == WorkFit.Apart && last != null) last.height else 0) {
            title.placeRelative(0, 0)
            if (said != null) if (fit == WorkFit.Beside) said.placeRelative(after, line - said.base()) else said.placeRelative(0, title.height)
            if (last != null) if (fit == WorkFit.Apart) last.placeRelative(0, under) else
                last.placeRelative(if (!near) room - far else if (said != null && fit == WorkFit.Beside) after + said.width + gap else after, line - last.base())
        }
    }
}

/** Words of a line, in which lights up what is looked for. */
@Composable
private fun LitText(words: String, modifier: Modifier, tint: Color, style: TextStyle, maxLines: Int, overflow: TextOverflow) =
    if (LocalSought.current.isEmpty()) Text(words, modifier, color = tint, style = style, maxLines = maxLines, overflow = overflow)
    else Text(lit(words), modifier, color = tint, style = style, maxLines = maxLines, overflow = overflow)

/** Where the words of its first line stand. */
private fun Placeable.base() = this[FirstBaseline].let { if (it == AlignmentLine.Unspecified) height else it }

/** What a sub-agent does stands under the words of its line, with a thin line beside it where the signs of that are. */
@Composable
internal fun Modifier.within(depth: Int): Modifier {
    if (depth <= 0) return this
    val tint = Plane.line
    val step = Work.words
    val sign = Work.sign.grown()
    val deep = depth.coerceAtMost(3)
    return drawBehind {
        for (level in 0 until deep) {
            val x = (step * level + sign / 2).toPx()
            drawLine(tint, Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
        }
    }.padding(start = step * deep)
}

/** What a line opens to, or shows as it comes, on a plane under its words. [wide]: lines of a file or of an output need all the width there is, and begin where the signs do. */
@Composable
internal fun WorkBox(modifier: Modifier = Modifier, wide: Boolean = false, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.padding(start = if (wide) 0.dp else Work.words, top = 4.dp, bottom = 10.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Plane.raised), content = content)

/** What stands under a line of work, in words: what is missing of it, or whose answer was first. */
@Composable
internal fun WorkNote(words: String, tint: Color, modifier: Modifier = Modifier) =
    Text(words, Modifier.padding(start = Work.words, bottom = 10.dp).then(modifier), color = tint, style = Type.second)

/** A word that is pressed in a conversation, as high as a finger. It is seen a little beyond itself and still begins and ends where the words around it do. [arrow]: it leads to
 * a page of its own. */
@Composable
internal fun WordButton(words: String, tag: String, modifier: Modifier = Modifier, enabled: Boolean = true, arrow: Boolean = false, press: () -> Unit) =
    Row(modifier.hangs(10.dp).heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(enabled, role = Role.Button, onClick = press).testTag(tag)
        .padding(horizontal = 10.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
        val tint = if (enabled) Brand.word else ink.quiet
        Text(words, Modifier.weight(1f, fill = false), color = tint, style = Type.second.copy(fontWeight = FontWeight.SemiBold))
        if (arrow) Glyph(G.ChevronRight, tint = tint, size = 14.dp.grown())
    }

/** What stands for work that is folded away: in as many lines as its [words] need at their size, and with its arrow. A turn's words begin where an answer's do
 * and have the arrow after them; [among] its steps the arrow stands where their signs do, and the words under theirs. What [waits] for its plan says so with
 * the clock, in the waiting ink: never a failure's sign. How many of its steps [failed] at last stands at its end, in red. Without a [press] there is nothing to
 * open: it has no arrow and is no button. */
@Composable
internal fun FoldLine(words: String, open: Boolean, modifier: Modifier, among: Boolean = false, waits: Boolean = false, tint: Color = if (waits) ink.warning else ink.muted,
    failed: Int = 0, press: (() -> Unit)?) {
    val lost = if (failed > 0) t(R.string.ran_end_failed_some, failed) else ""
    val red = ink.danger
    val arrow = @Composable { Glyph(G.ChevronRight, Modifier.rotate(if (open) 90f else 0f), tint = tint, size = 14.dp.grown()) }
    val sign = @Composable { StatusGlyph(Status.Limit, size = Work.mark.grown(), silent = true) }
    WorkRow(modifier, if (among) arrow else if (waits) sign else null, press, if (press != null) folded(open) else null) {
        Row(Modifier.weight(1f, fill = false), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            // While it counts its digits do not move it.
            Text(buildAnnotatedString {
                append(words)
                if (failed > 0) withStyle(SpanStyle(red)) { append(" · $lost") }
            }, Modifier.weight(1f, fill = false), color = tint, style = Type.row.copy(fontFeatureSettings = "tnum"))
            if (!among && press != null) AtFirstLine(Type.row, width = 14.dp, content = arrow)
        }
    }
}

/** "Worked for 1 m 12 s · 5 steps ›": how a finished turn ended and how much of it is folded there, or stands open under it. */
@Composable
internal fun TurnRow(room: ChatRoom, row: ChatRow.Fold) {
    val ended = Ended.of(row.last)
    val ms = row.ms
    val stopper = row.last.stopper.takeIf { ended == Ended.Stopped }
    val how = when {
        row.goes -> t(R.string.chat_working_for, duration((clockOf(room) - row.turn.json.optLong("began")).coerceAtLeast(1_000)))
        stopper != null -> stoppedBy(stopper, if (ms < 1_000) "" else duration(ms))
        ms < 1_000 -> t(ended.plainly)
        else -> t(ended.after, duration(ms))
    }
    Column {
        FoldLine(if (row.steps > 0) how + " · " + pluralStringResource(R.plurals.chat_steps, row.steps, row.steps) else how, row.open,
            Modifier.testTag("fold-${row.turn.id}"), waits = !row.goes && ended == Ended.Plan, failed = row.failed, press = {
                room.stand.presses(row.key, !row.open)
                room.turns.press(row.all, !row.open)
            }.takeIf { row.opens })
        if (row.pictures.isNotEmpty()) ChatStrip(room, row.pictures, Modifier.padding(top = 4.dp, bottom = 6.dp)) {
            room.stand.presses(row.key, true)
            room.turns.open(row.turn.id) { room.opened[row.turn.id] = true }
        }
    }
}

/** "Continued for 2 m · 14 steps": what the agent did after a message that was sent into its work, folded there by itself. */
@Composable
internal fun FollowedRow(room: ChatRoom, row: ChatRow.Followed) {
    val how = if (row.went.ms < 1_000) t(R.string.chat_continued_plain) else t(R.string.chat_continued, duration(row.went.ms))
    FoldLine(if (row.went.steps > 0) how + " · " + pluralStringResource(R.plurals.chat_steps, row.went.steps, row.went.steps) else how, row.open, Modifier.testTag("went-${row.message.id}"), failed = row.went.failed) {
        room.stand.presses(row.key, !row.open)
        room.turns.part(row.message.id, row.turns, !row.open)
    }
}

/** "Working for 12 s": over what a turn did so far, where it says for how long it worked once it is over; "Waiting for you" while it asks something, for then nothing else
 * goes on. There is nothing to fold yet. */
@Composable
internal fun WorkingRow(room: ChatRoom, row: ChatRow.Working) {
    val modifier = Modifier.testTag("working-${row.turn.id}")
    if (row.asks) FoldLine(t(R.string.kit_waiting), false, modifier, tint = ink.warning, press = null)
    else FoldLine(t(R.string.chat_working_for, duration((clockOf(room) - row.turn.json.optLong("began")).coerceAtLeast(1_000))), false, modifier, press = null)
}

/** Under the line of a turn that was opened and is not all here: "Opening 243 steps", or that they did not come, which a press asks for again. */
@Composable
internal fun RestRow(room: ChatRoom, row: ChatRow.Rest) {
    if (row.failed) WorkRow(Modifier.testTag("rest-again-${row.turn.id}"), null, { room.turns.again(row.turn.id) }, over = 14.dp) {
        Text(t(R.string.card_not_fetched), color = ink.warning, style = Type.row)
    } else WaitRow(if (row.steps > 0) pluralStringResource(R.plurals.chat_opening_steps, row.steps, row.steps) else t(R.string.chat_opening), Modifier.testTag("rest-${row.turn.id}"))
}

/** "› Read 3 files, ran 2 commands · 1 failed": the steps of a running turn that ended before its last three, or a run of those that went well. */
@Composable
internal fun RunRow(room: ChatRoom, row: ChatRow.Run) {
    val sums = remember(row) { sums(row.items) }
    val failed = remember(row) { failedAtLast(row.items) }
    val parts = sums.map { (kind, count) -> pluralStringResource(RUNS[kind] ?: R.plurals.run_tools, count, count) }
    val locale = LocalConfiguration.current.locales[0]
    val pictures = remember(row) { row.items.flatMap(ChatPicture::of) }
    val (words, lost) = calm(parts.joinToString(", ").replaceFirstChar { it.titlecase(locale) } to failed)
    Column {
        FoldLine(words, row.open, Modifier.testTag("run-${row.id}"), among = true, failed = lost) {
            room.opens("run" + row.id, !row.open, row.key)
        }
        if (pictures.isNotEmpty() && !row.open) ChatStrip(room, pictures, Modifier.padding(start = Work.words, top = 4.dp, bottom = 6.dp)) { room.opens("run" + row.id, true, row.key) }
    }
}

/** What a line [now] says, but no quicker than it can be read: steps that end one after the other would have its words flicker. */
@Composable
private fun <T> calm(now: T): T {
    var shown by remember { mutableStateOf(now) }
    val since = remember { longArrayOf(SystemClock.uptimeMillis()) }
    LaunchedEffect(now) {
        if (now == shown) return@LaunchedEffect
        delay(since[0] + CALM - SystemClock.uptimeMillis())
        shown = now
        since[0] = SystemClock.uptimeMillis()
    }
    return shown
}

private const val CALM = 1_500L

/** What the steps of a run did, by their verb; any other is another step. */
private val RUNS = mapOf("read" to R.plurals.chat_run_read, "search" to R.plurals.chat_run_search, "edit" to R.plurals.chat_run_edit, "run" to R.plurals.chat_run_run,
    "fetch" to R.plurals.chat_run_fetch, "agent" to R.plurals.run_agents, "thought" to R.plurals.chat_run_thought)

/** A step's title in the phone's language: by its verb and state where the table knows them, else as it came. */
@Composable
internal fun stepTitle(item: ChatItem): String = saidStep(item.title, item.json.optString("verb"), item.state)

/** "1 m 12 s", "48 s", "2 h 5 m". */
@Composable
internal fun duration(ms: Long): String {
    val seconds = (ms / 1000).coerceAtLeast(0)
    return when {
        seconds < 60 -> t(R.string.chat_seconds, seconds.toInt())
        seconds < 3600 -> t(R.string.chat_minutes, (seconds / 60).toInt(), (seconds % 60).toInt())
        else -> t(R.string.chat_hours, (seconds / 3600).toInt(), (seconds % 3600 / 60).toInt())
    }
}

/** The sign of what a step does; none for a command, which has the prompt's. */
private fun stepIcon(verb: String) = when (verb) {
    "read" -> G.FileText
    "search" -> G.Search
    "edit" -> G.Pencil
    "fetch" -> G.Globe
    "agent" -> G.Bot
    "ask" -> G.CircleQuestionMark
    "run" -> null
    else -> G.WandSparkles
}

@Composable
private fun StepSign(room: ChatRoom, item: ChatItem) {
    val tint = if (item.state == "failed" && !item.json.has("mended")) ink.danger else ink.muted
    val icon = stepIcon(item.json.optString("verb"))
    val size = Work.mark.grown()
    when {
        item.state == "doing" -> TurningRing(size = size, still = prefs.reduceMotion || !room.knows)
        icon == null -> Sign(S.Prompt, tint = tint, size = size)
        else -> Glyph(icon, tint = tint, size = size)
    }
}

/** What came of a step: the lines it changed, how much it found, its time, or how it failed. While it runs, for how long. */
@Composable
private fun StepEnd(room: ChatRoom, item: ChatItem) {
    // Several edits of one file stand as one: what all of them come to.
    val again = item.json.optJSONObject("again")?.takeIf { room.opened[item.id] != true && it.optInt("times") > 1 }
    val add = (again ?: item.json).optInt("add", 0)
    val del = (again ?: item.json).optInt("del", 0)
    if (add > 0 || del > 0) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (again != null) Count(t(R.string.step_times, again.optInt("times")), ink.muted)
        if (add > 0) Count("+$add", ink.good)
        if (del > 0) Count("−$del", ink.danger)
    } else stepEnd(room, item)?.let { (words, tint) -> Count(words, tint) }
}

@Composable
internal fun Count(words: String, tint: Color, modifier: Modifier = Modifier) = Text(words, modifier, color = tint, style = Work.count, maxLines = 1, softWrap = false)

@Composable
internal fun stepEnd(room: ChatRoom, item: ChatItem): Pair<String, Color>? {
    val json = item.json
    if (item.state == "doing") return since(room, item)?.takeIf { it >= 1_000 }?.let { duration(it) to ink.muted }
    val exit = json.optInt("exit", 0)
    if (json.has("exit") && exit != 0 && !json.has("mended")) return t(R.string.chat_exit, exit) to ink.danger
    if (item.state == "failed" && !json.has("mended")) return t(R.string.chat_failed) to ink.danger
    if (item.state == "stopped") return t(R.string.chat_stopped) to ink.muted
    if (item.state == "refused") return t(when (json.optString("by")) { "auto" -> R.string.refused_auto; "settings" -> R.string.refused_unchecked; else -> R.string.chat_refused }) to ink.muted
    val told = remember(item) { SearchFound.of(json) }
    if (told != null) return told.said() to ink.muted
    val list = remember(item) { ListStep.of(json) }
    if (list != null && list.of > 0) return "${list.done}/${list.of}" to ink.muted
    if (json.optString("verb") == "search" && item.out.isNotBlank()) {
        val found = remember(item.out) { found(item.out) }
        return pluralStringResource(if (found.files) R.plurals.chat_files else R.plurals.chat_results, found.count, found.count) to ink.muted
    }
    if (json.optLong("ms") >= 1_000 && json.optString("verb") in setOf("run", "agent")) return duration(json.optLong("ms")) to ink.muted
    return null
}

/** "3 sub-agents, 2 working, 1 failed, 1 m 12 s": those that were begun in a row, as one of the steps, which opens to them. */
@Composable
internal fun CrewRow(room: ChatRoom, row: ChatRow.Crew) {
    val sum = remember(row) { CrewSum.of(row.items) }
    val parts = listOfNotNull(
        if (sum.works > 0) t(R.string.crew_working, sum.works) else null,
        if (sum.failed > 0) t(R.string.ran_end_failed_some, sum.failed) else null,
        if (sum.stopped > 0) t(R.string.crew_stopped, sum.stopped) else null,
    )
    val size = Work.mark.grown()
    val stoppable = row.items.map(room::live).filter { it.state == "doing" && (stops(it) || room.stopsLine(it)) }
    // Beside a Stop the line is as high as that is.
    val over = if (stoppable.size > 1) 14.dp else Work.over
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) { WorkRow(Modifier.weight(1f).testTag("crew-${row.id}"), {
        if (sum.works > 0) TurningRing(size = size, still = prefs.reduceMotion || !room.knows) else Glyph(G.Bot, tint = if (sum.failed > 0) ink.danger else ink.muted, size = size)
    }, { room.opens(crewKey(row.id), !row.open, row.key) }, folded(row.open), over) {
        WorkWords(pluralStringResource(R.plurals.now_agents, row.items.size, row.items.size), parts.joinToString(", "), Modifier.weight(1f), told = true, runs = sum.works > 0) {
            if (sum.works > 0) Since(room, sum.began) else if (sum.ms != null) Count(duration(sum.ms), ink.muted)
        }
    }
        // One alone is stopped where it stands.
        if (stoppable.size > 1) Box(Modifier.heightIn(min = with(LocalDensity.current) { Type.row.lineHeight.toDp() } + over * 2), contentAlignment = Alignment.Center) { CrewStop(room, row.id, stoppable) }
    }
}

/** What the agent did: what kind of thing, on what, and what came of it. It opens to its change, to its output or to what it found; what a command prints is
 * in sight as it comes. What can be stopped alone has its Stop beside it, while the conversation goes on. */
@Composable
internal fun StepRow(room: ChatRoom, session: Session, state: WorkspaceState, row: ChatRow.Step, link: (String) -> Unit) {
    val item = room.live(row.item)
    val depth = row.depth
    val json = item.json
    val verb = json.optString("verb")
    val cut = item.missing > 0
    val why = json.optString("why")
    val flow = remember(item) { FlowPart.of(json) }
    val opens = json.has("diff") || item.out.isNotEmpty() || row.holds != null || verb == "run" && item.copied.isNotEmpty() || cut || why.isNotEmpty() || json.optJSONObject("list") != null ||
        flow.isNotEmpty() || findsPlaces(item) || json.has("hits") || givesMore(item)
    val open = room.opened[item.id] == true
    val doing = item.state == "doing"
    val stop = doing && (stops(item) || room.stopsLine(item))
    // The agent's own words for it stand alone: opened, it says what ran.
    val about = item.about
    val title = about ?: stepTitle(item)
    val what = if (about == null) item.acted else ""
    // Beside a Stop the line is as high as that is.
    val over = if (stop) 14.dp else Work.over
    // A sub-agent whose own words and steps can be read has a page for them.
    val leads = state.fleet.leads(session, room, item)
    // None of its kind is to be shown any more: what runs, failed or belongs to a sub-agent stays in sight.
    val kind = hideable(item)
    val press = leads ?: {
        // Of a command only the end is shown, which is here.
        if (!open && cut && verb != "run") room.whole(item.id)
        room.opens(item.id, !open, row.key)
    }
    var held by remember(item.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().within(depth)) {
        StepCopies(item, held, kind) { held = false }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            WorkRow(Modifier.weight(1f).testTag("step-${item.id}"), { StepSign(room, item) }, press.takeIf { opens || leads != null }, if (opens && leads == null) folded(open) else null, over,
                held = if (item.copies.isNotEmpty()) More(t(R.string.copy)) { held = true } else kind?.let { More(t(it.hide)) { held = true } }) {
                Column(Modifier.weight(1f)) {
                    WorkWords(title, what, path = verb == "read" || verb == "edit", told = item.worded, runs = doing, tag = "step-what-${item.id}",
                        whole = open && about != null) { StepEnd(room, item) }
                    // Of a sub-agent whose own steps are not told: what it does, and how what it came back with begins.
                    if (verb == "agent" && row.holds?.steps != true && (doing || !open)) HelperSays(item)
                }
            }
            if (stop) Box(Modifier.heightIn(min = with(LocalDensity.current) { Type.row.lineHeight.toDp() } + over * 2), contentAlignment = Alignment.Center) { StepStop(room, item, title) }
        }
        // What it will know from now on is seen without opening it.
        json.optJSONObject("memory")?.let { MemoryNote(item, it) }
        // A command that runs shows its last lines as they come.
        if (!open && doing && verb == "run" && item.out.isNotBlank()) LiveLines(item)
        // What it looked at, or was given: seen without opening it.
        val pictures = remember(item) { ChatPicture.of(item) }
        if (pictures.isNotEmpty()) ChatStrip(room, pictures, Modifier.padding(start = Work.words, top = 4.dp, bottom = 6.dp))
        if (open && leads == null || flow.isNotEmpty() && row.holds == null && (open || doing)) {
            // What a sub-agent said stands under it in rows of its own.
            if (row.holds?.says != true && open && leads == null) StepBody(room, session, state, item, link)
            // Those that stand under it in rows of their own are not named twice.
            if (flow.isNotEmpty()) FlowBody(room, item.id, flow, members = row.holds == null) { state.fleet.helper(session, room, it) }
            ListChanges(item)
            val seen = remember(item, open) { if (open && verb == "run") pageAddress(item, room.items) else null }
            if (seen != null) WordButton(t(R.string.step_page), "step-page-${item.id}", Modifier.padding(start = Work.words), arrow = true) { state.fleet.browse(room.host, seen) }
            if (open && !doing) StepDevice(state.fleet, room.host, session, item)
            if (json.opt("cut") == true) WorkNote(t(R.string.chat_cut_whole), ink.muted)
            // An agent that told only part of it says so, in its words.
            json.optString("partial").takeIf { it.isNotEmpty() }?.let { WorkNote(said(it), ink.warning) }
            // What let it run without asking, in the quiet ink of a thought.
            if (why.isNotEmpty()) WorkNote(saidSentences(why), ink.muted, Modifier.testTag("step-why-${item.id}"))
        }
    }
}

/** What can be copied of a step without opening it, each by its name. */
internal val ChatItem.copies: List<Pair<Int, String>> get() {
    val verb = json.optString("verb")
    val diff = json.optString("diff")
    val printed = if (out.isBlank()) "" else Printed.words(out).trimEnd()
    return buildList {
        if (verb == "run" && copied.isNotEmpty()) add(R.string.chat_copy_command to copied)
        if (diff.isNotEmpty()) add(R.string.copy_change to diff)
        if (verb == "read" || verb == "edit") json.optString("what").lineSequence().first().trim().takeIf { it.isNotEmpty() }?.let { add(R.string.held_path to it) }
        if (verb != "read" && printed.isNotEmpty()) {
            add(R.string.copy_output to printed)
            if (verb == "run" && copied.isNotEmpty()) add(R.string.copy_both to "$ " + copied + "\n" + printed)
        }
    }
}

@Composable
private fun StepCopies(item: ChatItem, open: Boolean, kind: RowKind?, dismiss: () -> Unit) {
    if (!open) return
    val context = LocalContext.current
    val settings = prefs
    MenuPopup(true, dismiss) {
        group { for ((words, text) in item.copies) item(t(words), G.Copy, "step-copy-" + context.resources.getResourceEntryName(words)) { context.copy(text) } }
        if (kind != null) group { hides(kind, t(kind.hide), settings) }
    }
}

/** What a sub-agent at work does, in a line under its name; of one that ended how its report begins, or why it failed. */
@Composable
private fun HelperSays(item: ChatItem) {
    val works = item.state == "doing"
    val words = if (works) item.json.optJSONObject("does")?.text("text").orEmpty() else item.json.text("came")
    if (words.isBlank()) return
    Text(if (works) visibleText(saidNow(words)) else cameWords(item), Modifier.testTag("helper-says-${item.id}"), color = if (item.state == "failed") ink.danger else ink.muted,
        style = Type.second, maxLines = if (works) 1 else 2, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun StepBody(room: ChatRoom, session: Session, state: WorkspaceState, item: ChatItem, link: (String) -> Unit) {
    val json = item.json
    val verb = json.optString("verb")
    val diff = json.optString("diff")
    val hits = remember(item) { SearchHits.of(json) }
    HitsAsked(room, item)
    WholeAsked(room, item)
    val read = remember(item) { ReadLines.of(json) }
    val links = remember(item) { FoundLink.all(json) }
    if (json.has("input")) GivenBody(item)
    when {
        read != null -> ReadBody(room, item, pathFrom(room.folder(session), json.optString("what").lineSequence().first().trim()), read, link)
        links.isNotEmpty() -> LinksBody(item, links, link)
        diff.isNotEmpty() -> {
            // Why it could not be made stands over what it was to be.
            if (item.state != "done" && item.state != "doing" && item.out.isNotBlank()) WorkBox(wide = true) {
                SelectionContainer { Text(remember(item.out) { someOf(Printed.words(item.out), end = false).text }, Modifier.padding(12.dp).testTag("printed-${item.id}"), color = ink.text, style = Type.code) }
            }
            ChangeBox(item, link) {
                val what = json.optString("what").lineSequence().first()
                val of = session.repositories.place(what, session.workspaceFolder, room.folder(session))
                // Of several files it is in Changes.
                if (changedFiles(diff) > 1) state.openChanges()
                else state.fleet.open(ReviewPage(session, focus = of?.second ?: what, repository = of?.first))
            }
        }
        verb == "agent" && item.out.isNotBlank() -> ReportBox(room, item)
        verb == "agent" -> Unit
        hits != null -> HitsBody(room, session, item, hits, link)
        verb in setOf("read", "search") && item.out.isNotBlank() -> Column(Modifier.padding(start = Work.words, bottom = 10.dp)) {
            val found = remember(item.out) { someOf(item.out, end = false) }
            Earlier(room, item, 0)
            for (line in found.text.lines()) Text(line, Modifier.padding(vertical = 3.dp), color = ink.muted, style = Type.code, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (found.others > 0) MoreLines(room, item, found.others)
        }
        else -> PrintedBox(room, item)
    }
}

/** Over the lines of an output that stand in the conversation: how much of it lies before them, [others] in lines, or in bytes where the program told only its end. It leads to
 * all of it. [cut]: of the only line there. Whether there is something before them. */
@Composable
internal fun Earlier(room: ChatRoom, item: ChatItem, others: Int, cut: Boolean = false): Boolean {
    val words = when {
        item.missing > 0 -> t(R.string.chat_earlier, android.text.format.Formatter.formatShortFileSize(LocalContext.current, item.missing))
        others > 0 -> pluralStringResource(R.plurals.chat_earlier_lines, others, others)
        cut -> t(R.string.home_show_all)
        else -> return false
    }
    WordButton(words, "earlier-lines-${item.id}", arrow = true) { room.ran.open(item) }
    return true
}

/** Under them: how many come after them; of a line that is only begun there, all of it. */
@Composable
internal fun MoreLines(room: ChatRoom, item: ChatItem, others: Int) =
    WordButton(if (others > 0) pluralStringResource(R.plurals.chat_more_lines, others, others) else t(R.string.home_show_all), "more-lines-${item.id}", arrow = true) { room.ran.open(item) }

/** How the report of a sub-agent begins that told nothing else: it is words, and no output of a program. */
@Composable
private fun ReportBox(room: ChatRoom, item: ChatItem) = WorkBox {
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
        val report = remember(item.out) { someOf(item.out, end = false) }
        var cut by remember(item.out) { mutableStateOf(false) }
        Earlier(room, item, 0)
        SelectionContainer {
            Text(report.text, Modifier.padding(top = if (item.missing > 0) 0.dp else 12.dp, bottom = 12.dp).testTag("printed-${item.id}"), color = ink.text, style = Type.row,
                maxLines = FIT, overflow = TextOverflow.Ellipsis, onTextLayout = { cut = it.hasVisualOverflow })
        }
        if (cut || report.others > 0) WordButton(t(R.string.home_show_all), "more-lines-${item.id}", arrow = true) { room.ran.open(item) }
    }
}

/** The desktop's brain (app/icons.rs, `Icon::Thought`): two lobes and the line between, on a 16 grid. */
private val brain: List<Path> by lazy {
    val lobe = "M7.8 3.9C7.2 3.3 6.6 3.2 6.2 3.2C4.5 3.2 3.4 4.4 3.4 5.8C2.5 6.3 2 7.1 2 8.1C2 9.3 2.8 10.3 4 10.6" +
        "C4.2 11.9 5.2 12.8 6.5 12.8C7.1 12.8 7.6 12.6 8 12.3"
    val other = "M8.2 3.9C8.8 3.3 9.4 3.2 9.8 3.2C11.5 3.2 12.6 4.4 12.6 5.8C13.5 6.3 14 7.1 14 8.1C14 9.3 13.2 10.3 12 10.6" +
        "C11.8 11.9 10.8 12.8 9.5 12.8C8.9 12.8 8.4 12.6 8 12.3"
    listOf(lobe, other, "M8 3.9L8 12.3").map { PathParser().parsePathString(it).toPath() }
}

@Composable
private fun ThoughtSign(tint: Color, size: Dp) {
    Canvas(Modifier.size(size)) {
        val scale = this.size.minDimension / 16f
        scale(scale, Offset.Zero) {
            for (path in brain) drawPath(path, tint, style = Stroke(width = 1.25f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

/** What the agent thought: a quiet line with the brain and for how long, opening to its words. While it thinks it is the line that says what the agent does now: what the
 * thought is about. Its words are there for who opens it, and only then; they stay open as it ends. */
@Composable
internal fun ThoughtRow(room: ChatRoom, thought: ChatItem, depth: Int, spot: ChatSpot? = null, link: (String) -> Unit = {}) {
    val item = room.live(thought)
    val more = item.text.isNotBlank()
    val open = more && room.opened[item.id] == true
    val press = { room.opens(item.id, !open, "h" + item.id) }.takeIf { more }
    val tagged = Modifier.fillMaxWidth().testTag("thought-${item.id}")
    Column(Modifier.fillMaxWidth().within(depth)) {
        if (item.open) {
            val now = room.state?.now?.takeIf { it.item == item.id }
            NowLine(room, if (now == null) t(R.string.thinking) else saidNow(now, item), room.since(item), tagged, open = open.takeIf { more }, press = press)
        } else Box {
            val kind = hideable(item)
            var held by remember(item.id) { mutableStateOf(false) }
            if (kind != null) HideMenu(kind, held) { held = false }
            WorkRow(tagged, { ThoughtSign(ink.muted, Work.mark.grown()) }, press, if (more) folded(open) else null, held = kind?.let { More(t(it.hide)) { held = true } }) {
                val ms = item.json.optLong("ms", -1)
                WorkWords(t(R.string.chat_thought), "", Modifier.weight(1f), tint = ink.muted) { if (ms >= 1_000) Count(duration(ms), ink.muted) }
            }
        }
        // As it was written, in quieter letters than an answer.
        if (open) ChatMarkdownView(readCached(item.text, item.open), link, Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("thought-words-${item.id}"),
            color = ink.muted, spot = spot)
    }
}

/** The sign of an answered card's line, where that is not the tick of what is done: a no has a cross. */
internal fun answeredSign(item: ChatItem): G? = if (item.state == "gone") G.CircleStop else G.CircleX.takeIf { refused(item) }

/** A server of the agent's asked it, to fill in a form or to open a page; or the agent, for a key. */
private fun server(item: ChatItem) = item.json.optString("of").let { it == "form" || it == "link" || it == "secret" }

/** Its answer was one of its choices that say no. */
private fun refused(item: ChatItem): Boolean {
    val choice = item.json.optJSONObject("answer")?.optString("choice").orEmpty()
    if (server(item)) return choice == ChatAsk.DECLINE
    return item.json.optJSONArray("choices").objects().firstOrNull { it.optString("id") == choice }?.optBoolean("no") == true
}

/** A card that was answered stays as a line: what, and whose. */
@Composable
internal fun AnsweredRow(room: ChatRoom, item: ChatItem, link: (String) -> Unit) {
    if (item.state == "answered" && item.json.optString("of") == "choose") return DecidedRow(room, item)
    if (item.json.optString("of") == "secret") return KeptRow(room, item)
    val answer = item.json.optJSONObject("answer")
    val by = answer?.optString("by").orEmpty()
    val gone = item.state == "gone"
    val denied = refused(item)
    // The trust question (`"trust":true`): what was trusted goes by its name.
    val beforehand = item.json.optBoolean("trust")
    val words = when {
        gone -> t(R.string.chat_ask_gone)
        beforehand -> said(trusted(trustedIn(item.json), denied))
        server(item) -> t(when {
            denied -> R.string.form_declined
            item.json.optString("of") == "link" -> R.string.link_was_opened
            item.objects("fields").isEmpty() -> R.string.form_accepted
            else -> R.string.form_filled
        })
        denied -> t(R.string.chat_denied)
        else -> t(R.string.chat_allowed)
    }
    // Cut to a line; a press shows what was asked whole. An edit's line names its file (`what`), and opens to its diff.
    val diff = item.json.optString("diff").takeIf { it.isNotEmpty() && !gone }
    val code = (diff ?: item.json.optString("code")).takeIf { it.isNotEmpty() && !gone }
    val line = when {
        beforehand -> if (gone) said(called(trustedIn(item.json))) else ""
        server(item) -> listOf(item.json.optString("server"), item.title).filter { it.isNotBlank() }.joinToString(": ")
        diff != null -> item.json.optString("short").ifEmpty { item.json.optString("what") }
        else -> item.json.optString("short").ifEmpty { code.orEmpty() }
    }
    val whole = room.opened[item.id] == true
    // Why the agent had asked for it stays under it, its first lines until it is opened.
    val why = AskedFor.stays(item.json)
    var cut by remember(item.id) { mutableStateOf(false) }
    val opens = code != null || cut || whole
    val what = if ((code != null || beforehand || server(item)) && !whole) visible(line, breaks = false).replace('\n', ' ') else ""
    val press = { room.opens(item.id, !whole, "a" + item.id) }
    Column {
        WorkRow(Modifier.fillMaxWidth().testTag("answered-${item.id}"), {
            val sign = answeredSign(item)
            if (sign != null) Glyph(sign, tint = ink.muted, size = Work.mark.grown()) else StatusGlyph(Status.Done, size = Work.mark.grown(), silent = true)
        }, press.takeIf { opens }, if (opens) folded(whole) else null) {
            val who = if (by == room.by) t(R.string.chat_you, deviceKind()) else by
            val quiet = SpanStyle(color = ink.muted, fontWeight = FontWeight.Normal)
            // What was trusted is a sentence: it is whole, and whose word that was goes on behind it.
            if (beforehand && !gone) Text(buildAnnotatedString {
                append(words)
                if (by.isNotEmpty()) withStyle(quiet) { append("\u00a0· $who") }
            }, Modifier.weight(1f), color = ink.text, style = Work.name)
            else WorkWords(words, what, Modifier.weight(1f), path = diff != null, near = true) {
                if (by.isNotEmpty()) Text("· $who", color = ink.muted, style = Type.row, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (why != null) Text(visible(saidLines(why), breaks = false), Modifier.padding(start = Work.words, bottom = 8.dp)
            .clickable(null, indication = null, enabled = opens, onClick = press).testTag("answered-why-${item.id}"), color = ink.muted, style = Type.second,
            maxLines = if (whole) Int.MAX_VALUE else 3, overflow = TextOverflow.Ellipsis, onTextLayout = { if (!whole) cut = it.hasVisualOverflow })
        if (diff != null && whole) ChangeBox(item, link, Modifier.testTag("answered-whole-${item.id}"), more = null)
        else if (code != null && whole) WorkBox {
            Text(given(item.json, code), Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp).testTag("answered-whole-${item.id}"), color = ink.text, style = Type.code)
        }
        AnsweredFirst(room, item)
    }
}

/** Each question that was answered with its answer behind it, whole, and after the last by whom. */
@Composable
private fun DecidedRow(room: ChatRoom, item: ChatItem) {
    val answer = item.json.optJSONObject("answer")
    val by = answer?.optString("by").orEmpty()
    val who = if (by == room.by) t(R.string.chat_you, deviceKind()) else by
    val none = t(if (answer?.has("answers") == true) R.string.chat_skipped else R.string.chat_answered)
    val decisions = decisions(item)
    Column(Modifier.testTag("answered-${item.id}").semantics(mergeDescendants = true) {}) {
        for ((index, each) in decisions.withIndex()) Row(Modifier.padding(vertical = Work.over), horizontalArrangement = Arrangement.spacedBy(Work.gap)) {
            AtFirstLine(Type.row, width = Work.sign) { StatusGlyph(Status.Done, size = Work.mark.grown(), silent = true) }
            val asked = remember(each) { each.asked }
            val given = remember(each) { each.answer }
            val (asks, gives) = spans(asked, {}) to spans(given, {})
            val words = ink.text
            MdText(buildAnnotatedString {
                append(asks)
                // After more than a line of what was asked the answer has one of its own.
                append(if (asked.any { '\n' in it.text }) "\n" else "  ")
                withStyle(SpanStyle(color = words)) { if (gives.isEmpty()) append(none) else append(gives) }
                if (index == decisions.lastIndex && who.isNotEmpty()) append("\u00a0· $who")
            }, {}, color = ink.muted, style = Type.row)
        }
        AnsweredFirst(room, item)
    }
}

/** Answered here too, at the same moment: the other answer counted, and this says whose. */
@Composable
private fun AnsweredFirst(room: ChatRoom, item: ChatItem) {
    room.asks.answeredFirst[item.id]?.let { WorkNote(said(it), ink.warning, Modifier.testTag("answered-elsewhere-${item.id}")) }
}

@Composable
internal fun deviceKind(): String = t(if (LocalConfiguration.current.smallestScreenWidthDp >= 600) R.string.chat_on_tablet else R.string.chat_on_phone)
