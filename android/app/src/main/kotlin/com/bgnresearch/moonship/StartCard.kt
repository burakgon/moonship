package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.MultiContentMeasurePolicy
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlin.math.ceil
import kotlin.math.roundToInt

/* The choices over the field of new work: where it goes and who does it, each in sight and a press away. */

/** The places on their card, and under it the agent, as a chat or in its Terminal. Where the room is low the sentences give way, line by line, and the choices last, all of
 * them at once: none is ever cut. A window that is low and wide has both on one line. Whatever is seen of them, each stays the same one: the keyboard goes as the agents'
 * menu opens, there is room for more, and the button that menu comes out of must still be there.
 *
 * Until the computer has told its projects their room is kept for them, so that nothing moves as they come. */
@Composable
internal fun StartChoices(page: NewWork, view: StartView, hands: StartHands, host: Computer?) {
    val now = view.now
    val words = startWords()
    val told = now.known
    val places = if (told || view.aim != null) view.halves(words) else listOf(StartHalf(StartHalf.Kind.Folder, words.folder, StartHalf.Says.Plain(words.folder(null, null)), alone = false),
        StartHalf(StartHalf.Kind.Branch, words.branch, StartHalf.Says.Plain(words.branch(null)), chosen = false, alone = false))
    Layout(listOf({ if (places.isNotEmpty()) StartPlaces(page, now, hands, places, told) }, { StartChips(page, now, host, told) }),
        if (told) Modifier else Modifier.alpha(0f).clearAndSetSemantics {}) { (cards, chips), space ->
        val width = space.maxWidth
        val room = space.maxHeight
        val chip = chips.first()
        // Of the height a finger has at a chip less is seen: the rest lies in the room around it.
        val high = chip.minIntrinsicHeight(width)
        val hidden = (high - CHIP.roundToPx()).coerceAtLeast(0) / 2
        val gap = (if (room < LOW.roundToPx()) Measure.gap else 12.dp).roundToPx()
        // What is made anew goes in no place that is there already: who does it is all there is to choose. What was asked how high it is has to be measured too, seen or not: else
        // what it is made of asks for that again and again, and nothing else is ever done.
        val card = cards.firstOrNull() ?: return@Layout chip.measure(Constraints(width, width)).let { only ->
            val all = high - hidden * 2 + gap
            if (all > room) layout(width, 0) {} else layout(width, all) { only.placeRelative(0, -hidden) }
        }
        val left = room - (high - hidden * 2) - gap * 2
        if (card.minIntrinsicHeight(width) <= left) {
            val over = card.measure(Constraints(width, width, 0, left))
            val under = chip.measure(Constraints(width, width))
            return@Layout layout(width, over.height + gap * 2 + high - hidden * 2) {
                over.placeRelative(0, 0)
                under.placeRelative(0, over.height + gap - hidden)
            }
        }
        val half = (width - Measure.gap.roundToPx()) / 2
        // Offered no height the places say their names alone.
        val names = card.measure(Constraints(half.coerceAtLeast(0), half.coerceAtLeast(0), 0, 0))
        val beside = chip.measure(Constraints(half.coerceAtLeast(0), half.coerceAtLeast(0)))
        val line = maxOf(names.height, beside.height)
        if (half < HALF.roundToPx() || line + 4.dp.roundToPx() > room) return@Layout layout(width, 0) {}
        layout(width, line + 4.dp.roundToPx()) {
            names.placeRelative(0, (line - names.height) / 2)
            beside.placeRelative(width - half, (line - beside.height) / 2)
        }
    }
}

/** What is seen of a chip. */
private val CHIP = 36.dp
/** Lower than this the choices stand closer. */
private val LOW = 240.dp
/** What the places need of the width beside the chips. On an upright phone both would be cut. */
private val HALF = 240.dp

@Composable
internal fun startWords(): StartWords {
    val words = appWords()
    val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
    return remember(words, locale) { StartWords(words, locale) }
}

// Where.

/** The places on one card, each with what happens to the files there; [bare]: on a card that is there for more than them. */
@Composable
internal fun StartPlaces(page: StartFront, now: StartNow, hands: StartHands, places: List<StartHalf>, enabled: Boolean, bare: Boolean = false) {
    val shape = RoundedCornerShape(21.dp)
    // Side by side neither would have the width for larger words.
    val under = largeText
    Layout({ for (half in places) key(half.kind) { Half(page, now, hands, half, enabled) } },
        (if (bare) Modifier else Modifier.clip(shape).background(Plane.raised).border(.75.dp, Plane.line, shape)).selectableGroup(), CardPolicy(under))
}

/** As much of the sentences as there is room for: from all their lines to one, then the names alone. */
private data class CardPolicy(private val under: Boolean) : MeasurePolicy {
    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val edge = EDGE.roundToPx()
        val inside = constraints.maxWidth - edge * 2
        val beside = (inside - edge * (measurables.size - 1)) / measurables.size.coerceAtLeast(1)
        val column = if (under) inside else beside
        val base = said(0)
        val line = Type.second.lineHeight.roundToPx()
        val lines = measurables.map { ((it.maxIntrinsicHeight(column) - base).toFloat() / line).roundToInt() }
        fun high(most: Int) = lines.map { base + minOf(it, most) * line }.let { all -> if (under) all.sum() + edge * (all.size - 1) else all.maxOrNull() ?: 0 } + edge * 2
        val most = (if (under) listOf(4, 2, 1) else listOf(3, 2, 1)).firstOrNull { high(it) <= constraints.maxHeight }
        val placed = if (most == null) named(measurables, beside) else measurables.mapIndexed { at, half ->
            half.measure(Constraints.fixed(column, base + (if (under) minOf(lines[at], most) else lines.maxOf { minOf(it, most) }) * line))
        }
        val stacked = under && most != null
        val high = if (stacked) placed.sumOf { it.height } + edge * (placed.size - 1) else placed.maxOfOrNull { it.height } ?: 0
        return layout(constraints.maxWidth, high + edge * 2) {
            var at = edge
            for (half in placed) {
                half.placeRelative(if (stacked) edge else at, if (stacked) at else edge)
                at += edge + if (stacked) half.height else half.width
            }
        }
    }

    private fun Density.named(measurables: List<Measurable>, column: Int) =
        measurables.map { it.measure(Constraints.fixed(column.coerceAtLeast(0), name())) }

    /** The least it says. */
    override fun IntrinsicMeasureScope.minIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int) = name() + EDGE.roundToPx() * 2
}

/** From the card's edge to a place, and between two. */
private val EDGE = 4.dp

/** How high a place is by its name alone: with the card's edge a finger's height. */
private fun Density.name(): Int = maxOf((Measure.target - EDGE * 2).roundToPx(), (Type.row.lineHeight.toPx() * minOf(1f, LARGE / fontScale)).roundToInt() + 16.dp.roundToPx())
/** How high it is with [lines] of its sentence. */
private fun Density.said(lines: Int): Int = 19.dp.roundToPx() + Type.row.lineHeight.roundToPx() + Type.second.lineHeight.roundToPx() * lines
/** The names alone are written no larger than this. */
private const val LARGE = 1.3f

/** One place on the card. The one that is chosen stands on its own ground, and has a tick where there is another. */
@Composable
private fun Half(page: StartFront, now: StartNow, hands: StartHands, half: StartHalf, enabled: Boolean) {
    val press = remember { MutableInteractionSource() }
    val shape = RoundedCornerShape(17.dp)
    val ground = if (!half.chosen) Color.Transparent else if (ink.dark) ink.text.copy(alpha = .12f) else Brand.blue.copy(alpha = .14f)
    val tint = if (half.chosen) ink.text else ink.text.copy(alpha = .8f)
    val draft = page.draft
    var elsewhere by remember { mutableStateOf(false) }
    val branches = t(if (half.kind == StartHalf.Kind.Other) R.string.start_choose_folder else if (now.several == null) R.string.place_branches else R.string.place_repositories)
    // Chooses it; pressed once more, a new branch asks from which it starts. Which other folder it is to be is asked at once, those most work is in first.
    val choose: () -> Unit = {
        if (half.kind == StartHalf.Kind.Other) elsewhere = true
        else if (!half.chosen) page.room(when (half.kind) {
            StartHalf.Kind.Home -> StartRoom.Home
            StartHalf.Kind.Folder -> StartRoom.Folder
            StartHalf.Kind.Own -> StartRoom.Own
            StartHalf.Kind.Fresh -> StartRoom.Fresh
            else -> StartRoom.Branch
        })
        else if (half.more && page is NewWork) page.fleet.open(BranchSheet(page))
    }
    val still = !enabled || half.alone && !half.more
    Layout({
        Glyph(when (half.kind) { StartHalf.Kind.Branch -> G.GitBranch; StartHalf.Kind.Home -> G.House; StartHalf.Kind.Fresh -> G.Plus; else -> G.Folder }, Modifier.layoutId(HalfPart.Sign), tint, 16.dp.grown())
        BasicText(half.title, Modifier.layoutId(HalfPart.Title), Type.row.copy(fontWeight = FontWeight.SemiBold), color = { tint }, overflow = TextOverflow.MiddleEllipsis,
            maxLines = 1, softWrap = false, autoSize = remember { TextAutoSize.StepBased(Type.row.fontSize * .6f, Type.row.fontSize, .5.sp) })
        if (half.chosen && !half.alone) Glyph(G.Check, Modifier.layoutId(HalfPart.Tick), Brand.word, 14.dp.grown())
        Box(Modifier.layoutId(HalfPart.Says)) {
            Says(page, now, half)
            if (half.kind == StartHalf.Kind.Other) OtherFolders(page, hands, elsewhere) { elsewhere = false }
        }
        if (half.kind == StartHalf.Kind.Work) {
            val other = t(R.string.place_other)
            Box(Modifier.layoutId(HalfPart.Leave).size(Measure.target).clickable(enabled = enabled, role = Role.Button) { draft.place = null }.tagged("new-workspace-clear")
                .semantics { contentDescription = other }, contentAlignment = Alignment.Center) { Glyph(G.X, tint = ink.muted, size = 16.dp) }
        }
    }, Modifier.clip(shape).background(ground).indication(press, LocalIndication.current)
        .then(if (still) Modifier.semantics(mergeDescendants = true) { selected = half.chosen }
            else Modifier.selectable(half.chosen, press, null, enabled, Role.RadioButton, choose).then(if (!half.more) Modifier else Modifier.semantics {
                // What a press on it does now that it is chosen.
                this[androidx.compose.ui.semantics.SemanticsActions.OnClick] = androidx.compose.ui.semantics.AccessibilityAction(branches) { choose(); true }
            }))
        .tagged("new-workspace-" + half.kind.name.lowercase()), HalfPolicy)
}

private enum class HalfPart { Sign, Title, Tick, Says, Leave }

/** The height it is given says how much it tells: its name alone, or what happens to the files there under it. */
private object HalfPolicy : MeasurePolicy {
    private fun Density.inner(width: Int, leave: Boolean) = (width - 13.dp.roundToPx() - (if (leave) Measure.target else 9.dp).roundToPx()).coerceAtLeast(0)

    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        fun part(id: HalfPart) = measurables.firstOrNull { it.layoutId == id }
        val width = constraints.maxWidth
        val high = constraints.maxHeight
        val leave = part(HalfPart.Leave)?.measure(Constraints())
        val inside = inner(width, leave != null)
        val whole = high >= said(1)
        val start = 13.dp.roundToPx()
        val gap = 7.dp.roundToPx()
        val sign = if (whole) part(HalfPart.Sign)?.measure(Constraints()) else null
        val tick = part(HalfPart.Tick)?.measure(Constraints())
        val before = if (sign == null) 0 else sign.width + gap
        val line = if (whole) Type.row.lineHeight.roundToPx() else high
        val title = part(HalfPart.Title)!!.measure(Constraints(maxWidth = (inside - before - (if (tick == null) 0 else tick.width + 4.dp.roundToPx())).coerceAtLeast(0), maxHeight = line))
        // Lines of larger text can be a little higher than their measure: half a line more lets in all there is room for, and never another.
        val room = (high - said(0) + Type.second.lineHeight.roundToPx() / 2).coerceAtLeast(0)
        val says = if (whole) part(HalfPart.Says)?.measure(Constraints(inside, inside, 0, room)) else null
        val top = if (whole) 8.dp.roundToPx() else 0
        return layout(width, high) {
            sign?.placeRelative(start, top + (line - sign.height) / 2)
            title.placeRelative(start + before, top + (line - title.height) / 2)
            tick?.placeRelative(start + inside - tick.width, top + (line - tick.height) / 2)
            says?.placeRelative(start, top + line + 1.dp.roundToPx())
            leave?.placeRelative(width - leave.width, (high - leave.height) / 2)
        }
    }

    /** With all that it has to say. */
    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int {
        val parts = measurables.map { it.parentData as? androidx.compose.ui.layout.LayoutIdParentData }
        val says = measurables[parts.indexOfFirst { it?.layoutId == HalfPart.Says }]
        return said(0) + says.maxIntrinsicHeight(inner(width, parts.any { it?.layoutId == HalfPart.Leave }))
    }
}

/** The other folders for work without a project, and the way to any. */
@Composable
private fun OtherFolders(page: StartFront, hands: StartHands, open: Boolean, dismiss: () -> Unit) {
    val view = page.shown()
    val chosen = (view.aim as? StartAim.Loose)?.folder
    val choose = t(R.string.start_choose_other)
    MenuPopup(open, dismiss) {
        group { for (one in view.general()) item(visibleText(abbreviate(one)), G.Folder, "new-workspace-in-" + one.leaf, chosen = one == chosen) { page.loose(one) } }
        group { item(choose, G.FolderOpen, "new-workspace-in-any") { hands.folders(StartUse.Loose) } }
    }
}

@Composable
private fun Says(page: StartFront, now: StartNow, half: StartHalf) {
    @Composable fun line(words: String, tint: Color, modifier: Modifier = Modifier) =
        Text(words, modifier, color = tint, style = Type.second, maxLines = MOST, overflow = TextOverflow.Ellipsis)
    // As high as it is before it is chosen, and of several repositories as it is before it has its name: nothing moves as the branch gets that.
    if (half.kind == StartHalf.Kind.Branch) {
        val several = now.several?.let { startWords().unnamedEach(startWords().starts(it.taking)) }
        if (several == null) line(startWords().branch("main"), Color.Transparent, Modifier.clearAndSetSemantics {})
        else Ways(several, Color.Transparent, Modifier.clearAndSetSemantics {})
    }
    when (val says = half.says) {
        is StartHalf.Says.Plain -> if (says.ways.size > 1) Ways(says.ways, ink.muted) else line(says.words, ink.muted)
        is StartHalf.Says.Busy -> Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            val high = with(androidx.compose.ui.platform.LocalDensity.current) { Type.second.lineHeight.toDp() }
            Box(Modifier.heightIn(min = high), contentAlignment = Alignment.Center) { Box(Modifier.size(6.dp).background(ink.warning, CircleShape)) }
            line(says.words, ink.warning)
        }
        is StartHalf.Says.Branch -> BranchSays(page, now, says.from, half.more)
        is StartHalf.Says.Each -> EachSays(says, now.branch(page.draft.words), half.more)
    }
}

/** A sentence in the fullest of its [ways] that there is room for, all of its lines. Where even the shortest has too little its arrow gives way, and only then its end.
 * Read aloud it is the fullest. */
@Composable
private fun Ways(ways: List<String>, tint: Color, modifier: Modifier = Modifier, more: Boolean = false) =
    Fullest(ways.map<String, @Composable () -> Unit> { way -> { Branching(way, tint, more, Int.MAX_VALUE) } } + { Branching(ways.last(), tint, false) },
        modifier.clearAndSetSemantics { text = AnnotatedString(ways.first()) })

/** The first of [all] that has room for as high as it wants to be, else the last. They ask for the room of the first. */
@Composable
private fun Fullest(all: List<@Composable () -> Unit>, modifier: Modifier) = Layout(all, modifier, object : MultiContentMeasurePolicy {
    override fun MeasureScope.measure(measurables: List<List<Measurable>>, constraints: Constraints): MeasureResult {
        val ways = measurables.map { it.single() }
        val fits = ways.indexOfFirst { it.maxIntrinsicHeight(constraints.maxWidth) <= constraints.maxHeight }
        // Each of them, not that one alone: what was asked and is not measured asks for it without an end.
        val way = ways.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }.let { all -> all.getOrElse(fits) { all.last() } }
        return layout(way.width, way.height) { way.placeRelative(0, 0) }
    }

    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<List<IntrinsicMeasurable>>, width: Int) = measurables.first().single().maxIntrinsicHeight(width)
})

/** Words, and behind them the arrow of what a press opens where there is [more]. */
@Composable
private fun Branching(words: String, tint: Color, more: Boolean, lines: Int = MOST) {
    val arrow = mapOf("arrow" to InlineTextContent(Placeholder(11.sp, 11.sp, PlaceholderVerticalAlign.TextCenter)) { Glyph(G.ChevronDown, tint = tint, size = 11.dp.grown()) })
    Text(buildAnnotatedString {
        append(words)
        // The arrow goes to the next line with the last word, never alone.
        if (more) {
            append('\u00A0')
            appendInlineContent("arrow", "\u200B")
        }
    }, color = tint, style = Type.second, maxLines = lines, overflow = TextOverflow.Ellipsis, inlineContent = arrow)
}

/** What a new branch in several repositories says once it is chosen: its name, which has a line of its own here, and under it where it starts in them. With one line left both
 * share that, as with one repository. */
@Composable
private fun EachSays(says: StartHalf.Says.Each, name: String?, more: Boolean) {
    val words = startWords()
    if (name == null) return Ways(words.unnamedEach(says.from), ink.muted, more = more)
    val ways = words.besideEach(says.from)
    Fullest(ways.map<String, @Composable () -> Unit> { way -> {
        Column {
            Text(name, color = ink.text, style = Type.second, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
            Branching(way, ink.muted, more, Int.MAX_VALUE)
        }
    } } + { NameAndBase(name, says.base?.let(words::beside) ?: (ways.last() to ""), more, cut = says.base != null) },
        Modifier.clearAndSetSemantics { text = AnnotatedString("$name, ${ways.first()}") })
}

/** As many lines as a sentence of the card has at most. */
private const val MOST = 4

/** A new branch's name and beside it, on the same line, what it starts from, each cut at its end. Where both do not fit it is what it starts from that gives way, down to
 * the length of “from main”; only then the name does, for its words are in the field. One that is not to be [cut] stands there whole or not at all: “from 2 branches” says
 * nothing in part. */
@Composable
internal fun NameAndBase(name: String, base: Pair<String, String>?, more: Boolean, cut: Boolean = true) {
    // Where what is seen of each ends: one that is cut leaves some of its room.
    val seen = remember { IntArray(2) }
    val words: @Composable (String, Color, Int, Modifier) -> Unit = { says, color, at, modifier ->
        Text(says, modifier, color = color, style = Type.second, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis,
            onTextLayout = { seen[at] = ceil(it.getLineRight(0)).toInt() })
    }
    Layout(contents = listOf({ words(name, ink.text, 0, Modifier) }, {
        if (base != null) words(base.first, ink.muted, 1, Modifier.semantics { text = AnnotatedString(base.first + base.second) })
    }, {
        // Stands where the name is cut too: it says what that is.
        if (base != null) Text(base.second, Modifier.clearAndSetSemantics { testTag = "base-ending" }, color = ink.muted, style = Type.second, maxLines = 1, softWrap = false)
    }, { if (more) Glyph(G.ChevronDown, tint = ink.muted, size = 11.dp.grown()) })) { (names, bases, endings, arrows), constraints ->
        val gap = 4.dp.roundToPx()
        val own = names[0].maxIntrinsicWidth(Constraints.Infinity)
        val arrow = arrows.firstOrNull()?.measure(Constraints())
        val sign = if (arrow == null) 0 else 3.dp.roundToPx() + arrow.width
        val told = cut || !constraints.hasBoundedWidth || own + gap + (bases + endings).sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } + sign <= constraints.maxWidth
        val start = bases.firstOrNull()?.takeIf { told }
        val ending = endings.firstOrNull()?.takeIf { told }?.measure(Constraints())
        val behind = (ending?.width ?: 0) + if (ending != null && arrow != null) 3.dp.roundToPx() else 0
        val after = behind + (arrow?.width ?: 0)
        val whole = (start?.maxIntrinsicWidth(Constraints.Infinity) ?: 0) + after
        val room = if (constraints.hasBoundedWidth) constraints.maxWidth else own + gap + whole
        val kept = if (whole == 0) 0 else minOf(whole, (80.dp.toPx() * fontScale).roundToInt(), room * 3 / 5) + gap
        val called = names[0].measure(Constraints(maxWidth = (room - kept).coerceAtLeast(0)))
        val beside = minOf(called.width, seen[0]) + gap
        val from = start?.measure(Constraints(maxWidth = (room - beside - after).coerceAtLeast(0)))
        val end = beside + if (from == null) 0 else minOf(from.width, seen[1])
        val high = listOfNotNull(called, from, ending, arrow).maxOf { it.height }
        layout(room, high) {
            called.placeRelative(0, (high - called.height) / 2)
            from?.placeRelative(beside, (high - from.height) / 2)
            ending?.placeRelative(end, (high - ending.height) / 2)
            arrow?.placeRelative(end + behind, (high - arrow.height) / 2)
        }
    }
}

/** What a new branch that is chosen says: its name, as the words in the field give it while they are written, and what it starts from. */
@Composable
private fun BranchSays(page: StartFront, now: StartNow, from: String?, more: Boolean) {
    val words = startWords()
    val name = now.branch(page.draft.words)
    if (name == null) Branching(words.unnamed(from), ink.muted, more) else NameAndBase(name, from?.let(words::beside), more)
}

// Who.

/** Who does it, and whether as a chat or in its Terminal. */
@Composable
private fun StartChips(page: NewWork, now: StartNow, host: Computer?, enabled: Boolean) = OneRow {
    Row(Modifier.fillMaxWidth().heightIn(min = Measure.target), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        val left = now.left(appWords(), host?.clockNow ?: 0)
        Box(Modifier.weight(1f, fill = false)) { AgentChip(page, now, host, left, enabled) }
        if (now.canChat) FormChip(now.chat, close = left != null, enabled) {
            page.draft.chat = it
            page.land()
        }
    }
}

/** The agent and its account, with as much of the model that is not its own and of what its plan leaves as there is room for: the name always. Its menu has the others. */
@Composable
private fun AgentChip(page: NewWork, now: StartNow, host: Computer?, left: Pair<String, String?>?, enabled: Boolean) {
    val press = remember { MutableInteractionSource() }
    val offers = host != null && now.there?.agents == true
    val tells = startTells()
    val name = when {
        now.agent.isEmpty() -> t(R.string.new_work_terminal_only)
        now.lacks -> tells.lacks(now.title, host?.profile?.name.orEmpty())
        else -> now.title
    }
    val color = if (now.lacks) ink.warning else ink.text
    val model = if (now.choice == now.own) null else now.model ?: t(R.string.new_tab_default)
    val told = listOfNotNull(name, model, left?.first).joinToString(", ")
    val agent = t(R.string.picker_agent)
    Box(Modifier.heightIn(min = Measure.target).then(if (!offers) Modifier else Modifier.clickable(press, null, enabled, role = Role.DropdownList) { page.agents = true })
        .clearAndSetSemanticsIf(offers, agent, told).tagged("new-workspace-agent"), contentAlignment = Alignment.CenterStart) {
        val small = Type.small.copy(fontWeight = FontWeight.Medium)
        Layout(listOf(
            { if (now.agent.isEmpty()) Glyph(G.SquareTerminal, tint = ink.text, size = 16.dp.grown()) else MakerMark(now.program, 16.dp.grown(), ink.text) },
            { BasicText(name, Modifier, Type.row.copy(fontWeight = FontWeight.Medium), color = { color }, overflow = TextOverflow.MiddleEllipsis, maxLines = 1, softWrap = false,
                autoSize = remember { TextAutoSize.StepBased(Type.row.fontSize * .7f, Type.row.fontSize, .5.sp) }) },
            { if (model != null) Text(model, color = ink.muted, style = small, maxLines = 1, softWrap = false) },
            { if (left != null) Text(left.first, color = ink.warning, style = small, maxLines = 1, softWrap = false) },
            { left?.second?.let { Text(it, color = ink.warning, style = small, maxLines = 1, softWrap = false) } },
            { if (offers) Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp.grown()) },
        ), Modifier.heightIn(min = CHIP).clip(CircleShape).background(Plane.field).indication(press, LocalIndication.current).padding(horizontal = 12.dp)) { parts, space ->
            val (signs, names, models, longs, shorts) = parts
            val gap = 6.dp.roundToPx()
            val ends = (signs + parts[5]).map { it.measure(Constraints()) }
            val room = space.maxWidth - ends.sumOf { it.width + gap }
            fun wide(all: List<Measurable>) = all.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) + gap }
            val called = names.first().maxIntrinsicWidth(Constraints.Infinity) + gap
            val also = listOf(models + longs, longs, shorts).firstOrNull { it.isNotEmpty() && called + wide(it) <= room }.orEmpty().map { it.measure(Constraints()) }
            val title = names.first().measure(Constraints(maxWidth = (room - also.sumOf { it.width + gap }).coerceAtLeast(0)))
            val row = listOf(ends.first(), title) + also + ends.drop(1)
            val high = maxOf(space.minHeight, row.maxOf { it.height })
            layout(row.sumOf { it.width + gap } - gap, high) {
                var x = 0
                val base = title[FirstBaseline]
                for (one in row) {
                    val y = if (one in also) (high - title.height) / 2 + base - one[FirstBaseline] else (high - one.height) / 2
                    one.placeRelative(x, y)
                    x += one.width + gap
                }
            }
        }
        if (host != null) MenuPopup(page.agents, { page.agents = false }) { agentRows(page, now, host) }
    }
    // What it says is asked for before it is opened, and once more as it is.
    LaunchedEffect(page.agents) { if (page.agents && host?.interactive == true) host.readAgents() }
}

private fun Modifier.clearAndSetSemanticsIf(offers: Boolean, name: String, told: String): Modifier = if (offers) semantics {
    contentDescription = name
    stateDescription = told
} else clearAndSetSemantics { contentDescription = told }

/** The two ways an agent starts, both in sight. [close]: what the plan leaves is said beside them. */
@Composable
private fun FormChip(chat: Boolean, close: Boolean, enabled: Boolean, choose: (Boolean) -> Unit) {
    val form = t(R.string.new_work_form)
    Row(Modifier.heightIn(min = Measure.target).selectableGroup().semantics { contentDescription = form }.tagged("new-workspace-form"), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.clip(CircleShape).background(Plane.field).padding(horizontal = 2.dp)) {
            for (one in listOf(true, false)) {
                val chosen = chat == one
                val press = remember { MutableInteractionSource() }
                Box(Modifier.heightIn(min = CHIP).selectable(chosen, press, null, enabled, Role.RadioButton) { choose(one) }.tagged(if (one) "new-workspace-chat" else "new-workspace-terminal"),
                    contentAlignment = Alignment.Center) {
                    Box(Modifier.heightIn(min = CHIP - 4.dp).clip(CircleShape)
                        .background(if (!chosen) Color.Transparent else if (ink.dark) ink.text.copy(alpha = .14f) else Color.White).indication(press, LocalIndication.current)
                        .padding(horizontal = if (close) 8.dp else 12.dp), contentAlignment = Alignment.Center) {
                        Text(t(if (one) R.string.new_tab_chat else R.string.terminal), color = if (chosen) ink.text else ink.muted, style = Type.row.copy(fontWeight = FontWeight.Medium),
                            maxLines = 1, softWrap = false)
                    }
                }
            }
        }
    }
}

/** The agents of the computer, one row for each account with how its plan stands, and a Terminal only; then the model and the effort the one that is chosen starts with. */
private fun MenuRows.agentRows(page: NewWork, now: StartNow, host: Computer) {
    val draft = page.draft
    val say: Words = { key, values -> t(key, *values) }
    val clock = PlanClock(host.clockNow, java.util.TimeZone.getDefault(), host.app.resources.configuration.locales[0])
    group {
        val profiles = host.agentProfiles
        if (profiles != null) for (one in profiles) if (!one.hidden || one.id == now.agent) item(one.program.label, tag = "start-agent-" + one.id,
            note = offerNote(one.account, host.standing(one, say, clock)), chosen = one.id == now.agent, mark = { MakerMark(one.program, 20.dp.grown(), ink.muted) }) { page.agent(one.id) }
        else for (program in host.installedAgents) item(program.label, tag = "start-agent-" + program.command, chosen = program.command == now.agent,
            mark = { MakerMark(program, 20.dp.grown(), ink.muted) }) { page.agent(program.command) }
        item(t(R.string.new_work_terminal_only), G.SquareTerminal, "start-agent-terminal", chosen = now.agent.isEmpty()) { page.agent("") }
    }
    val profile = now.profile ?: return
    val choices = ProfileChoices(profile, host.modelLists[profile.agent], t(R.string.new_tab_default))
    if (!choices.showsModel) return
    val chosen = now.choice
    group {
        more(t(R.string.new_tab_model), tag = "start-model", note = choices.modelValue(chosen)) {
            group { for (one in choices.modelItems(chosen)) item(one.title, tag = "start-model-" + one.id.ifEmpty { "default" }, chosen = one.id == chosen.id) {
                draft.choose(now.agent, choices.choosing(one.id, chosen))
            } }
        }
        val efforts = choices.effortItems(chosen)
        if (efforts.isNotEmpty()) more(t(R.string.new_tab_effort), tag = "start-effort", note = choices.effortValue(chosen)) {
            group { for (one in efforts) item(one.title, tag = "start-effort-" + one.id.ifEmpty { "default" }, chosen = one.id == chosen.effort) { draft.choose(now.agent, chosen.copy(effort = one.id)) } }
        }
    }
}
