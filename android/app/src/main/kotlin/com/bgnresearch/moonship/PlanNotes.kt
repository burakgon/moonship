package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FootField
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** What the blocks of a plan know of the notes on its lines. */
internal class PlanLines(
    val notes: List<PlanNote>,
    /** The first line of each of its blocks that holds no others, in order. */
    private val starts: List<Int>,
    /** The agent waits for an answer to it, and none is on its way. */
    val takes: Boolean,
    /** The column that all of them stand in: the ground of a line with a note begins at its edge, however far in the line's words stand. */
    val column: Placed = Placed(),
    /** A finger on the block of these lines, and what TalkBack does there. */
    val press: (IntRange) -> Unit = {},
    val add: (IntRange) -> Unit = {},
    val edit: (PlanNote) -> Unit = {},
    val delete: (PlanNote) -> Unit = {},
) {
    /** Those that stand under the block of [lines]: a note stands under the one that its last line is in, and a blank line there belongs to what is over it. */
    fun under(lines: IntRange): List<PlanNote> = PlanNote.ordered(notes).filter { note -> (starts.lastOrNull { it <= note.to } ?: starts.firstOrNull()) == lines.first }

    /** Whether a note is on one of [lines]. */
    fun noted(lines: IntRange) = notes.any { it.span meets lines }

    companion object {
        fun starts(blocks: List<MdBlock>, places: List<MdPlace>): List<Int> = blocks.zip(places).flatMap { (block, place) ->
            when (block) {
                is MdBlock.Quote -> starts(block.blocks, place.blocks)
                is MdBlock.Callout -> starts(block.blocks, place.blocks)
                is MdBlock.Folded -> starts(block.blocks, place.blocks)
                is MdBlock.Notes -> block.notes.zip(place.items).flatMap { (note, inside) -> starts(note.blocks, inside.blocks) }
                is MdBlock.Listing -> block.items.zip(place.items).flatMap { (item, inside) -> starts(item.blocks, inside.blocks) }
                else -> listOf(place.from)
            }
        }

        /** The lines there are to choose from for a note on [lines]: those of the blocks it is on, all steps of a list, a whole table. */
        fun around(lines: IntRange, places: List<MdPlace>): IntRange =
            places.map { it.lines }.filter { it meets lines }.fold(lines) { all, one -> minOf(all.first, one.first)..maxOf(all.last, one.last) }

        private infix fun IntRange.meets(other: IntRange) = first <= other.last && other.first <= last
    }
}

/** Where something is laid out, for what is drawn beside it. */
internal class Placed {
    var at: LayoutCoordinates? = null
}

/** The plan that the blocks are of. */
private val LocalPlanLines = staticCompositionLocalOf<PlanLines?> { null }

/** A plan in the conversation. While the agent waits for an answer to it, a press on a block writes a note on its lines, which stands under them. */
@Composable
internal fun PlanWords(room: ChatRoom, fleet: Fleet, item: ChatItem, modifier: Modifier, link: (String) -> Unit, spot: ChatSpot?) {
    val plans = room.asks.plans
    val (blocks, places) = remember(item.text, item.open) { ChatMarkdown.placed(item.text, item.open) }
    val column = remember { Placed() }
    val delete by rememberUpdatedState(deletesNotes(fleet, plans))
    // While something is written in the field, a finger on the plan puts the keyboard away, as anywhere in the chat, and no more.
    val writes by rememberUpdatedState(keyboardUp())
    val focus = LocalFocusManager.current
    val notes = plans.book.on(item.id)
    val takes = !item.open && plans.noted(item.id, room.items) != null
    // The same while a note is typed: the plan is not drawn anew with every letter.
    val plan = remember(plans, item, notes, takes) {
        PlanLines(notes, PlanLines.starts(blocks, places), takes, column, press = { if (writes) focus.clearFocus() else plans.note(it, item) }, add = { plans.note(it, item) },
            edit = { plans.edit(it.id) }, delete = { delete(it.id) })
    }
    // A plan is full of files' names: while it takes notes a finger on one is for a note on its line.
    val files = LocalCodeFiles.current.takeUnless { takes }
    val named = room.linked.of(item.id, files)
    val linked = remember(blocks, named) { LinkedFile.linking(blocks, named) }
    CompositionLocalProvider(LocalPlanLines provides plan, LocalCodeFiles provides files) {
        val key = "plan-${item.id}"
        val whole = room.opened[key] == true
        // One that waits for an answer stands whole: each of its lines can have a note.
        if (takes || item.open || !longPlan(item.text)) ChatMarkdownView(linked, link, modifier.onPlaced { column.at = it }, places = places, spot = spot)
        else FoldedRows(300.dp, 260.dp, whole, modifier, { ShowAll("plan-all-${item.id}", whole) { room.opens(key, !whole, "t" + item.id) } }) {
            ChatMarkdownView(linked, link, Modifier.fillMaxWidth().onPlaced { column.at = it }, places = places, spot = spot)
        }
    }
    if (!item.open) KeepsPlan(room, fleet, item)
}

/** Whether a plan folds to its beginning. */
internal fun longPlan(text: String) = text.length > 900 || text.count { it == '\n' } >= 20

/** Under a plan: it becomes a file of the project, and nothing there is written over unasked. */
@Composable
private fun KeepsPlan(room: ChatRoom, fleet: Fleet, item: ChatItem) {
    if ("save-plan" !in room.state?.can.orEmpty()) return
    val scope = rememberCoroutineScope()
    val app = LocalContext.current.applicationContext
    var busy by remember(item.id) { mutableStateOf(false) }
    var there by remember(item.id) { mutableStateOf<Pair<String, String>?>(null) }
    fun save(over: Boolean) {
        if (busy) return
        busy = true
        there = null
        scope.launch {
            try {
                val saved = room.line.savePlan(item.id, over)
                val (name, folder) = visibleText(saved.optString("name")) to visibleText(saved.optString("in"))
                if (saved.opt("there") == true) there = name to folder
                else fleet.notices.say(Notice(app.getString(R.string.plan_saved, name, folder), tag = "plan-saved"))
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { room.problem = refused.words }
            catch (_: Exception) { room.problem = app.getString(R.string.chat_not_sent) } finally { busy = false }
        }
    }
    WordButton(t(R.string.plan_to_project), "plan-save", enabled = !busy && room.there) { save(over = false) }
    there?.let { (name, folder) ->
        AskBeside(t(R.string.plan_over_title, name), listOf(Answer(t(R.string.plan_over), "plan-over", danger = true) { save(over = true) }), { there = null }, tag = "plan-there", lines = listOf(t(R.string.plan_over_line, name, folder)))
    }
}

/** Deletes a note, with the way to have it back. */
@Composable
private fun deletesNotes(fleet: Fleet, plans: ChatPlans): (String) -> Unit {
    val removed = t(R.string.plan_note_removed)
    val undo = t(R.string.frame_undo)
    return { id ->
        val back = plans.delete(id)
        fleet.notices.say(Notice(removed, undo, tag = "plan-note-removed", actionTag = "plan-note-undo") { back() })
    }
}

/** A [block] of a plan that was written on [lines]: with a note on one of them they stand on a ground of blue, and the note under them. */
@Composable
internal fun PlanBlock(lines: IntRange, block: @Composable () -> Unit) {
    val plan = LocalPlanLines.current ?: return block()
    val add = t(R.string.plan_add_note)
    val own = remember { Placed() }
    val ground = Brand.blue.copy(alpha = CHOSEN)
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.fillMaxWidth().onPlaced { own.at = it }
            .then(if (plan.noted(lines)) Modifier.drawBehind {
                // Over the whole row, a list's mark with it.
                val here = own.at?.takeIf { it.isAttached } ?: return@drawBehind
                val all = plan.column.at?.takeIf { it.isAttached } ?: here
                val out = OUT.toPx()
                val over = 3.dp.toPx()
                drawRoundRect(ground, Offset(-all.localPositionOf(here, Offset.Zero).x - out, -over), Size(all.size.width + out * 2, size.height + over * 2), CornerRadius(out))
            } else Modifier)
            .then(if (plan.takes) Modifier.semantics(mergeDescendants = true) { onClick(add) { plan.add(lines); true } }
                .hangs(OUT).clip(RoundedCornerShape(OUT)).clickable { plan.press(lines) }.padding(horizontal = OUT) else Modifier)) { block() }
        for (note in plan.under(lines)) key(note.id) { NoteCard(note, plan) }
    }
}

/** What was written on lines of a plan, under them: which, what became of it, and its words. */
@Composable
private fun NoteCard(note: PlanNote, plan: PlanLines) {
    val shape = RoundedCornerShape(12.dp)
    val acts = note.waits && plan.takes
    Column(Modifier.fillMaxWidth().clip(shape).background(Plane.raised).border(1.dp, Plane.line, shape).testTag("plan-note").padding(horizontal = 12.dp)) {
        WordsAndEnd(Type.second, around = 14.dp, below = (-14).dp, hang = 10.dp, end = if (!acts) null else ({
            Row {
                WaitAction(t(R.string.queue_edit), "plan-note-edit", quiet = true) { plan.edit(note) }
                WaitAction(t(R.string.task_delete_yes), "plan-note-delete", quiet = true) { plan.delete(note) }
            }
        })) { NameText(noteState(note), Modifier.padding(top = if (acts) 14.dp else 10.dp, bottom = if (acts) 14.dp else 4.dp), ink.muted, Type.second) }
        NameText(note.text.trim(), Modifier.padding(bottom = 12.dp), ink.text, Type.row)
    }
}

/** "Your note · line 4 · not sent". */
@Composable
private fun noteState(note: PlanNote): String = listOf(t(R.string.plan_your_note),
    if (note.from == note.to) t(R.string.plan_on_line, "${note.from}") else t(R.string.plan_on_lines, "${note.from}", "${note.to}"),
    when (val fate = note.fate) {
        PlanNote.Fate.Waits -> t(R.string.plan_not_sent)
        is PlanNote.Fate.Sent -> t(R.string.plan_sent, saidOn(fate.at, System.currentTimeMillis(), TimeZone.getDefault(), LocalConfiguration.current.locales[0]))
        PlanNote.Fate.Moved -> t(R.string.plan_moved)
    }).joinToString(" · ")

/** The time of day of what was said today, and the day of what was said before. */
internal fun saidOn(millis: Long, now: Long, zone: TimeZone, locale: Locale): String {
    fun day(at: Long) = Calendar.getInstance(zone).apply { timeInMillis = at }.let { it.get(Calendar.YEAR) to it.get(Calendar.DAY_OF_YEAR) }
    return if (day(millis) == day(now)) timeOfDay(millis, zone) else SimpleDateFormat("d MMM", locale).apply { timeZone = zone }.format(Date(millis))
}

/** A note on lines of a plan: the lines of what was pressed to choose from, and the note's words at the foot. Its check keeps the note, and so does putting the
 * sheet down; its cross puts away what was typed. */
@Composable
internal fun PlanNoteSheet(fleet: Fleet, room: ChatRoom) {
    val plans = room.asks.plans
    val now = plans.noting
    // As it was last: the sheet shows it still as it goes.
    var last by remember(room) { mutableStateOf<PlanNote?>(null) }
    LaunchedEffect(room, now) { if (now != null) last = now }
    val note = now ?: last ?: return
    val delete = deletesNotes(fleet, plans)
    key(note.id) {
        val text = room.items.firstOrNull { it.id == note.plan }?.text.orEmpty()
        val source = remember(text) { ChatMarkdown.lines(text) }
        val around = remember(text) { PlanLines.around(note.span, ChatMarkdown.placed(text).second) }
        val list = rememberLazyListState((note.from - around.first - 1).coerceAtLeast(0))
        // One that is kept now is no other as the sheet goes.
        val kept = remember { plans.book.keeps(note.id) }
        var issue by remember { mutableStateOf<Int?>(null) }
        WholeSheet(if (note.from == note.to) t(R.string.plan_line, "${note.from}") else t(R.string.plan_lines, "${note.from}", "${note.to}"), {
            if (plans.noting?.id == note.id && !plans.keep()) plans.leave()
            last = null
        }, "plan-lines", cross = plans::leave, end = if (!kept) null else ({
            HeadControl(G.Trash, t(R.string.task_delete_yes), tag = "plan-note-remove") { delete(note.id) }
        })) { go ->
            LaunchedEffect(now == null) { if (now == null) go() }
            LaunchedEffect(plans.field) { snapshotFlow { plans.field.text.toString() }.collect { plans.typed(it); issue = null } }
            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("plan-lines"), list) {
                items(around.last - around.first + 1) { at ->
                    val line = around.first + at
                    PlanLine(line, around.last, visible(source.getOrNull(line - 1).orEmpty(), breaks = false), line in note.span) {
                        issue = if (plans.choose(line, text)) null else R.string.plan_most_lines
                    }
                }
            }
            issue?.let { why ->
                val words = t(why)
                NameText(words, Modifier.fillMaxWidth().padding(start = Measure.margin, end = Measure.margin, top = Measure.gap).testTag("plan-note-issue").tells(words), ink.danger, Type.second)
            }
            FootField(plans.field, t(R.string.plan_note_about), G.Check, t(if (kept) R.string.plan_save_note else R.string.plan_add_note),
                { if (!plans.keep()) issue = R.string.plan_too_much }, Modifier.align(Alignment.CenterHorizontally).padding(horizontal = Measure.margin, vertical = Measure.gap),
                tag = "plan-note", keyboard = true)
        }
    }
}

/** A line of a plan as it was written: its number, as wide as the [last] one's, and its words. */
@Composable
private fun PlanLine(number: Int, last: Int, words: String, chosen: Boolean, press: () -> Unit) {
    val blue = Brand.blue
    val spoken = t(R.string.plan_line, "$number") + ", " + words
    Row(Modifier.fillMaxWidth().background(if (chosen) blue.copy(alpha = CHOSEN) else Color.Transparent)
        .drawBehind { if (chosen) drawRect(blue, size = Size(3.dp.toPx(), size.height)) }.selectable(chosen, onClick = press)
        .semantics(mergeDescendants = true) { contentDescription = spoken }.testTag("plan-line-$number")
        .heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        // At the largest sizes the line needs the whole width.
        if (LocalDensity.current.fontScale < 1.6f) Text("$number", Modifier.width(maxOf(20.dp, 8.dp * "$last".length).grown()).alignByBaseline(), color = ink.quiet, style = Type.second,
            textAlign = TextAlign.End, maxLines = 1, softWrap = false)
        NameText(words.ifEmpty { " " }, Modifier.weight(1f).alignByBaseline(), ink.text, Type.row)
    }
}

/** How much of the blue lies under a line that is chosen, or has a note. */
private const val CHOSEN = .13f
/** How far that ground, and what a finger presses, goes beyond the words. */
private val OUT = 8.dp
