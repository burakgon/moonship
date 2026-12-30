package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Placeable
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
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
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.SaidMessage
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.coming
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Plane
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
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/** The measures of the list, the same on a phone's own page and beside the work: a column for the tile of a project, then its name; a step further in the same for what is in it, its
 * mark and its name; and at the end of a row how it goes and since when. */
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
    /** A row of two lines, and one of a Helper; any other is as high as a finger needs it. And what one more line adds. */
    val tall = 56.dp
    val low = 48.dp
    val under = 19.dp
    /** Over an open project, and between one and those that are shut. */
    val between = 14.dp
    val corner = 12.dp
    /** How much further in stands what is in a project, and a step more what belongs to a row: its mark begins where the name over it does. In a list that is no wider than [narrow],
     * and in large words, the names need that room: the mark begins where the tile over it ends. */
    val step = marks + gap - (marks - mark) / 2
    val least = (tile + mark) / 2
    val narrow = 340.dp
    /** Of a computer's name beside its project's there is to be seen at least this much. A branch's is there only where all of it is, or this much: with less nobody could read it. In
     * large words that is as many letters. */
    val computer = 62.dp
    val branch = 64.dp
    /** The sign at the end of a row, and what is between that and since when. */
    val sign = 20.dp
    val beside = 9.dp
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
    /** How much further in a row stands than what it is in. */
    val step: Dp = ListSize.step,
)

/** The step of the list that stands [beside] the work, or has the window. */
@Composable
internal fun listStep(beside: Boolean): Dp {
    val window = LocalWindowInfo.current.containerSize.width
    val wide = if (beside) LocalFrame.current.list else with(LocalDensity.current) { window.toDp() }
    return if (largeText || wide <= ListSize.narrow) ListSize.least else ListSize.step
}

/** The space over a [row], by which an open project stands apart from what is over it, and the shut ones from an open one: [above] is the row there. */
internal fun space(row: Row, above: Row?): Dp = when {
    above == null -> 0.dp
    row is AwayRow -> if (row.kind == ARCHIVED) ListSize.between / 2 else 0.dp
    row is ProjectRow && row.open != true -> if (above.shut || above is AwayRow && above.kind == ARCHIVED) 0.dp else ListSize.between
    row is ProjectRow || row is ComingRow -> ListSize.between
    else -> 0.dp
}

private val Row.shut get() = this is ProjectRow && open != true

/** One row of the list, of the computer [host]; what is over it is [above]. [gone] is whether that computer is away: its rows then say what was, and a press reaches for it as
 * well. */
@Composable
internal fun ListLine(page: ListPage, host: Computer, row: Row, above: Row?, gone: Boolean) = Box(Modifier.padding(top = space(row, above))) {
    when (row) {
        is ProjectRow -> HeadingLine(page, host, row, gone)
        is ComingRow -> ComingLine(page, host, row, gone)
        is TaskRow -> TaskLine(page, host, row, gone)
        is AgentRow -> AgentLine(page, host, row, gone)
        is HelperRow -> HelperLine(page, host, row, gone)
        is FolderRow -> FolderLine(page, host, row, gone)
        is StartRow -> StartLine(page, host, row)
        is OlderRow -> OlderLine(page, row, gone)
        is ShellRow -> ShellLine(page, host, row, gone)
        is AwayRow -> AwayLine(page, host, row)
    }
}

/** What stands in a row's frame, in this list and in the Inbox: a [mark] in the column of those, then its [words]. A press, a long press with the
 * row's [menu], a [swipe] and TalkBack all find the same things to do. [asks] is the part of the menu that a swipe goes to by itself: until when it
 * is snoozed. One that lies on a [plane] of its own has it as wide as the others' faces. */
@Composable
internal fun RowFrame(page: ListPage, key: String, tag: String, told: String, high: Dp = ListSize.low, depth: Int = 0, lit: Boolean = false, faded: Float = 1f,
    title: Boolean = false, state: String? = null, plane: Color? = null, gap: Dp = ListSize.gap, press: (() -> Unit)?, menu: (MenuRows.() -> Unit)? = null,
    asks: (MenuRows.() -> Unit)? = null, swipe: ((ask: () -> Unit) -> RowSwipe)? = null, end: (@Composable () -> Unit)? = null,
    mark: @Composable () -> Unit = {}, words: @Composable () -> Unit) {
    var shown by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    fun raise(ask: Boolean) {
        asking = ask
        shown = true
    }
    val resources = LocalResources.current
    Swipeable(key, swipe?.invoke { raise(true) }, page.open) {
        Box(Modifier.padding(horizontal = ListSize.outside)) {
            Row(Modifier.fillMaxWidth().then(if (plane == null) Modifier else Modifier.background(plane, RoundedCornerShape(ListSize.corner)))
                .face(lit || shown, ListSize.corner, card = plane != null).alpha(faded), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).heightIn(min = high).testTag(tag)
                    // Held, it has the look of that: how a finger came down on it is not to be seen any more.
                    .combinedClickable(null, if (shown) null else LocalIndication.current, enabled = press != null || menu != null, role = Role.Button,
                        onLongClick = if (menu == null) null else ({ raise(false) }),
                        // What was swiped aside goes back first, wherever the finger comes down.
                        onClick = { if (page.open.key != null) page.open.close() else press?.invoke() })
                    .clearAndSetSemantics {
                        contentDescription = told
                        if (title) heading()
                        if (state != null) stateDescription = state
                        if (press != null || menu != null) role = Role.Button
                        if (lit) selected = true
                        if (menu != null) customActions = MenuRows { words, values -> resources.getString(words, *values) }.apply(menu).groups.flatMap { it.rows }
                            .flatMap { it.actions }.filter { it.enabled }.map { row -> CustomAccessibilityAction(row.words) { if (row.opens != null) raise(true) else row.run(); true } }
                    }
                    // The room before one that stands further in is its own: a press there is for it.
                    .padding(start = ListSize.inside + page.step * depth, end = if (end == null) ListSize.inside else 0.dp),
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

/** Where what is seen of a name ends, and the middle of that line: one that is cut leaves some of its room. */
private class NameEnd {
    private var x = 0
    var middle = 0
        private set

    fun laid(name: TextLayoutResult) {
        val last = name.lineCount - 1
        x = ceil(name.getLineRight(last) - name.getLineLeft(last)).toInt()
        middle = ((name.getLineTop(last) + name.getLineBottom(last)) / 2).roundToInt()
    }

    fun of(name: Placeable) = minOf(name.width, x)
}

/** The words of a row in their columns: the [name] with how it goes at the end of its line ([end]), and under it what was said with since
 * when ([age]). Where nothing is said the name stands in the middle, beside the row's mark; a [line] without words keeps its room there, so
 * that the row does not grow with the first ones. Right [before] and [after] the name stands what marks it, which keeps its room; [beside] is
 * there only where the name leaves room for all of it. A row that [holds] it always shows it: the name gives way to it there, down to a bit
 * more than half of the line. [style] is the name's. */
@Composable
internal fun RowWords(style: TextStyle, name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit, before: @Composable () -> Unit = {}, after: @Composable () -> Unit = {},
    beside: @Composable () -> Unit = {}, holds: Boolean = false, end: @Composable () -> Unit = {}, line: @Composable () -> Unit = {}, age: @Composable () -> Unit = {}) {
    val seen = remember { NameEnd() }
    val least = ListSize.end.grown()
    val large = largeText
    Layout(contents = listOf({ name(seen::laid) }, after, beside, end, line, age, before)) { parts, space ->
        val whole = Constraints()
        val ends = parts[3].map { it.measure(whole) }
        val since = parts[5].map { it.measure(whole) }
        val column = maxOf(least.roundToPx(), since.maxOfOrNull { it.width } ?: 0)
        val apart = ListSize.apart.roundToPx()
        val between = 6.dp.roundToPx()
        val marks = parts[1].map { it.measure(whole) }
        val lead = parts[6].firstOrNull()?.measure(whole)
        val from = if (lead == null) 0 else lead.width + between
        val room = space.maxWidth - maxOf(column, ends.maxOfOrNull { it.width } ?: 0) - apart
        val next = parts[2].firstOrNull()
        val off = if (holds) between else apart
        val wants = if (next == null) 0 else off + next.maxIntrinsicWidth(Constraints.Infinity)
        val most = if (holds) maxOf(room - wants, room * 11 / 20) else room
        val called = parts[0].first().measure(Constraints(maxWidth = (most - from - marks.sumOf { it.width + between }).coerceAtLeast(0)))
        val used = from + seen.of(called) + marks.sumOf { it.width + between }
        val aside = next?.takeIf { holds || used + wants <= room }?.measure(Constraints(maxWidth = (room - used - off).coerceAtLeast(0)))
        val said = parts[4].map { it.measure(Constraints(maxWidth = (space.maxWidth - column - apart).coerceAtLeast(0))) }
        val free = if (large) 6.dp.roundToPx() else 0
        val high = called.height + maxOf(said.maxOfOrNull { it.height } ?: 0, since.maxOfOrNull { it.height } ?: 0)
        val says = said.any { it.width > 0 }
        val top = if (says) free else free + (high - called.height) / 2
        // Its sign stands over since when, or beside the name.
        val over = if (says || since.isNotEmpty()) free else top
        layout(space.maxWidth, high + free * 2) {
            lead?.placeRelative(0, top + seen.middle - lead.height / 2)
            called.placeRelative(from, top)
            var x = from + seen.of(called)
            for (mark in marks) {
                x += between
                mark.placeRelative(x, top + seen.middle - mark.height / 2)
                x += mark.width
            }
            aside?.placeRelative(x + off, top + called[FirstBaseline] - aside[FirstBaseline])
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

/** A project: its tile, its name with a pin where it is pinned, the computer it is on where the list has several, and the branch of its own folder where that is not the usual one.
 * Open it is bright, with the pull request of that folder at its end; shut it says how many are in it and when the person last wrote there, or by a sign what asks most of all. The name
 * leads into it, and the tile opens and shuts its drawer. */
@Composable
private fun HeadingLine(page: ListPage, host: Computer, row: ProjectRow, gone: Boolean) {
    val fleet = page.fleet
    val block = row.block
    val sum = row.sum
    val open = row.open == true
    val folds = row.open != null && !page.searching
    val turn = { turn(fleet, row) }
    val name = visibleText(block.name)
    val branch = visibleText(row.branch)
    val pull = row.pulls?.let(host.board::pull)
    val sign = sum?.takeIf { it.signal != Signal.None }
    val wants = sign?.wants?.takeIf { host.interactive }
    val computer = row.on?.let { block.stock.name }
    val told = listOfNotNull(name, if (block.pinned) t(R.string.list_pinned) else null, computer?.let { t(R.string.list_on, it) }, if (row.on != null && gone) t(host.awayWord) else null,
        branch.takeIf { it.isNotEmpty() }?.let { t(R.string.list_branch, it) }, pull?.said(),
        sum?.count?.takeIf { it > 1 }?.let { pluralStringResource(R.plurals.list_inside, it, it) }, sign?.let { t(it.signal.label) }, agoSpoken(row.since, page.now)).joinToString(", ")
    // Also of a computer that is away: its page opens, and it is reached meanwhile.
    val press = {
        if (row.open == false && !page.searching && !block.archived) fleet.list.open(block)
        when (val leads = row.leads) {
            null -> Unit
            is Leads.Tab -> page.show(host, leads.terminal)
            else -> {
                fleet.follow(host, leads)
                fleet.search = ""
            }
        }
    }
    Box {
        RowFrame(page, row.id, "project-" + block.name, told, lit = lit(page, host, row), faded = faded(row, gone), title = true,
            state = if (folds) t(if (open) R.string.home_unfolded else R.string.home_folded) else null, press = press, menu = headingRows(page, host, row, if (folds) turn else null),
            end = if (sign == null || wants == null) null else ({ SignTo(page, host, sign, wants, "sign-" + block.name) }), mark = { Tile(block, open || page.searching) }) {
            HeadingWords({ laid -> RowName(name, 0, if (open) ink.text else ink.muted, laid, if (open) Type.title else ListType.name) }, block.pinned,
                computer?.let { { OnComputer(it, lost = gone) } }, if (branch.isEmpty()) null else ({ OnBranch(branch) })) {
                if (pull != null) PullNumber(pull)
                if (sum != null && sum.count > 1) Count(sum.count)
                if (sign != null) { if (wants == null) StatusGlyph(Status.of(sign.signal), size = ListSize.sign.grown()) } else row.since?.let { Since(it, page.now) }
            }
        }
        // It lies over the tile, as wide as the column of that.
        if (folds) Box(Modifier.width(ListSize.words).height(ListSize.low).clip(RoundedCornerShape(ListSize.corner))
            .clickable(role = Role.Button) { if (page.open.key != null) page.open.close() else turn() }.testTag("fold-" + block.name).semantics { hideFromAccessibility() })
    }
}

/** Opens the drawer of a project, or shuts it. One that was archived has none in the order: it is open for as long as the person looks through those. */
private fun turn(fleet: Fleet, row: ProjectRow) {
    val list = fleet.list
    if (row.block.archived) list.feet[ARCHIVED + "/" + row.block.key] = row.open != true
    else if (row.open == true) list.shut(row.block) else list.open(row.block)
}

/** The tile of a project, a little fainter while it is shut; what is in no project has the screen of its computer there. */
@Composable
private fun Tile(block: Block, open: Boolean) = Box(Modifier.alpha(if (open) 1f else .8f)) {
    if (block.root.isEmpty()) Box(Modifier.size(ListSize.tile).background(Plane.field, RoundedCornerShape(ListSize.tile * .28f)), contentAlignment = Alignment.Center) {
        Glyph(G.Monitor, tint = ink.muted, size = 15.dp)
    } else ProjectBadge(block.workspace?.mark?.ifEmpty { null } ?: letters(block.name), block.hue, size = ListSize.tile)
}

/** The computer of a project: a small screen, crossed while it does not answer, and its name, cut in its middle. */
@Composable
private fun OnComputer(name: String, lost: Boolean) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
    val line = ink.muted
    Glyph(G.Monitor, if (!lost) Modifier else Modifier.graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen).drawWithContent {
        drawContent()
        val unit = size.minDimension / 16
        drawLine(Color.Black, Offset(2 * unit, 1.2f * unit), Offset(14.6f * unit, 14.4f * unit), 4 * unit, blendMode = BlendMode.Clear)
        drawLine(line, Offset(1.6f * unit, 1.4f * unit), Offset(14.2f * unit, 14.6f * unit), 1.5f * unit, StrokeCap.Round)
    }, tint = ink.quiet, size = 15.dp.grown())
    Text(name, color = ink.quiet, style = ListType.line, maxLines = 1, softWrap = false, overflow = TextOverflow.MiddleEllipsis)
}

/** A branch, of a project's own folder beside its name or of a piece of work under that: its mark, unless the row has that for its own, and its name, cut in its middle. */
@Composable
private fun OnBranch(name: String, marked: Boolean = true) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
    if (marked) Glyph(G.GitBranch, tint = ink.quiet, size = 13.dp.grown())
    Text(name, color = ink.quiet, style = ListType.line, maxLines = 1, softWrap = false, overflow = TextOverflow.MiddleEllipsis)
}

/** Why something stands over others that were written in later. */
@Composable
private fun PinMark() = Glyph(G.Pin, tint = ink.quiet, size = 14.dp.grown())

/** Words wait in its field that were not sent. */
@Composable
private fun DraftMark() = Glyph(G.Pencil, tint = ink.quiet, size = 14.dp.grown())

/** What stands at the head of a row and says what it is: quiet while the row [rests], and a step stronger else. An agent in another account than the one new work
 * starts with has the colour of that. */
@Composable
private fun RowHead(mark: RowMark?, rests: Boolean) {
    val tint = if (rests) ink.quiet else ink.muted
    when (mark) {
        is RowMark.Talk -> {
            val own = mark.hue?.let { profileInk(AgentProfile.COLOURS[it], ink.dark) } ?: tint
            if (mark.agent == null) MakerMark(null, ListSize.mark, own) else AgentMark(mark.agent, ListSize.mark, own)
        }
        RowMark.Branch -> Glyph(G.GitBranch, tint = tint, size = ListSize.mark)
        RowMark.Shell -> Glyph(G.SquareTerminal, tint = tint, size = ListSize.mark)
        null -> {}
    }
}

/** How many are in a drawer. */
@Composable
private fun Count(count: Int) = Text(count.toString(), Modifier.background(ink.text.copy(alpha = if (ink.dark) .12f else .07f), CircleShape).padding(horizontal = 7.dp, vertical = 2.dp),
    color = ink.muted, style = ListType.age, maxLines = 1)

@Composable
private fun Since(second: Long, now: Long) = Text(agoShort(second, now), color = ink.quiet, style = ListType.age, maxLines = 1, softWrap = false)

/** What a project's row says, in one line: its [name], right behind that the pin of one that is [pinned], after it the [computer] it is on and its [branch], and at the [end] what
 * stands there. The name is whole for as long as there is something to be seen of the computer's ([ListSize.computer]), and gives way then; the branch has what room is left, where that
 * is enough to read it ([ListSize.branch]). In large words those two stand under the name. */
@Composable
private fun HeadingWords(name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit, pinned: Boolean, computer: (@Composable () -> Unit)?, branch: (@Composable () -> Unit)?,
    end: @Composable () -> Unit) {
    val seen = remember { NameEnd() }
    val large = largeText
    // Its mark, and as much of its name.
    val tells = 13.dp.grown() + 4.dp + ListSize.branch * LocalDensity.current.fontScale
    Layout(contents = listOf({ name(seen::laid) }, computer ?: {}, branch ?: {}, { Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) { end() } },
        { if (pinned) PinMark() })) { parts, space ->
        val whole = Constraints()
        val gap = ListSize.gap.roundToPx()
        val ends = parts[3].first().measure(whole)
        val room = (space.maxWidth - if (ends.width == 0) 0 else ends.width + ListSize.apart.roundToPx()).coerceAtLeast(0)
        val on = parts[1].firstOrNull()
        val wants = on?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        val least = if (on == null || large) 0 else gap + minOf(wants, (ListSize.computer + 20.dp).roundToPx())
        val pin = parts[4].firstOrNull()?.measure(whole)
        val behind = 6.dp.roundToPx()
        val held = if (pin == null) 0 else behind + pin.width
        val called = parts[0].first().measure(Constraints(maxWidth = (room - least - held).coerceAtLeast(0)))
        val before = if (large) 0 else seen.of(called) + held + gap
        val free = if (large) space.maxWidth else room
        val beside = on?.measure(Constraints(maxWidth = (free - before).coerceAtLeast(0)))
        val used = before + if (beside == null) 0 else beside.width + gap
        val aside = parts[2].firstOrNull()?.takeIf { free - used >= minOf(it.maxIntrinsicWidth(Constraints.Infinity), tells.roundToPx()) }
            ?.measure(Constraints(maxWidth = free - used))
        val under = if (large) maxOf(beside?.height ?: 0, aside?.height ?: 0) else 0
        val edge = if (large) 6.dp.roundToPx() else 0
        val high = maxOf(called.height + under, ends.height) + edge * 2
        layout(space.maxWidth, high) {
            val top = (high - called.height - under) / 2
            called.placeRelative(0, top)
            pin?.placeRelative(seen.of(called) + behind, top + seen.middle - pin.height / 2)
            fun Placeable.beside(x: Int) = placeRelative(x, if (large) top + called.height + (under - height) / 2 else top + called[FirstBaseline] - this[FirstBaseline])
            beside?.beside(before)
            aside?.beside(used)
            ends.placeRelative(space.maxWidth - ends.width, if (large) top + (called.firstLine - ends.height) / 2 else (high - ends.height) / 2)
        }
    }
}

/** How high the first line of words is: the others are as far below it as their baselines are apart. */
private val Placeable.firstLine get() = height - (this[LastBaseline] - this[FirstBaseline])

/** The sign of a shut project, which leads to the one that [wants] the person. */
@Composable
private fun SignTo(page: ListPage, host: Computer, sign: Sum, wants: Leads, tag: String) {
    val spoken = t(R.string.home_go_to, visibleText(sign.name))
    Box(Modifier.size(ListSize.low).clip(RoundedCornerShape(ListSize.corner))
        .clickable(role = Role.Button) { if (page.open.key != null) page.open.close() else page.fleet.follow(host, wants) }
        .testTag(tag).semantics { contentDescription = spoken }.padding(end = ListSize.inside), contentAlignment = Alignment.CenterEnd) {
        StatusGlyph(Status.of(sign.signal), size = ListSize.sign.grown())
    }
}

/** What a row of the list says. Its [name], right [after] it what marks that, and at the end of that line its [marks], since when ([age]) and how it goes ([sign]). Under it the branch it
 * works [on]; and where something is said to the person that is a [line] of its own, with since when at the end of it. Where the name, which is so [wide], would be cut to a few letters
 * since when goes before that, if there is a sign. */
@Composable
private fun WorkWords(name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit, wide: () -> Int = { 0 }, after: (@Composable () -> Unit)? = null, marks: (@Composable () -> Unit)? = null,
    age: (@Composable () -> Unit)? = null, sign: (@Composable () -> Unit)? = null, on: (@Composable () -> Unit)? = null, line: (@Composable () -> Unit)? = null) {
    val seen = remember { NameEnd() }
    val large = largeText
    Layout(contents = listOf({ name(seen::laid) }, marks ?: {}, age ?: {}, sign ?: {}, line ?: {}, after ?: {}, on ?: {})) { parts, space ->
        val whole = Constraints()
        val gap = ListSize.beside.roundToPx()
        val apart = ListSize.gap.roundToPx()
        val between = 6.dp.roundToPx()
        val signs = parts[3].firstOrNull()?.measure(whole)
        val aside = parts[1].firstOrNull()?.measure(whole)
        val next = parts[5].firstOrNull()?.measure(whole)
        val branch = parts[6].firstOrNull()?.measure(Constraints(maxWidth = space.maxWidth))
        var since = parts[2].firstOrNull()?.measure(whole)
        val said = parts[4].firstOrNull()
        fun ends() = listOfNotNull(aside, since.takeIf { said == null }, signs).filter { it.width > 0 }
        fun room() = ends().let { all ->
            space.maxWidth - all.sumOf { it.width } - gap * (all.size - 1).coerceAtLeast(0) - (if (all.isEmpty()) 0 else apart) - if (next == null) 0 else between + next.width
        }.coerceAtLeast(0)
        if (said == null && signs != null && room() < (if (large) 200.dp else 120.dp).roundToPx() && wide() > room()) since = null
        val called = parts[0].first().measure(Constraints(maxWidth = room()))
        val under = said?.measure(Constraints(maxWidth = (space.maxWidth - (since?.let { it.width + apart } ?: 0)).coerceAtLeast(0)))
        val edge = if (large) 6.dp.roundToPx() else 0
        val named = called.height + (branch?.height ?: 0)
        val high = maxOf(named + (under?.height ?: 0), ends().maxOfOrNull { it.height } ?: 0) + edge * 2
        layout(space.maxWidth, high) {
            val top = (high - named - (under?.height ?: 0)) / 2
            called.placeRelative(0, top)
            next?.placeRelative(seen.of(called) + between, top + seen.middle - next.height / 2)
            // What stands at the end is of the first line, however many the name has.
            val first = called.firstLine
            var x = space.maxWidth
            for (one in ends().asReversed()) {
                x -= one.width
                one.placeRelative(x, top + (first - one.height) / 2)
                x -= gap
            }
            branch?.placeRelative(0, top + called.height)
            under?.placeRelative(0, top + named)
            if (under != null) since?.let { it.placeRelative(space.maxWidth - it.width, top + named + under[FirstBaseline] - it[FirstBaseline]) }
        }
    }
}

/** An agent's row, or that of the piece of work it is the first of: its one name, bright while it goes on or is what is open beside the list, with a pin after it where it is [pinned]; how
 * it goes and since when; and under it the branch it works [on], with its mark unless that is the row's own ([forked]), and what is said to the person. One that is snoozed is quiet until
 * its time, and says when that is. */
@Composable
private fun NameAndNews(page: ListPage, host: Computer, name: String, shared: Int = 0, lit: Boolean, on: String? = null, forked: Boolean = false, pinned: Boolean = false, muted: Boolean,
    pull: PullNote?, signal: Signal, tells: Said, since: Long?, until: String?, draft: Boolean = false) {
    val rests = signal.rests || until != null
    val says = until ?: tells.takeUnless { it.isEmpty }?.let { said(host, it, page.now) }
    val measurer = rememberTextMeasurer()
    WorkWords({ laid -> RowName(name, shared, if (rests && !lit) ink.muted else ink.text, laid) }, wide = { measurer.measure(name, ListType.name, softWrap = false, maxLines = 1).size.width },
        after = if (pinned) ({ PinMark() }) else null, on = on?.let { branch -> { OnBranch(visibleText(branch).ifEmpty { t(R.string.changes_no_branch) }, marked = !forked) } },
        marks = if (!muted && pull == null && !draft) null else ({
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(ListSize.beside)) {
                if (draft) DraftMark()
                if (muted) Glyph(G.BellOff, tint = ink.quiet, size = 14.dp.grown())
                if (pull != null) PullNumber(pull)
            }
        }),
        age = if (since == null || until != null) null else ({ Since(since, page.now) }),
        sign = if (rests) null else ({ StatusGlyph(Status.of(signal), size = ListSize.sign.grown()) }),
        line = says?.let { words ->
            {
                // Stopped with Ctrl-Z is more than at rest, and no failure.
                Text(words, color = if (until != null || tells.stopped) ink.muted else lineInk(signal), style = ListType.line, maxLines = if (largeText) 2 else 1, overflow = TextOverflow.Ellipsis)
            }
        })
}

/** What [said] is in this phone's words. How far a project on its way is its computer is asked for as long as it is seen. */
@Composable
private fun said(host: Computer, said: Said, now: Long): String {
    val words = said.words(now)
    if (said.way.isEmpty()) return words
    val percent = percent(host, said.way) ?: return words
    return t(R.string.list_way, words, t(R.string.list_percent, percent))
}

/** How much of the project [way] that is on its way to [host] is there, asked once a second while this is on the screen; none where nothing can be said of it. */
@Composable
private fun percent(host: Computer, way: String): Int? {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var percent by remember(host, way) { mutableStateOf<Int?>(null) }
    val there = host.interactive
    LaunchedEffect(host, way, there) {
        if (there) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                try {
                    percent = ProjectDirectory(host::request).coming(way).percent
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    // It is there by now, or was given up: the list says so in a moment.
                }
                delay(1_000)
            }
        }
    }
    return percent
}

/** A project on its way, or one that did not come. Without a chat that says so itself it says how far it is; a press leads to that chat, or to the page it was begun on. */
@Composable
private fun ComingLine(page: ListPage, host: Computer, row: ComingRow, gone: Boolean) {
    val name = visibleText(row.block.name)
    val computer = row.on?.let { row.block.stock.name }
    val working = row.signal == Signal.Working
    val percent = if (working && row.coming.state == Coming.State.Cloning) percent(host, row.coming.id) else null
    val far = percent?.let { t(R.string.list_percent, it) }
    val state = if (!working) null else t(if (row.coming.state == Coming.State.Stopping) R.string.list_stopping else R.string.list_cloning)
    val line = row.line.takeUnless { it.isEmpty }?.let { if (it.word == 0) saidSentences(it.text) else it.words(page.now) }
    val told = listOfNotNull(name, computer?.let { t(R.string.list_on, it) }, state ?: row.signal.takeIf { it != Signal.None }?.let { t(it.label) }, far, line).joinToString(", ")
    val press: () -> Unit = {
        when (val leads = row.block.leads()) {
            is Leads.Tab -> page.show(host, leads.terminal)
            else -> if (leads != null) page.fleet.follow(host, leads)
        }
    }
    RowFrame(page, row.id, "coming-" + row.block.name, told, faded = if (gone) AWAY else 1f, title = true, press = press, mark = { Tile(row.block, open = true) }) {
        Column(if (line == null) Modifier else Modifier.padding(vertical = 5.dp)) {
            HeadingWords({ laid -> RowName(name, 0, ink.text, laid, Type.title) }, pinned = false, computer?.let { { OnComputer(it, lost = gone) } }, null) {
                if (far != null) Text(far, color = ink.quiet, style = ListType.age, maxLines = 1, softWrap = false)
                if (row.signal != Signal.None) StatusGlyph(Status.of(row.signal), size = ListSize.sign.grown())
            }
            if (line != null) Text(line, color = if (row.signal.rests) ink.muted else lineInk(row.signal), style = ListType.line, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A piece of work of a project: one row for all of it, by the one name of its agent, or by its own where none is there; or that of a branch, over the rows of its agents. */
@Composable
private fun TaskLine(page: ListPage, host: Computer, row: TaskRow, gone: Boolean) {
    val fleet = page.fleet
    val entry = row.entry
    val ws = entry.workspace
    val agent = row.agent
    val mark = row.listRow()
    val until = sleeps(page, host, row)
    val muted = mark != null && host.board.muted(mark)
    val pull = row.pulls?.let(host.board::pull)
    val name = visibleText(entry.name)
    val lit = lit(page, host, row)
    val press = {
        if (page.leads(host)) {
            val term = fleet.search.trim()
            val hit = if (term.isEmpty()) null else host.projects.matchingTabs(ws, term).mapNotNull(host.sessions::get).firstOrNull()
            if (hit != null) {
                fleet.show(host, hit.id)
                hit.documents.firstOrNull { it.path.contains(term, true) }?.select()
            } else fleet.follow(host, row.leads)
            fleet.search = ""
        }
    }
    val tells = agent?.tells ?: Said()
    val draft = agent != null && host.board.drafts(agent.terminal)
    RowFrame(page, row.id, "workspace-" + ws.id.ifBlank { ws.folder },
        told(name, row.pinned, agent?.made, visibleText(ws.branchOn).takeIf { ws.apart }, pull, muted, row.signal, until ?: tells.words(page.now), row.since.takeIf { until == null }, page.now, draft),
        high = if (until == null && tells.isEmpty) (if (row.on == null) ListSize.low else ListSize.tall) else ListSize.tall + if (row.on == null) 0.dp else ListSize.under,
        depth = row.depth, lit = lit, faded = faded(row, gone), press = press, menu = taskRows(page, host, row), asks = snoozes(page, host, mark), swipe = swipe(page, host, row), end = restore(host, row, page.searching),
        mark = { RowHead(row.mark, rests = (row.signal.rests || until != null) && !lit) }) {
        NameAndNews(page, host, name, agent?.shared ?: 0, lit, row.on, row.mark == RowMark.Branch, row.pinned, muted, pull, row.signal, tells, row.since, until, draft)
    }
}

/** An agent in the project's own folder or in none; or one on a branch that has several, a step further in under that. */
@Composable
private fun AgentLine(page: ListPage, host: Computer, row: AgentRow, gone: Boolean) {
    val agent = row.agent
    // One in a project's own folder is put away and muted by itself, one on a branch with that.
    val alone = row.entry.each
    val mark = row.listRow()?.takeIf { alone }
    val until = sleeps(page, host, row).takeIf { alone }
    val muting = row.muting(host.board::muted)?.takeIf { alone }
    val muted = muting != null && host.board.muted(muting)
    val draft = host.board.drafts(agent.terminal)
    val lit = lit(page, host, row)
    RowFrame(page, row.id, "agent-row-${agent.terminal}",
        told(agent.name, row.pinned, agent.made, null, null, muted, agent.signal, until ?: agent.tells.words(page.now), row.since.takeIf { until == null }, page.now, draft),
        high = if (until != null || !agent.tells.isEmpty) ListSize.tall else ListSize.low, depth = row.depth, lit = lit, faded = faded(row, gone), press = { page.show(host, agent.terminal) },
        menu = tabRows(page, host, agent.terminal, mark, row.put, muting, row.pinned), asks = snoozes(page, host, mark), swipe = if (mark == null) null else swipe(page, host, row),
        mark = { RowHead(row.mark, rests = (agent.signal.rests || until != null) && !lit) }) {
        NameAndNews(page, host, agent.name, agent.shared, lit, pinned = row.pinned, muted = muted, pull = null, signal = agent.signal, tells = agent.tells, since = row.since, until = until, draft = draft)
    }
}

/** A Helper, a step further in under the agent that opened it. */
@Composable
private fun HelperLine(page: ListPage, host: Computer, row: HelperRow, gone: Boolean) {
    val helper = row.helper
    val lit = lit(page, host, row)
    RowFrame(page, row.id, "helper-${helper.terminal}", told(helper.name, row.pinned, helper.made, null, null, false, helper.signal, helper.tells.words(page.now), row.since, page.now),
        high = if (helper.tells.isEmpty) ListSize.low else ListSize.tall, depth = row.depth, lit = lit, faded = faded(row, gone), press = { page.show(host, helper.terminal) },
        menu = tabRows(page, host, helper.terminal, null, null, pinned = row.pinned), mark = { RowHead(row.mark, rests = helper.signal.rests && !lit) }) {
        NameAndNews(page, host, helper.name, 0, lit, pinned = row.pinned, muted = false, pull = null, signal = helper.signal, tells = helper.tells, since = row.since, until = null)
    }
}

/** A folder without a project where nothing but shells is open, or a conversation is kept that waits for the folder. */
@Composable
private fun FolderLine(page: ListPage, host: Computer, row: FolderRow, gone: Boolean) {
    val ws = row.entry.workspace
    val name = visibleText(ws.name)
    val line = if (ws.missing) t(R.string.list_folder_gone) else null
    val lit = lit(page, host, row)
    RowFrame(page, row.id, "folder-" + ws.folder, listOfNotNull(name, if (row.pinned) t(R.string.list_pinned) else null, line, agoSpoken(row.since, page.now)).joinToString(", "),
        high = if (line == null) ListSize.low else ListSize.tall, depth = row.depth, lit = lit, faded = faded(row, gone), press = { row.leads.let { if (it is Leads.Tab) page.show(host, it.terminal) else page.fleet.follow(host, it) } },
        menu = folderRows(page, host, row), mark = { RowHead(row.mark, rests = !lit) }) {
        WorkWords({ laid -> RowName(name, 0, if (lit) ink.text else ink.muted, laid) }, after = if (row.pinned) ({ PinMark() }) else null, age = row.since?.let { { Since(it, page.now) } },
            line = line?.let { { Text(it, color = ink.muted, style = ListType.line, maxLines = if (largeText) 2 else 1, overflow = TextOverflow.Ellipsis) } })
    }
}

/** New work on its way, with the mark of the agent it is for: "Starting…" with a turning ring, or why it was not made. A press on one that failed gives its page back as it was. */
@Composable
private fun StartLine(page: ListPage, host: Computer, row: StartRow) {
    val start = row.start
    val failed = start.failure
    val name = visibleText(start.name)
    val line = failed?.let { saidSentences(it) } ?: t(R.string.start_starting)
    val dismiss = { dismiss(page.fleet, start) }
    RowFrame(page, row.id, "start-row", "$name, $line", high = ListSize.tall, depth = row.depth, lit = lit(page, host, row), press = { page.fleet.follow(host, Leads.Work(start)) },
        menu = if (failed == null) null else ({ startRows(page.fleet, start, dismiss) }),
        swipe = if (failed == null) null else ({ RowSwipe(null, listOf(SwipeAct(R.string.start_dismiss, G.X, SwipeGround.quiet, "swipe-dismiss", dismiss))) }),
        mark = { RowHead(row.mark, rests = false) }) {
        Box(Modifier.padding(vertical = 6.dp)) {
            WorkWords({ laid -> RowName(name, 0, ink.text, laid) }, sign = { StatusGlyph(if (failed != null) Status.Failed else Status.Working, size = ListSize.sign.grown()) },
                line = { Text(line, color = if (failed != null) ink.danger else ink.muted, style = ListType.line, maxLines = if (failed != null) 3 else 1, overflow = TextOverflow.Ellipsis) })
        }
    }
}

/** A shell of a computer without Moonship, by the name of its tab. */
@Composable
private fun ShellLine(page: ListPage, host: Computer, row: ShellRow, gone: Boolean) {
    val lit = lit(page, host, row)
    RowFrame(page, row.id, "shell-row-${row.terminal}", told(row.name, false, null, null, null, false, row.signal, "", null, page.now), depth = row.depth, lit = lit, faded = if (gone) AWAY else 1f,
        press = { page.show(host, row.terminal) }, menu = tabRows(page, host, row.terminal, null, null), mark = { RowHead(row.mark, rests = row.signal.rests && !lit) }) {
        WorkWords({ laid -> RowName(row.name, 0, ink.text, laid) }, sign = if (row.signal == Signal.None) null else ({ StatusGlyph(Status.of(row.signal), size = ListSize.sign.grown()) }))
    }
}

/** "6 more" under an open project: a press shows those that nobody wrote in for long. */
@Composable
private fun OlderLine(page: ListPage, row: OlderRow, gone: Boolean) {
    val words = pluralStringResource(R.plurals.list_older, row.count, row.count)
    RowFrame(page, row.id, "older-" + row.block.name, words, depth = row.depth, faded = if (gone) AWAY else 1f, press = { page.fleet.list.more(row.block) }) {
        Folded(words, open = false, lit = false)
    }
}

/** "Snoozed 2" or "Done 3" at a project's foot, and "Archived 3" at the end of the list: a press shows them there, or folds them away again. */
@Composable
private fun AwayLine(page: ListPage, host: Computer, row: AwayRow) {
    val lit = lit(page, host, row)
    val words = t(when (row.kind) {
        "done" -> R.string.home_done
        ARCHIVED -> R.string.home_archived
        else -> R.string.home_snoozed
    })
    RowFrame(page, row.id, "away-${row.kind}", "$words, ${row.count}", depth = row.depth, lit = lit, state = t(if (row.open) R.string.home_unfolded else R.string.home_folded),
        press = { page.fleet.list.feet[row.id] = !row.open }) { Folded("$words ${row.count}", row.open, lit) }
}

/** A line that others are folded under, with the arrow of that after its words; bright where it is [lit] for one of those. */
@Composable
private fun Folded(words: String, open: Boolean, lit: Boolean) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
    Text(words, Modifier.weight(1f, fill = false), color = if (lit) ink.text else ink.quiet, style = ListType.line.copy(fontFeatureSettings = "tnum"), maxLines = 1, overflow = TextOverflow.Ellipsis)
    Glyph(if (open) G.ChevronDown else G.ChevronRight, tint = if (lit) ink.muted else ink.quiet, size = 13.dp.grown())
}

/** A conversation the search found that has no row: its title over whose it is and where, on which computer [on] where the list has several, and whether it is open or runs
 * elsewhere, or how long ago it was used. On its project's own page, where no [project] is named, it has one line. A press goes on with it, and does what is to be done [first]; [instead] is the empty
 * chat whose place it takes. */
@Composable
internal fun TalkLine(page: ListPage, host: Computer, talk: Conversation, project: String?, on: String? = null, first: () -> Unit = {}, instead: Session? = null,
    refused: (ResumeNote) -> Unit) {
    val title = visibleText(talk.title)
    // Where all of it went on since is what one asks first.
    val went = talk.wentOn?.let { t(if (it.computer) R.string.talk_goes_on_computer else R.string.talk_goes_on_account, visibleText(it.to)) }
    val about = listOfNotNull(went, talk.label, project?.let(::visibleText), on).joinToString(" · ")
    TalkFrame(page, host, talk, "resume-row-${talk.id}", title, about, two = project != null, first, instead, refused) { laid -> RowName(title, 0, if (talk.elsewhere) ink.muted else ink.text, laid) }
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
    instead: Session? = null, refused: (ResumeNote) -> Unit, room: Dp = 0.dp, name: @Composable (laid: (TextLayoutResult) -> Unit) -> Unit) {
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
        book.press(page.fleet, talk, chat, instead, refused)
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

private fun faded(row: Row, gone: Boolean) = if (gone) AWAY else if (row.put != null || (row as? ProjectRow)?.block?.archived == true) PUT else 1f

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

/** How long ago the second [since] was, as the list says it: in days, however many those are. */
internal fun inDays(since: Long, clock: Long): Pair<Ago, Long> = ago(clock, since * 1000).let { (unit, count) ->
    if (unit == Ago.Weeks || unit == Ago.Years) Ago.Days to (clock / 1000 - since) / 86_400 else unit to count
}

/** Since when, short: "now", "4m", "2h", "10d". */
@Composable
internal fun agoShort(since: Long, clock: Long): String {
    val (unit, count) = inDays(since, clock)
    return if (unit == Ago.Now) t(unit.words) else t(unit.words, count)
}

/** Since when, as TalkBack reads it: "4 minutes". */
@Composable
internal fun agoSpoken(since: Long?, clock: Long): String? {
    since ?: return null
    val (unit, count) = inDays(since, clock)
    val n = count.toInt()
    return when (unit) {
        Ago.Now -> t(R.string.ago_now)
        Ago.Minutes -> pluralStringResource(R.plurals.list_minutes, n, n)
        Ago.Hours -> pluralStringResource(R.plurals.list_hours, n, n)
        else -> pluralStringResource(R.plurals.list_days, n, n)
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

/** A row read as one: its name, that it is [pinned], its agent, the branch it is on or of, its pull request, how it goes, what it says, since when. */
@Composable
private fun told(name: String, pinned: Boolean, maker: String?, branch: String?, pull: PullNote?, muted: Boolean, signal: Signal, line: String, since: Long?, clock: Long, draft: Boolean = false): String {
    val state = signal.takeIf { it != Signal.None }?.let { t(it.label) }
    val on = branch?.takeIf { it.isNotEmpty() }?.let { t(R.string.list_branch, it) }
    return listOfNotNull(on.takeIf { name == branch } ?: name, if (pinned) t(R.string.list_pinned) else null, maker?.takeIf { it != name }, on.takeIf { name != branch }, if (muted) t(R.string.list_muted_mark) else null, if (draft) t(R.string.list_draft) else null, pull?.said(),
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

/** Whether a row is of what is open beside the list: an agent's or a Helper's row stands for itself, that of a piece of work for any other Terminal there, and a project's for a
 * Terminal in its own folder, or while its drawer is shut for all in it (the window's `in_front`). What was put away is lit by the line it is folded under, and what was archived by
 * its project's name. While new work is written it is what that is for. */
internal fun lit(page: ListPage, host: Computer, row: Row): Boolean {
    if (!page.beside) return false
    page.fleet.newWork?.let { return it.lights(host, row) }
    // The line of the archived projects is of no computer.
    if (row is AwayRow) return row.front && !row.open
    if (page.fleet.selected !== host) return false
    val focus = host.selected ?: return false
    return when (row) {
        is ShellRow -> row.terminal == focus
        is HelperRow -> row.helper.terminal == focus
        is AgentRow -> row.agent.terminal == focus
        is TaskRow -> focus in row.entry.workspace.terminals && !row.entry.hasRow(focus)
        is FolderRow -> focus in row.entry.workspace.terminals
        is ProjectRow -> row.front || row.block.entries.any { entry ->
            focus in entry.workspace.terminals && (row.open != true || entry.each && !entry.hasRow(focus) && !(entry.workspace.temp && entry.agents.isEmpty()))
        }
        is ComingRow, is StartRow, is OlderRow, is AwayRow -> false
    }
}

/** The project the work is for, or the row whose folder is chosen for it; once it was sent, its own. */
private fun NewWork.lights(host: Computer, row: Row): Boolean {
    val start = sent ?: draft.start
    if (row is StartRow) return row.start === start
    val source = draft.source
    if (start != null || source == null || draft.computer != host.id) return false
    val work = if (draft.place == StartPlace.Row) draft.row?.id else null
    return when (row) {
        is ProjectRow -> row.block.root == source.root && (work == null || row.open != true)
        is TaskRow -> work != null && row.entry.workspace.id == work
        else -> false
    }
}
