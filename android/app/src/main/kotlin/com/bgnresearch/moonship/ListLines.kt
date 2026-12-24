package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.SaidMessage
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.ProjectBadge
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.atHyphens
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlin.math.ceil
import kotlin.math.roundToInt

/** The measures of the list, the same on a phone's own page and beside the work: a column for who it is, the words after it, and a column
 * at the end for how it goes and since when. The columns stand where they are whatever a row has to say, so nothing moves aside when it
 * says more. */
internal object ListSize {
    /** From the list's edge to the soft face of a row, and from there to what it holds. */
    val outside = 8.dp
    val inside = 8.dp
    val marks = 30.dp
    val gap = 10.dp
    /** From the list's edge to its words. */
    val words = outside + inside + marks + gap
    val tile = 28.dp
    val mark = 20.dp
    val end = 34.dp
    /** Between the words and the column at the end. */
    val apart = 12.dp
    /** A row of two lines, and one of a Helper; any other is as high as a finger needs it. */
    val tall = 56.dp
    val low = 48.dp
    val helper = 40.dp
    val between = 16.dp
    val corner = 12.dp

    /** How much further in what stands under a row begins. */
    fun step(beside: Boolean): Dp = if (beside) 24.dp else 30.dp
}

internal object ListType {
    val name = Type.body.copy(lineHeight = 21.sp, fontWeight = FontWeight.Medium)
    val line = Type.row.copy(fontSize = 14.sp, lineHeight = 19.sp)
    val age = Type.small.copy(fontFeatureSettings = "tnum")
}

/** What all rows of the list share. */
internal class ListPage(
    val fleet: Fleet,
    /** Whether the list stands beside the work: the row of what is open there is lit. */
    val beside: Boolean,
    /** This phone's clock in ms. */
    val now: Long,
    /** The row that was swiped aside. */
    val open: OpenRow,
    /** Something is typed in the search: nothing is folded then. */
    val searching: Boolean,
    /** A time as the person reads it: "18:00", "Fri 09:00". */
    val at: (Long) -> String,
    /** Reaches for a computer that is away. */
    val connect: (Computer) -> Unit,
    /** What moves a row that is held; none where the list shows less than all there is, or is none that a person arranges: there a long press has the menu alone. */
    val carry: ListCarry? = null,
    /** It is for the row in the hand. */
    val lifted: Boolean = false,
) {
    /** For a row that lies in the hand: it is only seen. */
    fun inHand() = ListPage(fleet, beside, now, open, searching, at, connect, lifted = true)
}

/** A line in the space over a project that ends the group before it. It is there too while that project is held and this is the room for it: so one sees whether it is of the group. */
@Composable
internal fun Modifier.endsGroup(row: Row): Modifier {
    if ((row as? ProjectRow)?.endsGroup != true) return this
    val hairline = ink.hairline
    return drawBehind {
        val side = (ListSize.outside + ListSize.inside).toPx()
        val y = (ListSize.between / 2).toPx()
        drawLine(hairline, Offset(side, y), Offset(size.width - side, y), 1.dp.toPx())
    }
}

/** The space over a [row], by which a heading stands apart from what is above it. */
internal fun space(row: Row, first: Boolean): Dp = when {
    row is AwayRow -> if (row.kind == ARCHIVED) ListSize.between / 2 else 0.dp
    first -> 0.dp
    row is ProjectRow -> ListSize.between
    row is GroupRow -> ListSize.between / 2
    else -> 0.dp
}

/** One row of [host]'s list. [gone] is whether that computer is away: its rows then say what was, and a press reaches for it as well. */
@Composable
internal fun ListLine(page: ListPage, host: Computer, row: Row, first: Boolean, gone: Boolean) {
    when (row) {
        is GroupRow -> GroupLine(page, host, row, first, gone)
        is ProjectRow -> HeadingLine(page, host, row, first, gone)
        is TaskRow -> TaskLine(page, host, row, gone)
        is AgentRow -> AgentLine(page, host, row, gone)
        is HelperRow -> HelperLine(page, host, row, gone)
        is StartRow -> StartLine(page, host, row)
        is ShellRow -> ShellLine(page, host, row, gone)
        is AwayRow -> AwayLine(page, host, row)
    }
}

/** What stands in a row's frame, in this list and in the Inbox: a [mark] in the column of those, then its [words]. A press, a long press with the
 * row's [menu], a [swipe] and TalkBack all find the same things to do. [asks] is the part of the menu that a swipe goes to by itself: until when it
 * is snoozed. Who holds a row and goes on with the finger moves it, for which TalkBack has [steps]. One that lies on a [plane] of its own has it as wide as the others' faces. */
@Composable
internal fun RowFrame(page: ListPage, key: String, tag: String, told: String, high: Dp = ListSize.low, depth: Int = 0, lit: Boolean = false, faded: Float = 1f,
    title: Boolean = false, state: String? = null, rule: Boolean = false, plane: Color? = null, gap: Dp = ListSize.gap, press: (() -> Unit)?, menu: (MenuRows.() -> Unit)? = null,
    asks: (MenuRows.() -> Unit)? = null, steps: (MenuRows.() -> Unit)? = null, swipe: ((ask: () -> Unit) -> RowSwipe)? = null, end: (@Composable () -> Unit)? = null,
    mark: @Composable () -> Unit, words: @Composable () -> Unit) {
    var shown by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    fun raise(ask: Boolean) {
        asking = ask
        shown = true
    }
    val resources = LocalResources.current
    val step = ListSize.step(page.beside)
    val hairline = ink.hairline
    Swipeable(key, if (page.lifted) null else swipe?.invoke { raise(true) }, page.open) {
        Box(Modifier.padding(horizontal = ListSize.outside)) {
            Row(Modifier.fillMaxWidth().then(if (plane == null) Modifier else Modifier.background(plane, RoundedCornerShape(ListSize.corner)))
                .face(lit || shown, ListSize.corner, card = plane != null).alpha(faded), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).heightIn(min = high).testTag(tag)
                    // A Helper hangs from the mark of the agent that opened it.
                    .then(if (!rule) Modifier else Modifier.drawBehind {
                        val x = (ListSize.inside + step * (depth - 1) + ListSize.marks / 2).toPx()
                        drawLine(hairline, Offset(x, 0f), Offset(x, size.height), 1.5.dp.toPx())
                    })
                    // Held, it has the look of that: how a finger came down on it is not to be seen any more where it lands.
                    .combinedClickable(null, if (shown) null else LocalIndication.current, enabled = press != null || menu != null, role = Role.Button, onLongClick = if (menu == null) null else ({
                        raise(false)
                        if (page.open.key == null) page.carry?.lift(key) { shown = false }
                    }),
                        // What was swiped aside goes back first, wherever the finger comes down.
                        onClick = { if (page.open.key != null) page.open.close() else press?.invoke() })
                    .clearAndSetSemantics {
                        contentDescription = told
                        if (title) heading()
                        if (state != null) stateDescription = state
                        if (press != null || menu != null) role = Role.Button
                        if (lit) selected = true
                        if (menu != null) customActions = MenuRows { words, values -> resources.getString(words, *values) }.apply(menu).apply { steps?.invoke(this) }.groups.flatMap { it.rows }
                            .flatMap { it.actions }.filter { it.enabled }.map { row -> CustomAccessibilityAction(row.words) { if (row.opens != null) raise(true) else row.run(); true } }
                    }
                    .padding(start = ListSize.inside + step * depth, end = if (end == null) ListSize.inside else 0.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.width(ListSize.marks), contentAlignment = Alignment.Center) { mark() }
                    Box(Modifier.weight(1f).padding(start = gap)) { words() }
                }
                end?.invoke()
            }
            val rows = if (asking) asks else menu
            if (rows != null) MenuPopup(shown, { shown = false }, rows = rows)
        }
    }
}

/** The words of a row in their columns: the [name] with how it goes at the end of its line ([end]), and under it what was said with since
 * when ([age]). Where nothing is said the name stands in the middle, beside the row's mark; a [line] without words keeps its room there, so
 * that the row does not grow with the first ones. Right after the name stands what marks it ([after]), which keeps its room; [beside] is
 * there only where the name leaves room for all of it. A row that [holds] it always shows it: the name gives way to it there, down to a bit
 * more than half of the line. [style] is the name's. */
@Composable
internal fun RowWords(style: TextStyle, name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit, after: @Composable () -> Unit = {},
    beside: @Composable () -> Unit = {}, holds: Boolean = false, end: @Composable () -> Unit = {}, line: @Composable () -> Unit = {}, age: @Composable () -> Unit = {}) {
    // Where what is seen of the name ends, and the middle of that line: one that is cut leaves some of its room.
    val seen = remember { IntArray(2) }
    val least = ListSize.end.grown()
    val large = largeText
    Layout(contents = listOf({
        name { laid ->
            val last = laid.lineCount - 1
            seen[0] = ceil(laid.getLineRight(last) - laid.getLineLeft(last)).toInt()
            seen[1] = ((laid.getLineTop(last) + laid.getLineBottom(last)) / 2).roundToInt()
        }
    }, after, beside, end, line, age)) { parts, space ->
        val whole = Constraints()
        val ends = parts[3].map { it.measure(whole) }
        val since = parts[5].map { it.measure(whole) }
        val column = maxOf(least.roundToPx(), since.maxOfOrNull { it.width } ?: 0)
        val apart = ListSize.apart.roundToPx()
        val between = 6.dp.roundToPx()
        val marks = parts[1].map { it.measure(whole) }
        val room = space.maxWidth - maxOf(column, ends.maxOfOrNull { it.width } ?: 0) - apart
        val next = parts[2].firstOrNull()
        val before = if (holds) between else apart
        val wants = if (next == null) 0 else before + next.maxIntrinsicWidth(Constraints.Infinity)
        val most = if (holds) maxOf(room - wants, room * 11 / 20) else room
        val called = parts[0].first().measure(Constraints(maxWidth = (most - marks.sumOf { it.width + between }).coerceAtLeast(0)))
        val used = minOf(called.width, seen[0]) + marks.sumOf { it.width + between }
        val aside = next?.takeIf { holds || used + wants <= room }?.measure(Constraints(maxWidth = (room - used - before).coerceAtLeast(0)))
        val said = parts[4].map { it.measure(Constraints(maxWidth = (space.maxWidth - column - apart).coerceAtLeast(0))) }
        val free = if (large) 6.dp.roundToPx() else 0
        val high = called.height + maxOf(said.maxOfOrNull { it.height } ?: 0, since.maxOfOrNull { it.height } ?: 0)
        val says = said.any { it.width > 0 }
        val top = if (says) free else free + (high - called.height) / 2
        // Its sign stands over since when, or beside the name.
        val over = if (says || since.isNotEmpty()) free else top
        layout(space.maxWidth, high + free * 2) {
            called.placeRelative(0, top)
            var x = minOf(called.width, seen[0])
            for (mark in marks) {
                x += between
                mark.placeRelative(x, top + seen[1] - mark.height / 2)
                x += mark.width
            }
            aside?.placeRelative(x + before, top + called[FirstBaseline] - aside[FirstBaseline])
            val first = style.lineHeight.roundToPx()
            for (one in ends) one.placeRelative(space.maxWidth - one.width, over + (first - one.height) / 2)
            for (one in said) one.placeRelative(0, free + called.height)
            for (one in since) {
                val base = said.firstOrNull()?.get(FirstBaseline)?.takeIf { it != AlignmentLine.Unspecified } ?: one[FirstBaseline]
                one.placeRelative(space.maxWidth - one.width, free + called.height + base - one[FirstBaseline])
            }
        }
    }
}

/** A name in one line, or in two of large words. Where it begins like another one under the same project, for so long that both would be cut to the
 * same words, it is cut in its middle. */
@Composable
internal fun RowName(text: String, shared: Int, color: Color, laid: (TextLayoutResult) -> Unit, style: TextStyle = ListType.name) {
    val large = largeText
    val words: @Composable (String) -> Unit = { shown ->
        Text(shown, color = color, style = style, maxLines = if (large) 2 else 1, overflow = TextOverflow.Ellipsis, onTextLayout = laid)
    }
    if (shared == 0 || large) return words(if (large) atHyphens(text) else text)
    val measurer = rememberTextMeasurer()
    BoxWithConstraints {
        val room = constraints.maxWidth
        words(remember(text, shared, room, style, measurer) {
            nameIn(text, shared, room) { measurer.measure(it, style, softWrap = false, maxLines = 1).size.width }
        })
    }
}

/** [name] as it stands in [room]: whole where it fits, else cut in its middle where it has to differ from another one ([middleCut]). [width]
 * says how wide words are. */
internal fun nameIn(name: String, shared: Int, room: Int, width: (String) -> Int): String {
    val whole = width(name)
    if (whole <= room) return name
    // As many letters as fit by what one of them takes; not all are as wide, so one fewer until it fits.
    for (letters in (name.length.toLong() * room / whole).toInt() + 1 downTo 1) {
        val cut = middleCut(name, shared, letters)
        if (cut == name || width(cut) <= room) return cut
    }
    return name
}

/** An agent's or a task's row: its name and its last words, how it goes and since when. One at rest steps back behind those with news; one that is
 * snoozed is quiet until its time, and says when that is. */
@Composable
private fun NameAndNews(page: ListPage, name: String, shared: Int = 0, copy: Boolean = false, muted: Boolean = false, pull: PullNote? = null, signal: Signal, said: Said?,
    since: Long?, until: String?) {
    val rests = signal.rests || until != null
    RowWords(ListType.name, { laid -> RowName(name, shared, if (rests) ink.muted else ink.text, laid) }, after = {
        // A copy of its own, beside those in the project's folder.
        if (copy) Glyph(G.GitBranch, tint = ink.quiet, size = 13.dp.grown())
        if (muted) Glyph(G.BellOff, tint = ink.quiet, size = 13.dp.grown())
    }, end = {
        if (pull != null || until == null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (pull != null) PullMark(pull)
            if (until == null) StatusGlyph(Status.of(signal), size = 20.dp.grown())
        }
    }, line = {
        val lines = if (largeText) 2 else 1
        if (until != null) Text(until, color = ink.muted, style = ListType.line, maxLines = lines, overflow = TextOverflow.Ellipsis)
        // Stopped with Ctrl-Z is more than at rest, and no failure.
        else if (said != null) Text(said.words(page.now), color = if (said.stopped && rests) ink.muted else lineInk(signal), style = ListType.line,
            maxLines = lines, overflow = TextOverflow.Ellipsis)
    }, age = { if (since != null && until == null) Text(agoShort(since, page.now), color = ink.quiet, style = ListType.age, maxLines = 1, softWrap = false) })
}

/** A project's heading: its tile, its name and its branch; folded, how many agents are under it and what asks most there. The arrow at its end folds
 * it, where something is under it. */
@Composable
private fun HeadingLine(page: ListPage, host: Computer, row: ProjectRow, first: Boolean, gone: Boolean) {
    val fleet = page.fleet
    val entry = row.entry
    val ws = entry.workspace
    val sum = row.sum
    val folds = row.folds && !page.searching
    val fold = { host.fold(ws.root, sum == null) }
    val name = visibleText(row.name)
    val branch = visibleText(row.branch)
    val told = listOfNotNull(name, branch.takeIf { it.isNotEmpty() }, sum?.agents?.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.list_agents, it, it) },
        sum?.signal?.takeIf { it != Signal.None }?.let { t(it.label) }).joinToString(", ")
    // Also of a computer that is away: its page opens, and it is reached meanwhile.
    val press = {
        fleet.follow(host, row.leads)
        fleet.search = ""
    }
    val sign = sum?.takeIf { it.signal != Signal.None }
    val wants = sign?.wants?.takeIf { host.interactive }
    Box(Modifier.padding(top = space(row, first))) {
        RowFrame(page, host.id + "/" + row.key, if (entry.own) "workspace-" + ws.id.ifBlank { ws.folder } else "project-" + ws.project, told,
            lit = lit(page, host, row), faded = faded(row, gone), title = true,
            state = if (folds) t(if (sum != null) R.string.home_folded else R.string.home_unfolded) else null,
            press = press, menu = headingRows(page, host, row, if (folds) fold else null), steps = stepRows(page, host, row),
            end = if (!folds) null else ({
                if (sign != null && wants != null) SignTo(page, host, sign, wants, "sign-" + ws.project)
                Box(Modifier.size(ListSize.low).clip(RoundedCornerShape(ListSize.corner))
                    .clickable(role = Role.Button) { if (page.open.key != null) page.open.close() else fold() }
                    .testTag("fold-" + ws.project).semantics { hideFromAccessibility() }.padding(end = 4.dp), contentAlignment = Alignment.CenterEnd) {
                    Glyph(if (sum != null) G.ChevronRight else G.ChevronDown, tint = ink.quiet, size = 18.dp.grown())
                }
            }),
            mark = { ProjectBadge(ws.mark.ifEmpty { letters(ws.project) }, entry.hue, size = ListSize.tile, closed = entry.closed) }) {
            RowWords(Type.title, { laid -> RowName(name, 0, if (entry.closed) ink.muted else ink.text, laid, Type.title) },
                beside = { if (branch.isNotEmpty()) Text(branch, color = ink.quiet, style = ListType.line, maxLines = 1, softWrap = false) },
                end = {
                    if (sum != null && (sum.agents > 0 || sign != null)) Row(Modifier.padding(end = 4.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (sum.agents > 0) Text(sum.agents.toString(), Modifier.background(ink.text.copy(alpha = if (ink.dark) .12f else .07f), CircleShape)
                            .padding(horizontal = 7.dp, vertical = 1.dp), color = ink.muted, style = ListType.age, maxLines = 1)
                        if (sign != null && wants == null) StatusGlyph(Status.of(sign.signal), size = 20.dp.grown())
                    }
                })
        }
    }
}

/** The sign of a folded heading, which leads to the one that [wants] the person. */
@Composable
internal fun SignTo(page: ListPage, host: Computer, sign: Sum, wants: Leads, tag: String) {
    val spoken = t(R.string.home_go_to, visibleText(sign.name))
    Box(Modifier.size(ListSize.low).clip(RoundedCornerShape(ListSize.corner))
        .clickable(role = Role.Button) { if (page.open.key != null) page.open.close() else page.fleet.follow(host, wants) }
        .testTag(tag).semantics { contentDescription = spoken }, contentAlignment = Alignment.CenterEnd) {
        StatusGlyph(Status.of(sign.signal), size = 20.dp.grown())
    }
}

/** A workspace made for a task: by its name, with what its one agent says; or its name alone, over the rows of its agents. */
@Composable
private fun TaskLine(page: ListPage, host: Computer, row: TaskRow, gone: Boolean) {
    val fleet = page.fleet
    val entry = row.entry
    val ws = entry.workspace
    val one = entry.one
    val signal = if (entry.spreads) Signal.None else entry.signal
    val mark = row.listRow()
    val until = sleeps(page, host, row)
    val said = entry.line.takeIf { entry.says }
    val since = entry.since.takeIf { entry.says }
    val muted = mark != null && host.board.muted(mark)
    val pull = host.board.pull(ws.id)
    val name = visibleText(entry.name)
    val press = {
        if (page.leads(host)) {
            val term = fleet.search.trim()
            val hit = if (term.isEmpty()) null else host.projects.matchingTabs(ws, term).mapNotNull(host.sessions::get).firstOrNull()
            if (hit != null) {
                fleet.show(host, hit.id)
                hit.documents.firstOrNull { it.path.contains(term, true) }?.select()
            } else fleet.follow(host, row.leads(host.projects.destination(ws)?.id))
            fleet.search = ""
        }
    }
    RowFrame(page, host.id + "/" + row.key, "workspace-" + ws.id.ifBlank { ws.folder },
        told(name, one?.made, pull, muted, signal, until ?: said?.words(page.now).orEmpty(), since.takeIf { until == null }, page.now),
        high = if (one != null || entry.says) ListSize.tall else ListSize.low, lit = lit(page, host, row), faded = faded(row, gone), press = press,
        menu = taskRows(page, host, row), asks = snoozes(page, host, mark), steps = stepRows(page, host, row), swipe = swipe(page, host, row), end = restore(host, row, page.searching),
        mark = { if (one != null) MakerMark(one.maker, ListSize.mark, ink.muted) else Glyph(G.GitBranch, tint = ink.muted, size = ListSize.mark) }) {
        NameAndNews(page, name, copy = row.copy, muted = muted, pull = pull, signal = signal, said = said, since = since, until = until)
    }
}

/** An agent in a tab: its mark, its name, how it goes, what it says and since when. */
@Composable
private fun AgentLine(page: ListPage, host: Computer, row: AgentRow, gone: Boolean) {
    val agent = row.agent
    // One in a project's own folder is put away and muted by itself, one of a task with that.
    val mark = row.listRow()?.takeIf { row.entry.own }
    val until = sleeps(page, host, row)
    val muted = mark != null && host.board.muted(mark)
    RowFrame(page, host.id + "/" + row.key, "agent-row-${agent.terminal}",
        told(agent.name, agent.made, null, muted, agent.signal, until ?: agent.line.words(page.now), agent.since.takeIf { until == null }, page.now),
        high = ListSize.tall, depth = row.depth, lit = lit(page, host, row), faded = faded(row, gone), press = { page.show(host, agent.terminal) },
        menu = tabRows(page, host, agent.terminal, mark, row.put), asks = snoozes(page, host, mark), steps = stepRows(page, host, row),
        swipe = if (mark == null) null else swipe(page, host, row),
        mark = { MakerMark(agent.maker, ListSize.mark, ink.muted) }) {
        NameAndNews(page, agent.name, agent.shared, muted = muted, signal = agent.signal, said = agent.line, since = agent.since, until = until)
    }
}

/** A Helper at work, in a slim row under the agent that opened it: its name and what it says on one line. */
@Composable
private fun HelperLine(page: ListPage, host: Computer, row: HelperRow, gone: Boolean) {
    val helper = row.helper
    val line = helper.line.words(page.now)
    RowFrame(page, host.id + "/" + row.key, "helper-${helper.terminal}", told(helper.name, helper.made, null, false, helper.signal, line, null, page.now),
        high = ListSize.helper, depth = row.depth, lit = lit(page, host, row), faded = faded(row, gone), rule = true, press = { page.show(host, helper.terminal) },
        menu = tabRows(page, host, helper.terminal, null, null), mark = { MakerMark(helper.maker, 15.dp, ink.muted) }) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            NameAndLine(Modifier.weight(1f)) {
                Text(helper.name, color = if (helper.signal.rests) ink.muted else ink.text, style = ListType.line.copy(fontWeight = FontWeight.Medium),
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(line, color = lineInk(helper.signal), style = ListType.line, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // In the middle of the column in which the agents' signs stand above it.
            Box(Modifier.padding(start = ListSize.apart).width(20.dp.grown()), contentAlignment = Alignment.Center) {
                StatusGlyph(Status.of(helper.signal), size = 16.dp.grown())
            }
        }
    }
}

/** A Helper's name and what it says, on one line. A conversation's name can fill it: what its agent says keeps the room it takes, as far as a bit less
 * than half. */
@Composable
private fun NameAndLine(modifier: Modifier, content: @Composable () -> Unit) = Layout(content, modifier) { (name, line), space ->
    val gap = 9.dp.roundToPx()
    val says = line.maxIntrinsicWidth(space.maxHeight).let { if (it == 0) 0 else it + gap }
    val called = name.measure(space.copy(minWidth = 0, maxWidth = maxOf(space.maxWidth - says, space.maxWidth * 11 / 20)))
    val said = line.measure(space.copy(minWidth = 0, maxWidth = (space.maxWidth - called.width - gap).coerceAtLeast(0)))
    val height = maxOf(called.height, said.height, space.minHeight)
    layout(space.maxWidth, height) {
        called.placeRelative(0, (height - called.height) / 2)
        said.placeRelative(called.width + gap, (height - said.height) / 2)
    }
}

/** A workspace on its way: "Starting…" with a turning ring, or why it was not made, last in its project. A tap on one that failed opens the sheet again
 * as it was. */
@Composable
private fun StartLine(page: ListPage, host: Computer, row: StartRow) {
    val start = row.start
    val failed = start.failure
    val name = visibleText(start.name)
    val line = failed?.let { saidSentences(it) } ?: t(R.string.start_starting)
    val dismiss = { dismiss(page.fleet, start) }
    RowFrame(page, host.id + "/" + row.key, "start-row", "$name, $line", high = ListSize.tall, lit = lit(page, host, row), press = { page.fleet.follow(host, Leads.Work(start)) },
        menu = if (failed == null) null else ({ startRows(page.fleet, start, dismiss) }),
        swipe = if (failed == null) null else ({ RowSwipe(null, listOf(SwipeAct(R.string.start_dismiss, G.X, SwipeGround.quiet, "swipe-dismiss", dismiss))) }),
        mark = { Glyph(G.GitBranch, tint = ink.muted, size = ListSize.mark) }) {
        Box(Modifier.padding(vertical = 6.dp)) {
            RowWords(ListType.name, { laid -> RowName(name, 0, ink.text, laid) },
                end = { if (failed != null) StatusGlyph(Status.Failed, size = 20.dp.grown()) else TurningRing(size = 20.dp.grown()) },
                line = {
                    Text(line, color = if (failed != null) ink.danger else ink.muted, style = ListType.line, maxLines = if (failed != null) 3 else 1,
                        overflow = TextOverflow.Ellipsis)
                })
        }
    }
}

/** A shell of a computer without Moonship, by the name of its tab. */
@Composable
private fun ShellLine(page: ListPage, host: Computer, row: ShellRow, gone: Boolean) =
    RowFrame(page, host.id + "/" + row.key, "shell-row-${row.terminal}", told(row.name, null, null, false, row.signal, "", null, page.now), lit = lit(page, host, row),
        faded = if (gone) AWAY else 1f, press = { page.show(host, row.terminal) }, menu = tabRows(page, host, row.terminal, null, null),
        mark = { Glyph(G.SquareTerminal, tint = ink.muted, size = ListSize.mark) }) {
        RowWords(ListType.name, { laid -> RowName(row.name, 0, ink.text, laid) }, end = { StatusGlyph(Status.of(row.signal), size = 20.dp.grown()) })
    }

/** "Snoozed 2" or "Done 3" at a project's foot, and "Archived 3" at the end of the list: a press shows them there, or folds them away again. */
@Composable
private fun AwayLine(page: ListPage, host: Computer, row: AwayRow) {
    val (sign, name) = when (row.kind) {
        "done" -> G.CircleCheck to R.string.home_done
        ARCHIVED -> G.Archive to R.string.home_archived
        else -> G.Clock3 to R.string.home_snoozed
    }
    val words = t(name)
    // That of the whole computer stands apart from its last project.
    Box(Modifier.padding(top = space(row, first = false))) {
        RowFrame(page, host.id + "/" + row.key, "away-${row.kind}", "$words, ${row.count}", state = t(if (row.open) R.string.home_unfolded else R.string.home_folded),
            press = { host.board.open[row.key] = !row.open }, mark = { Glyph(sign, tint = ink.muted, size = 17.dp) }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(words, color = ink.muted, style = ListType.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(row.count.toString(), color = ink.quiet, style = ListType.line.copy(fontFeatureSettings = "tnum"), maxLines = 1)
                Spacer(Modifier.weight(1f))
                Glyph(if (row.open) G.ChevronDown else G.ChevronRight, tint = ink.quiet, size = 18.dp.grown())
            }
        }
    }
}

/** A conversation the search found that has no row: its title over whose it is and where, and whether it is open or runs elsewhere, or how long ago it was
 * used. On its project's own page, where no [project] is named, it has one line. A press goes on with it, and does what is to be done [first]. */
@Composable
internal fun TalkLine(page: ListPage, host: Computer, talk: Conversation, project: String?, first: () -> Unit = {}, refused: (ResumeNote) -> Unit) {
    val title = visibleText(talk.title)
    val about = listOfNotNull(talk.label, project?.let(::visibleText)).joinToString(" · ")
    TalkFrame(page, host, talk, "resume-row-${talk.id}", title, about, two = project != null, first, refused) { laid -> RowName(title, 0, if (talk.elsewhere) ink.muted else ink.text, laid) }
}

/** A message in which words were found, the [at]th of its conversation: its line with the words underlined, and under it whose it is and in which conversation,
 * with which a press goes on. */
@Composable
internal fun SaidLine(page: ListPage, host: Computer, talk: Conversation, said: SaidMessage, at: Int, refused: (ResumeNote) -> Unit) {
    val line = visibleText(said.line)
    // The dot stays with the agent where large words need two lines.
    val about = (if (said.you) t(R.string.said_you) else talk.label) + "\u00a0· " + visibleText(talk.title)
    TalkFrame(page, host, talk, "said-row-${talk.id}-$at", line, about, two = true, refused = refused, room = 6.dp) { laid ->
        Underlined(remember(said) { said.copy(line = line).shown() }, if (talk.elsewhere) ink.muted else ink.text, laid)
    }
}

/** A row that goes on with [talk]: its agent's mark, its [name] over what it is [about] where it has [two] lines, and at its end how it stands or since when.
 * [room] is over and under the words of one whose name may take several lines. */
@Composable
private fun TalkFrame(page: ListPage, host: Computer, talk: Conversation, tag: String, told: String, about: String, two: Boolean, first: () -> Unit = {},
    refused: (ResumeNote) -> Unit, room: Dp = 0.dp, name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit) {
    val book = host.conversations
    val opening = book.opening
    val mine = opening != null && opening.agent == talk.agent && opening.id == talk.id
    val (since, spoken) = when {
        talk.terminal != null -> t(R.string.resume_open) to t(R.string.resume_open_said)
        talk.elsewhere -> t(R.string.resume_running) to t(R.string.resume_running_said)
        else -> agoShort(talk.used / 1000, page.now) to agoSpoken(talk.used / 1000, page.now).orEmpty()
    }
    val ways = talk.offers
    fun go(chat: Boolean? = null) {
        first()
        book.press(page.fleet, talk, chat, refused)
    }
    val age = @Composable { if (!mine) Text(since, color = if (talk.terminal != null) Brand.word else ink.quiet, style = ListType.age, maxLines = 1, softWrap = false) }
    RowFrame(page, "talk/" + host.id + "/" + talk.agent + "/" + tag, tag, listOf(told, about, spoken).joinToString(", "),
        high = if (two) ListSize.tall else ListSize.low, press = if (opening != null) null else ({ go() }),
        menu = if (opening != null || ways.isEmpty()) null else ({
            group {
                for (chat in ways) item(t(if (chat) R.string.home_resume_chat else R.string.home_resume_terminal), if (chat) G.MessagesSquare else G.SquareTerminal,
                    if (chat) "resume-as-chat" else "resume-in-terminal") { go(chat) }
            }
        }), mark = { AgentMark(talk.agent, ListSize.mark, ink.muted) }) {
        Box(Modifier.padding(vertical = room)) {
            RowWords(ListType.name, name,
                end = { if (mine) TurningRing(Modifier.tagged("resume-opening"), size = 20.dp.grown(), tint = ink.muted) else if (!two) age() },
                line = { if (two) Text(about, color = ink.muted, style = ListType.line, maxLines = if (largeText) 2 else 1, overflow = TextOverflow.Ellipsis) },
                age = { if (two) age() })
        }
    }
}

/** A line of up to two rows, or four of large words, with a line in the brand's blue under the words looked for. */
@Composable
private fun Underlined(said: SaidMessage, color: Color, laid: (TextLayoutResult) -> Unit) {
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val blue = Brand.blue
    Text(said.line, Modifier.drawBehind {
        val text = layout?.takeIf { it.layoutInput.text.text == said.line } ?: return@drawBehind
        for (spot in said.spots) for (row in text.getLineForOffset(spot.first)..text.getLineForOffset(spot.last)) {
            val from = maxOf(spot.first, text.getLineStart(row))
            val to = minOf(spot.last, text.getLineEnd(row, visibleEnd = true) - 1)
            if (to < from) continue
            val ends = listOf(text.getBoundingBox(from), text.getBoundingBox(to))
            val y = text.getLineBaseline(row) + 3.dp.toPx()
            drawLine(blue, Offset(ends.minOf { it.left }, y), Offset(ends.maxOf { it.right }, y), 1.5.dp.toPx())
        }
    }, color = color, style = ListType.name, maxLines = if (largeText) 4 else 2, overflow = TextOverflow.Ellipsis, onTextLayout = {
        layout = it
        laid(it)
    })
}

/** An archived row that is looked at brings its own way back, in words. */
private fun restore(host: Computer, row: TaskRow, searching: Boolean): (@Composable () -> Unit)? {
    if (row.put != ListMark.Put.Archived) return null
    val mark = row.listRow() ?: return null
    // Among what a search found it only says why it is not in the list.
    if (searching || !host.board.able) return { Glyph(G.Archive, Modifier.padding(horizontal = 12.dp), tint = ink.quiet, size = 18.dp.grown()) }
    return {
        Box(Modifier.heightIn(min = ListSize.low).clip(RoundedCornerShape(ListSize.corner)).clickable(role = Role.Button) { host.board.restore(mark) }
            .testTag("restore-${mark.word}").padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
            Text(t(R.string.list_restore), color = Brand.word, style = Type.heading, maxLines = 1, softWrap = false)
        }
    }
}

/** How much is still seen of the rows of a computer that is away, and of one that was put away. */
internal const val AWAY = .6f
private const val PUT = .7f

internal fun faded(row: Row, gone: Boolean) = if (gone) AWAY else if (row.put != null || row.archived) PUT else 1f

private fun ListPage.leads(host: Computer) = host.leads(connect)

private fun ListPage.show(host: Computer, terminal: Int) {
    if (!leads(host)) return
    fleet.show(host, terminal)
    fleet.search = ""
}

/** "Snoozed until 18:00", in place of what a row that sleeps had to say. */
@Composable
private fun sleeps(page: ListPage, host: Computer, row: Row): String? {
    if (row.put != ListMark.Put.Snoozed) return null
    val until = row.listRow()?.let(host.board::mark)?.until ?: return null
    return t(R.string.home_until, page.at(until))
}

/** Since when, short: "now", "4m", "2h". */
@Composable
internal fun agoShort(since: Long, clock: Long): String {
    val (unit, count) = ago(clock, since * 1000)
    return if (unit == Ago.Now) t(unit.words) else t(unit.words, count)
}

/** Since when, as TalkBack reads it: "4 minutes". */
@Composable
internal fun agoSpoken(since: Long?, clock: Long): String? {
    since ?: return null
    val (unit, count) = ago(clock, since * 1000)
    val n = count.toInt()
    return when (unit) {
        Ago.Now -> t(R.string.ago_now)
        Ago.Minutes -> pluralStringResource(R.plurals.list_minutes, n, n)
        Ago.Hours -> pluralStringResource(R.plurals.list_hours, n, n)
        Ago.Days -> pluralStringResource(R.plurals.list_days, n, n)
        Ago.Weeks -> pluralStringResource(R.plurals.list_weeks, n, n)
        Ago.Years -> pluralStringResource(R.plurals.list_years, n, n)
    }
}

@Composable
internal fun Said.words(clock: Long) = when {
    plan != null -> planWords(plan, clock)
    word != 0 -> t(word)
    sleep == Sleep.Asleep -> if (text.isEmpty()) t(R.string.sleep_asleep) else t(R.string.sleep_last, text)
    sleep == Sleep.Waking -> t(R.string.sleep_waking)
    sleep == Sleep.NotWoken -> t(R.string.sleep_not_woken, said(text))
    stopped -> said(text)
    else -> text
}

/** A row read as one: its name, its agent, its pull request, how it goes, what it says, since when. */
@Composable
private fun told(name: String, maker: String?, pull: PullNote?, muted: Boolean, signal: Signal, line: String, since: Long?, clock: Long): String {
    val state = signal.takeIf { it != Signal.None }?.let { t(it.label) }
    return listOfNotNull(name, maker?.takeIf { it != name }, if (muted) t(R.string.list_muted_mark) else null, pull?.said(),
        // The line of one that sleeps or wakes begins with that word.
        state?.takeUnless { line.startsWith(it) }, line.takeIf { it.isNotEmpty() && it != maker }, agoSpoken(since, clock)).joinToString(", ")
}

@Composable
internal fun lineInk(signal: Signal) = when (signal) {
    Signal.Waiting, Signal.PlanNeedsYou -> ink.warning
    Signal.Failed -> ink.danger
    Signal.None, Signal.Asleep -> ink.quiet
    else -> ink.muted
}

/** Goes where a press in the list of [host] leads. */
internal fun Fleet.follow(host: Computer, leads: Leads) = when (leads) {
    is Leads.Tab -> show(host, leads.terminal)
    is Leads.Work -> open(leads.start)
    is Leads.Page -> if (leads.folder) openFolder(host, leads.of) else openProject(host, leads.of)
}

/** Whether a row is of what is open beside the list: an agent's or a Helper's row stands for itself, its workspace's for any other Terminal there, a folded
 * project's for all in it (the window's `in_front`), a folded group's for what has no row in sight. While new work is written it is what that is for. */
internal fun lit(page: ListPage, host: Computer, row: Row): Boolean {
    if (!page.beside) return false
    if (row is GroupRow) return row.sum != null && page.fleet.project(host) in row.roots && row.sight.none { lit(page, host, it) }
    page.fleet.newWork?.let { return it.lights(host, row) }
    if (page.fleet.selected !== host) return false
    val focus = host.selected ?: return false
    val shown = host.projects.active
    fun of(ws: WorkspaceInfo) = shown != null && shown.id == ws.id && shown.folder == ws.folder
    return when (row) {
        is ShellRow -> row.terminal == focus
        is HelperRow -> row.helper.terminal == focus
        is AgentRow -> row.agent.terminal == focus
        is ProjectRow -> if (row.sum != null) shown?.root == row.entry.workspace.root else row.entry.own && !row.entry.hasRow(focus) && of(row.entry.workspace)
        is TaskRow -> !row.entry.hasRow(focus) && of(row.entry.workspace)
        is GroupRow, is StartRow, is AwayRow -> false
    }
}

/** The project of [host] that is open beside the list, or that new work is written for there, by its folder. */
private fun Fleet.project(host: Computer): String? {
    val work = newWork ?: return if (selected === host) host.projects.active?.root else null
    if (work.draft.computer != host.id) return null
    return (work.sent ?: work.draft.start)?.order?.source?.root ?: work.draft.source?.root
}

/** The project the work is for, or the row whose folder is chosen for it; once it was sent, its own. */
private fun NewWork.lights(host: Computer, row: Row): Boolean {
    val start = sent ?: draft.start
    if (row is StartRow) return row.start === start
    val source = draft.source
    if (start != null || source == null || draft.computer != host.id) return false
    val work = if (draft.place == StartPlace.Row) draft.row?.id else null
    return when (row) {
        is ProjectRow -> row.entry.workspace.root == source.root && (work == null || row.sum != null)
        is TaskRow -> work != null && row.entry.workspace.id == work
        else -> false
    }
}
