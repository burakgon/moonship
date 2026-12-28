package com.bgnresearch.moonship

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.RoundControl
import com.bgnresearch.moonship.kit.foot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.withContext

/** What stands under a Terminal: one row, with the keys or what takes their place for a while (the words that are looked for, a longer
 * command, the way through the history), and over it one line where something is in the way of typing.
 *
 * Its height is the Terminal's: the program is told of every change and draws itself anew, an agent its whole screen. So the row has
 * one height whatever it holds, and what is higher, or comes in passing, lies over the last lines of the Terminal. */
@Composable
internal fun SessionFoot(state: WorkspaceState, session: Session) {
    val host = state.host
    val resting = resting(session)
    OfferedCopy(session, state.fleet.notices)
    // An older conversation that is shown as a chat has a field of its own there, which the line must not cover.
    if (session.showChat) {
        Box(Modifier.foot()) { SessionLine(state, session, resting, connection = false) }
        return
    }
    val empty by remember(session) { derivedStateOf { session.command.text.isEmpty() } }
    DraftReview(session.recovery, empty, session::recover)
    val up = keyboardUp()
    // In Full Screen the keys are there with the keyboard, and only then. What is looked for, a command that is written and the way through
    // the history lie over the work without it.
    val over = host.fullScreen && !up
    val hidden = hiddenIn(session)
    FootSlot(host.fullScreen, over, line = { BesideHinge { Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(Measure.gap)) {
        AskedLine(state, session)
        SessionLine(state, session, resting, hidden = hidden)
    } } }, beside = {
        when {
            // The way through the history has no place while its row is taken, and one leads back to the live screen all the same.
            session.field != null -> if (session.history != null) RoundControl(G.ArrowDown, t(R.string.terminal_live), tag = "field-live") {
                session.view?.scrollToBottom()
            }
            over && session.takesTaps && session.history == null ->
                RoundControl(G.Keyboard, t(R.string.keys_keyboard_show), tag = "terminal-keyboard") {
                    session.keyboard = true
                    session.view?.requestKeyboard()
                }
        }
    }) {
        val find = session.finding
        when {
            find != null -> key(find) { BesideHinge { FindRow(state, session, find, over) } }
            session.composing -> key(session) { BesideHinge { CommandRow(state, session) } }
            session.history != null -> OneRow { HistoryRow(state, session, up, over) }
            !over -> OneRow { KeyRow(state, session, up, resting) }
        }
    }
}

/** How many characters of the command being written do not show. They are counted beside the typing and not in it: a paste can be long. */
@Composable
private fun hiddenIn(session: Session): Int {
    var count by remember(session) { mutableIntStateOf(0) }
    LaunchedEffect(session) {
        snapshotFlow { if (session.composing) session.command.text else "" }.collectLatest { words ->
            count = if (words.isEmpty()) 0 else withContext(Dispatchers.Default) { HiddenCharacters.count(words) }
        }
    }
    return if (session.composing && session.finding == null) count else 0
}

/** The room under a Terminal: [Measure.foot] of it, whatever stands there, and in Full Screen ([full]) as much as has come up of the
 * keyboard so far. A row that is higher goes up over the Terminal, and so does one that lies [over] the work, which has no room of its
 * own at all. The [line] stands on top of the row. A control stands [beside] the work at the row's end: over the uppermost of these, and in
 * Full Screen over the way out, which has that place. */
@Composable
private fun FootSlot(full: Boolean, over: Boolean, line: @Composable () -> Unit, beside: @Composable () -> Unit, row: @Composable () -> Unit) {
    val usual = Measure.foot
    val keys = WindowInsets.ime
    Layout(listOf(line, beside, row), Modifier.fillMaxWidth().foot()) { (lines, more, rows), constraints ->
        val wide = constraints.maxWidth
        val high = usual.roundToPx()
        val own = if (full) minOf(high, keys.getBottom(this)) else high
        val gap = Measure.gap.roundToPx()
        val under = rows.firstOrNull()?.measure(Constraints(minWidth = wide, maxWidth = wide))
        // It comes up with the keyboard's edge, and is not there at once with the keyboard still on its way.
        val top = if (under != null && (over || under.height > high)) own - under.height else 0
        val said = lines.firstOrNull()?.measure(Constraints(maxWidth = wide))?.takeIf { it.height > 0 }
        val second = more.firstOrNull()?.measure(Constraints())
        layout(wide, own) {
            under?.place(0, top)
            // Without a row it keeps as far from the edge as what is seen of a row does.
            val end = if (under == null) own - gap else top
            said?.placeRelative(0, end - said.height)
            val first = if (said != null) end - said.height else if (under != null) top else own
            val free = first - gap - if (full) Measure.target.roundToPx() else 0
            second?.placeRelative(wide - Measure.margin.roundToPx() + RIM.roundToPx() - second.width, free - second.height)
        }
    }
}

/** One line of controls, as high as every foot of a session. [lead] stands before the [middle], each a round control in its target; from
 * its end one after the other gives its room up where the middle has less than it needs ([least], or what it asks for itself). What is in
 * [end] is always there; it is [round] where it is such a control too. [before] and [after] stay free on both sides, up to what is seen
 * of the first control and of the last. */
@Composable
internal fun FootRow(lead: List<@Composable () -> Unit>, end: (@Composable () -> Unit)?, modifier: Modifier = Modifier, least: Dp? = 0.dp,
    before: Dp = Measure.margin, after: Dp = Measure.margin, round: Boolean = false, middle: @Composable () -> Unit) {
    val none: @Composable () -> Unit = {}
    Layout(lead + listOf(middle, end ?: none), modifier.fillMaxWidth().height(Measure.foot)) { pieces, constraints ->
        val gap = Measure.gap.roundToPx()
        val rim = RIM.roundToPx()
        val high = constraints.maxHeight
        val loose = Constraints(maxHeight = high)
        val first = pieces.take(lead.size).mapNotNull { it.firstOrNull()?.measure(loose) }
        val last = pieces.last().firstOrNull()?.measure(loose)
        // A round control brings the rim of its target with it: between what is seen of two of them there is one gap, as everywhere.
        fun from(count: Int) = before.roundToPx() - (if (count == 0) 0 else rim) + first.take(count).sumOf { it.width } + (if (count == 0) 0 else gap - rim)
        val edge = constraints.maxWidth - after.roundToPx() + (if (round) rim else 0)
        val to = if (last == null) constraints.maxWidth - after.roundToPx() else edge - last.width - (if (round) gap - rim else gap)
        val main = pieces[lead.size].firstOrNull()
        val need = least?.roundToPx() ?: main?.minIntrinsicWidth(high) ?: 0
        val stay = leadThatFits(first.size, need) { to - from(it) }
        val rest = main?.measure(Constraints(maxWidth = (to - from(stay)).coerceAtLeast(0), maxHeight = high))
        layout(constraints.maxWidth, high) {
            var x = before.roundToPx() - rim
            for (piece in first.take(stay)) {
                piece.placeRelative(x, (high - piece.height) / 2)
                x += piece.width
            }
            rest?.placeRelative(from(stay), (high - rest.height) / 2)
            last?.placeRelative(edge - last.width, (high - last.height) / 2)
        }
    }
}

/** What a round control's target has on each side of what is seen of it. */
internal val RIM = (Measure.target - Measure.line) / 2

/** How many of [count] leading controls stay where what follows them needs [least]: the last one goes first. [left] is what is left for
 * it beside so many of them. */
internal fun leadThatFits(count: Int, least: Int, left: (Int) -> Int): Int = (count downTo 1).firstOrNull { left(it) >= least } ?: 0

/** What leads the row: the other form of what goes on in the tab, and Add. */
internal fun lead(state: WorkspaceState, session: Session, resting: Boolean): List<@Composable () -> Unit> =
    listOf({ FormSwitch(state, session) }, { AddControl(state, session, resting) })

/** What can be put into the program's line besides what is typed: the clipboard, a file, a photo, or a longer command that is written
 * first. While the menu is up it has the window's focus, so a row asks only whether this is still the same Terminal. Add is dim where the
 * keys are ([resting]) and nothing of this can be done either, and not for every moment without the computer. */
@Composable
private fun AddControl(state: WorkspaceState, session: Session, resting: Boolean) {
    var open by remember(session) { mutableStateOf(false) }
    val context = LocalContext.current
    val here = Target(session)
    val waits = session.draft.lineSequence().firstOrNull { it.isNotBlank() }?.trim()
    Box {
        RoundControl(G.Plus, t(R.string.key_attach), tag = "terminal-attach", enabled = !session.over && (here.valid || !resting)) { open = true }
        MenuPopup(open, { open = false }) {
            val words = open && (session.acceptsInput || session.waitingForGrid) && context.holdsWords()
            group {
                item(t(R.string.paste), G.ClipboardPaste, "terminal-paste", enabled = here.valid && words) {
                    session.view?.let { view -> if (here.valid) state.paste(session, view.context.pasted()) }
                }
                item(t(R.string.keys_file), G.File, "attach-file", enabled = here.valid) { if (here.valid) state.attaching = Attaching(here, false) }
                item(t(R.string.keys_photo), G.Image, "attach-photo", enabled = here.valid) { if (here.valid) state.attaching = Attaching(here, true) }
            }
            group { item(t(R.string.keys_compose), G.SquarePen, "compose", note = waits, enabled = here.valid) { if (here.valid) session.openCommand() } }
        }
    }
}

/** Whether there are words in the clipboard, asked without reading them: Android tells the person of every reading. */
private fun Context.holdsWords(): Boolean {
    val clip = getSystemService(ClipboardManager::class.java)?.primaryClipDescription ?: return false
    return clip.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) || clip.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)
}

/** Its program has ended, and nothing can be typed any more. */
internal val Session.over get() = ended || facts.exitCode != null

/** Nothing can be typed, and it has been so for a moment. A tab that is opened with its program ended, or while its computer is away,
 * is so from the start. */
@Composable
private fun resting(session: Session): Boolean {
    val away = lasting(!session.host.online, session.host)
    return lasting(!session.acceptsInput && !session.waitingForGrid, session, already = away || session.over)
}

/** Tells [content] where a hinge that stands upright parts it: how far the first half goes, and what lies between it and the second.
 * Nothing where the screen is one, or where a half would have no room for what is always there. */
@Composable
internal fun AtHinge(content: @Composable (Pair<Dp, Dp>?) -> Unit) {
    val hinge = LocalFold.current?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL && it.isSeparating }?.bounds
    var start by remember { mutableIntStateOf(0) }
    var wide by remember { mutableIntStateOf(0) }
    Box(if (hinge == null) Modifier else Modifier.fillMaxWidth().onGloballyPositioned {
        start = it.positionInWindow().x.toInt()
        wide = it.size.width
    }) {
        content(if (hinge == null) null else with(LocalDensity.current) {
            val before = (hinge.left - start).toDp() - 3.dp
            val after = (hinge.right - start).toDp() + 3.dp
            (before to after - before).takeIf { before >= HALF && wide.toDp() - after >= HALF }
        })
    }
}

/** The least a half of the row measures beside a hinge. */
private val HALF = 180.dp

/** Keeps what cannot be parted, a field or a line, on the longer side of a hinge that stands upright. It is the same piece with a hinge and
 * without: a field that is written in as the phone is folded keeps its keyboard. */
@Composable
internal fun BesideHinge(content: @Composable () -> Unit) = AtHinge { halves ->
    Layout(content, Modifier.fillMaxWidth()) { pieces, constraints ->
        val wide = constraints.maxWidth
        val before = halves?.first?.roundToPx() ?: wide
        val after = if (halves == null) wide else (halves.first + halves.second).roundToPx()
        val first = before >= wide - after
        val room = if (first) before else wide - after
        val placed = pieces.map { it.measure(Constraints(maxWidth = room)) }
        layout(wide, placed.maxOfOrNull { it.height } ?: 0) { for (piece in placed) piece.placeRelative(if (first) 0 else after, 0) }
    }
}
