package com.bgnresearch.moonship

import android.graphics.Rect as Bounds
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.magnifier
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.isPrimaryPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.LayoutAwareModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.toSize
import com.bgnresearch.moonship.terminal.EdgePull
import java.text.BreakIterator
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/* A chat's words are marked over all of its messages, as if they were one text. The system's own marking ends with the text that it began in, and a list throws away what is
 * out of its sight. So here each text only tells where its characters are and draws the ground of what is marked of it; what that is, the chat's [ChatMarks] know. */

/** The place of a text that can be marked together with all others of its chat. */
@Immutable
internal data class ChatSpot(val marks: ChatMarks, val row: String, val path: List<Int> = emptyList()) {
    operator fun plus(at: Int) = copy(path = path + at)
}

/** The lines of a text as they were laid out last. */
@Stable
internal class TextLines : (TextLayoutResult) -> Unit {
    var laid by mutableStateOf<TextLayoutResult?>(null)
        private set
    override fun invoke(laid: TextLayoutResult) { this.laid = laid }
}

/** A text can be marked, where it has a [spot] in a chat. What is drawn in place of its words has no [lines]: it is marked as a whole. [sideways]: the box moves so that it
 * stands in. */
internal fun Modifier.markable(spot: ChatSpot?, lines: TextLines?, sideways: ScrollState? = null): Modifier =
    if (spot == null) this else then(ChatPieceElement(spot, lines, sideways))

private data class ChatPieceElement(val spot: ChatSpot, val lines: TextLines?, val sideways: ScrollState?) : ModifierNodeElement<ChatPieceNode>() {
    override fun create() = ChatPieceNode(spot, lines, sideways)
    override fun update(node: ChatPieceNode) = node.becomes(spot, lines, sideways)
    override fun InspectorInfo.inspectableProperties() { name = "markable" }
}

/** A text on the screen, as what is marked needs it. As long as nothing is, it does no more than stand among the chat's. */
internal class ChatPieceNode(private var spot: ChatSpot, private var lines: TextLines?, private var sideways: ScrollState?) :
    Modifier.Node(), LayoutAwareModifierNode, DrawModifierNode {
    var key = ChatMarks.Key(spot.row, spot.path)
        private set
    /** Where it stands. None as long as its row is only made ready. */
    private var at: LayoutCoordinates? = null
    private var marked: TextRange? = null
    /** The ground of that, and the lines it is of. */
    private var ground: Path? = null
    private var groundOf: TextLayoutResult? = null

    /** A finger that is held on it marks a word. */
    val hasWords get() = lines != null

    fun becomes(spot: ChatSpot, lines: TextLines?, sideways: ScrollState?) {
        if (spot.marks !== this.spot.marks) {
            this.spot.marks.views -= this
            spot.marks.views += this
        }
        this.spot = spot
        this.lines = lines
        this.sideways = sideways
        key = ChatMarks.Key(spot.row, spot.path)
        ground = null
        marked = spot.marks.part(key)
    }

    override fun onAttach() {
        spot.marks.views += this
        marked = spot.marks.part(key)
    }
    override fun onDetach() {
        spot.marks.views -= this
        at = null
        ground = null
        groundOf = null
    }
    override fun onPlaced(coordinates: LayoutCoordinates) { at = coordinates }

    fun shows(part: TextRange?) {
        if (part == marked) return
        marked = part
        ground = null
        invalidateDraw()
    }

    private var lit: Path? = null
    private var litOf: Pair<TextLayoutResult, String>? = null

    /** The ground of the words in it that were looked for, where it is in the row that was found. */
    private fun lit(laid: TextLayoutResult): Path? {
        val sought = spot.marks.lights()?.takeIf { it.row == key.row }?.words ?: return null
        if (litOf?.let { it.first === laid && it.second == sought } == true) return lit
        val places = laid.layoutInput.text.text.places(sought)
        litOf = laid to sought
        lit = if (places.isEmpty()) null else Path().apply { for (place in places) addPath(laid.getPathForRange(place.min, place.max)) }
        return lit
    }

    /** The middle of the first line of those words, as the [list] has it; none where they are not in it. */
    fun litAt(list: LayoutCoordinates): Float? {
        val at = at?.takeIf { it.isAttached } ?: return null
        val laid = lines?.laid ?: return null
        val sought = spot.marks.lights()?.takeIf { it.row == key.row }?.words ?: return null
        val line = laid.layoutInput.text.text.places(sought).firstOrNull()?.let { laid.getLineForOffset(it.min) } ?: return null
        return list.localPositionOf(at, Offset(0f, (laid.getLineTop(line) + laid.getLineBottom(line)) / 2)).y
    }

    /** What is read aloud, where it is in this text or beside it in one row. */
    private fun light(): AloudReading.Light? = spot.marks.aloud()?.takeIf { it.row == key.row }?.light?.takeIf { key.path in it.block }

    /** The middle of the line that is read aloud, as the [list] has it; none where that is in another text. */
    fun aloudAt(list: LayoutCoordinates): Float? {
        val at = at?.takeIf { it.isAttached } ?: return null
        val place = light()?.places?.firstOrNull()?.takeIf { it.path == key.path } ?: return null
        val laid = lines?.laid ?: return list.localPositionOf(at, Offset(0f, at.size.height / 2f)).y
        val line = laid.getLineForOffset(place.from.coerceIn(0, laid.layoutInput.text.length))
        return list.localPositionOf(at, Offset(0f, (laid.getLineTop(line) + laid.getLineBottom(line)) / 2)).y
    }

    /** Whether a press at a point of the [list] is one on a link in it, or on a file. */
    fun leads(point: Offset, list: LayoutCoordinates): Boolean {
        val text = lines?.laid?.layoutInput?.text ?: return false
        val near = offset(point, list)
        return text.leads(max(0, near - 1), minOf(near + 1, text.length))
    }

    /** Where a press at a point of the [list] leads: to that link, or to that file. */
    fun target(point: Offset, list: LayoutCoordinates): String? {
        val text = lines?.laid?.layoutInput?.text ?: return null
        val near = offset(point, list)
        return text.target(max(0, near - 1), minOf(near + 1, text.length))
    }

    private fun ContentDrawScope.aloud(light: AloudReading.Light) {
        val marks = spot.marks
        drawRect(marks.block)
        val laid = lines?.laid ?: return
        val length = laid.layoutInput.text.length
        for (place in light.places) if (place.path == key.path && place.from < length)
            // A sentence is lit less than a word is.
            drawPath(laid.getPathForRange(place.from, minOf(place.to, length)), marks.word, if (light.word) 1f else .5f)
    }

    override fun ContentDrawScope.draw() {
        light()?.let { aloud(it) }
        lines?.laid?.let(::lit)?.let { drawPath(it, FOUND_TINT) }
        val laid = if (marked == null) null else lines?.laid
        if (laid != null) ground(laid)?.let { drawPath(it, spot.marks.ground) }
        drawContent()
        if (marked != null && lines == null) drawRect(spot.marks.ground)
    }

    private fun ground(laid: TextLayoutResult): Path? {
        val marked = marked ?: return null
        val length = laid.layoutInput.text.length
        if (ground == null || groundOf !== laid) ground = laid.getPathForRange(minOf(marked.min, length), minOf(marked.max, length))
        groundOf = laid
        return ground
    }

    /** What of it is in sight, as the [list] has it. */
    fun sight(list: LayoutCoordinates): Rect? {
        val at = at?.takeIf { it.isAttached } ?: return null
        // Read where a handle is drawn: that goes along then as the text moves in its box.
        sideways?.value
        return list.localBoundingBoxOf(at).takeIf { it.width > 0 && it.height > 0 }
    }

    /** What of it is marked and in sight. */
    fun marked(list: LayoutCoordinates): Rect? {
        if (marked == null) return null
        val seen = sight(list) ?: return null
        val laid = lines?.laid ?: return seen
        val own = ground(laid)?.getBounds()?.takeIf { it.width > 0 } ?: return null
        return own.translate(list.localPositionOf(at ?: return null, Offset.Zero)).intersect(seen).takeIf { it.width > 0 && it.height > 0 }
    }

    /** The number of the character before which that point of the [list] is. */
    fun offset(point: Offset, list: LayoutCoordinates): Int {
        val at = at?.takeIf { it.isAttached } ?: return 0
        val own = at.localPositionOf(list, point)
        val laid = lines?.laid ?: return if (own.y < at.size.height / 2f) 0 else spot.marks.length(key)
        return laid.getOffsetForPosition(own)
    }

    /** The word that a point of the [list] is on; of anything else the character. None where its line is empty. */
    fun word(point: Offset, list: LayoutCoordinates): TextRange? {
        val laid = lines?.laid ?: return null
        val own = (at ?: return null).localPositionOf(list, point)
        val line = laid.getLineForVerticalPosition(own.y)
        val start = laid.getLineStart(line)
        val end = laid.getLineEnd(line, visibleEnd = true)
        if (start >= end) return null
        // The place nearest to it can be the one after its character.
        val near = laid.getOffsetForPosition(own)
        val on = (if (near > start && laid.getBoundingBox(near - 1).let { own.x >= it.left && own.x < it.right }) near - 1 else near).coerceIn(start, end - 1)
        val word = laid.getWordBoundary(on)
        if (!word.collapsed && on in word.min until word.max) return word
        val signs = BreakIterator.getCharacterInstance().apply { setText(laid.layoutInput.text.text) }
        val from = if (signs.isBoundary(on)) on else signs.preceding(on)
        return TextRange(from, signs.following(from))
    }

    /** The edge of its line before the character with that number, in the [list]; for the end of what is marked ([last]) the one after the character before it. None where it is
     * not in sight. */
    fun edge(offset: Int, last: Boolean, list: LayoutCoordinates): Rect? {
        val seen = sight(list) ?: return null
        val at = at ?: return null
        val laid = lines?.laid
        val (x, top, bottom) = if (laid == null) Triple(if (last) at.size.width.toFloat() else 0f, 0f, at.size.height.toFloat()) else {
            val place = offset.coerceIn(0, laid.layoutInput.text.length)
            val line = laid.getLineForOffset(if (last) max(0, place - 1) else place)
            // The end of a line that goes on is the beginning of the next one.
            val x = if (laid.getLineForOffset(place) == line) laid.getHorizontalPosition(place, usePrimaryDirection = true) else laid.getLineRight(line)
            Triple(x, laid.getLineTop(line), laid.getLineBottom(line))
        }
        val foot = list.localPositionOf(at, Offset(x, bottom))
        if (foot.y < seen.top || foot.y > seen.bottom + 1 || foot.x < seen.left - 1 || foot.x > seen.right + 1) return null
        return Rect(foot.x, foot.y - (bottom - top), foot.x, foot.y)
    }
}

/** The finger that marks the words of a chat, over the [list] of its rows, and what it leaves: a handle at each end, and the tools beside it. */
@Stable
internal class ChatMarking(
    val marks: ChatMarks, private val list: LazyListState, private val scope: CoroutineScope, private val density: Density, private val view: View,
) : ActionMode.Callback2() {
    /** What it says to the person, and what the finger feels. */
    var says: (Int) -> Unit = {}
    var feels: (HapticFeedbackType) -> Unit = {}
    /** Quotes what is marked in the field. None where there is none to write in. */
    var quotes: (() -> Unit)? = null
    /** Whether what is held on a link or on a file has a menu of its own here, and the one that has it now. */
    var offers = false
    var link by mutableStateOf<HeldLink?>(null)
    /** A link or a file that a finger was held on, and where, as all of the chat has it. */
    data class HeldLink(val target: String, val at: Offset)
    /** Where the list stands, and all of the chat. What is told of places here is told as the list has them. */
    private var box: LayoutCoordinates? = null
    private var all: LayoutCoordinates? = null
    /** What stays marked, wherever the finger goes: the word that it came down on, or the other end. None while no finger marks. */
    private var held: ChatMarks.Span? = null
    private var finger = Offset.Zero
    /** From it to the end that it has: a handle is taken hold of under its line. */
    private var off = Offset.Zero
    /** In the middle of the line to which it marks: that is seen larger. */
    var loupe by mutableStateOf(Offset.Unspecified)
        private set
    private val pull = EdgePull(90f, 420f, 1200f)
    private var going: Job? = null
    private var tools: ActionMode? = null
    /** What came down in the list last. */
    private var pressed: PointerInputChange? = null
    /** It was marked with a mouse: there is a keyboard beside that. */
    var mouse by mutableStateOf(false)
        private set

    /** An end of what is marked, by the edge of its line. */
    private class End(val last: Boolean, val line: Rect) {
        /** The middle of its handle, which hangs under that. */
        fun grip(size: Float) = Offset(line.left + if (last) size else -size, line.bottom + size)
    }

    private fun ends(): List<End> {
        val box = box?.takeIf { it.isAttached } ?: return emptyList()
        val (first, last) = marks.span ?: return emptyList()
        return listOfNotNull(marks.views.firstNotNullOfOrNull { if (it.key == first.text) it.edge(first.offset, false, box) else null }?.let { End(false, it) },
            marks.views.firstNotNullOfOrNull { if (it.key == last.text) it.edge(last.offset, true, box) else null }?.let { End(true, it) })
    }

    /** Where the list begins, as all of the chat has it. */
    private fun corner(): Offset = box?.takeIf { it.isAttached }?.let { all?.takeIf { it.isAttached }?.localPositionOf(it, Offset.Zero) } ?: Offset.Zero

    /** How far what lights up in a [row] is over the middle of the list; none where nothing does. */
    fun lit(row: String): Float? {
        val box = box?.takeIf { it.isAttached } ?: return null
        return marks.views.filter { it.key.row == row }.mapNotNull { it.litAt(box) }.minOrNull()?.let { box.size.height / 2f - it }
    }

    // Under the finger. Before anything else in the chat hears of one, this does: one that marks is of no use to the rest.

    /** For all of the chat: a handle hangs under its line, also over what stands under the list. A finger that comes down beside the list takes the mark away. */
    val around = Modifier.onPlaced { all = it }.onPreviewKeyEvent(::keyed).pointerInput(this) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            if (!marks.stands || down.isConsumed) return@awaitEachGesture
            val corner = corner()
            val point = down.position - corner
            val size = GRIP.toPx()
            val end = ends().map { it to (it.grip(size) - point) }.filter { (_, far) -> max(abs(far.x), abs(far.y)) <= HOLD.toPx() }
                .minByOrNull { (_, far) -> far.getDistanceSquared() }?.first
            if (end != null) {
                down.consume()
                take(end, point)
                follow(down, corner, trembles = false)
            } else if (box?.let { Rect(Offset.Zero, it.size.toSize()).contains(point) } != true) marks.clear()
        }
    }

    /** For the list: a finger that is held on a word there marks it, and goes on from there. */
    val touch = Modifier.onPlaced { box = it }.pointerInput(this) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            // One that only trembles on a word marks that alone.
            if (!down.isConsumed && begins(down)) follow(down, Offset.Zero, trembles = down.type != PointerType.Mouse)
        }
    }

    /** Marks as far as the finger goes that came [down], until it is lifted. The list begins at that [corner] of what hears it. */
    private suspend fun AwaitPointerEventScope.follow(down: PointerInputChange, corner: Offset, trembles: Boolean) {
        var rests = trembles
        try {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                event.changes.forEach { it.consume() }
                val change = event.changes.firstOrNull { it.id == down.id }
                if (change == null || !change.pressed) break
                rests = rests && (change.position - down.position).getDistance() <= viewConfiguration.touchSlop
                if (!rests) goes(change.position - corner)
            }
        } finally {
            letGo()
        }
    }

    /** A keyboard copies what is marked as well. */
    private fun keyed(event: KeyEvent): Boolean {
        if (!marks.stands || event.type != KeyEventType.KeyDown) return false
        when {
            event.key == Key.Copy || event.key == Key.C && event.isCtrlPressed -> copy()
            event.key == Key.Escape -> marks.clear()
            else -> return false
        }
        return true
    }

    /** Whether the finger that came [down] marks from here on: it stayed on a word. A mouse marks what it is drawn over, without waiting, and pressed twice a word. */
    private suspend fun AwaitPointerEventScope.begins(down: PointerInputChange): Boolean {
        // One that stops the list is the list's.
        val stops = list.isScrollInProgress
        val mouse = down.type == PointerType.Mouse
        if (mouse && !currentEvent.buttons.isPrimaryPressed) return false
        val slop = viewConfiguration.touchSlop.let { if (mouse) it / 4 else it }
        val twice = mouse && pressed?.let {
            down.uptimeMillis - it.uptimeMillis < viewConfiguration.doubleTapTimeoutMillis && (down.position - it.position).getDistance() <= slop
        } == true
        pressed = down
        // Whether it went on, once it did. False where it is lifted, or another one came.
        suspend fun AwaitPointerEventScope.goesOn(): Boolean {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id }
                if (change == null || change.isConsumed || event.changes.size > 1) return false
                if (!change.pressed) {
                    if (!stops) tapped(change)
                    return false
                }
                if ((change.position - down.position).getDistance() > slop) return true
            }
        }
        val gone = if (mouse) twice || goesOn() else withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { goesOn() }
        if (stops || gone != if (mouse) true else null) return false
        if (offers && !mouse) on(down.position)?.let { (text, box) -> text.target(down.position, box) }?.let { target ->
            feels(HapticFeedbackType.LongPress)
            link = HeldLink(target, down.position + corner())
            // Neither the link nor the list hears of this finger any more.
            do { val event = awaitPointerEvent(PointerEventPass.Initial).also { it.changes.forEach(PointerInputChange::consume) } } while (event.changes.any { it.pressed })
            return false
        }
        val held = on(down.position)?.let { (text, box) ->
            val word = if (mouse && !twice) text.offset(down.position, box).let { TextRange(it, it) } else text.word(down.position, box)
            word?.let { ChatMarks.Span(ChatMarks.Place(text.key, it.min), ChatMarks.Place(text.key, it.max)) }
        }
        if (held == null) {
            marks.clear()
            return false
        }
        if (!mouse) feels(HapticFeedbackType.LongPress)
        this@ChatMarking.mouse = mouse
        begin(held, down.position, Offset.Zero)
        return true
    }

    /** A tap while something is marked: on that the tools come or go, beside it the mark goes. What is there is pressed then as ever. */
    private fun tapped(up: PointerInputChange) {
        val box = box ?: return
        if (!marks.stands) return reads(up)
        val near = with(density) { NEAR.toPx() }
        if (marks.views.none { it.marked(box)?.inflate(near)?.contains(up.position) == true }) return marks.clear()
        up.consume()
        if (tools == null) showTools() else hideTools()
    }

    /** A tap on a word of the answer that is read aloud: it goes on from there. */
    private fun reads(up: PointerInputChange) {
        val reading = marks.aloud() ?: return
        val (text, box) = on(up.position) ?: return
        if (text.key.row != reading.row || text.leads(up.position, box)) return
        val word = text.word(up.position, box) ?: return
        if (reading.press(text.key.path, word.min)) up.consume()
    }

    /** How far from the top of the list the line is that is read aloud; none where no row of it is there. */
    fun aloud(): Float? {
        val box = box?.takeIf { it.isAttached } ?: return null
        return marks.views.firstNotNullOfOrNull { it.aloudAt(box) }
    }
    val high: Int get() = box?.takeIf { it.isAttached }?.size?.height ?: 0

    private fun take(end: End, point: Offset) {
        val (first, last) = marks.span ?: return
        val other = if (end.last) first else last
        begin(ChatMarks.Span(other, other), point, end.line.center - point)
    }

    private fun begin(held: ChatMarks.Span, point: Offset, off: Offset) {
        hideTools()
        this.held = held
        this.off = off
        finger = point
        pull.begin(point.y / density.density)
        extend()
    }

    private fun goes(to: Offset) {
        finger = to
        if (extend()) feels(HapticFeedbackType.TextHandleMove)
        pull.move(to.y / density.density, 0f, (box ?: return).size.height / density.density)
        if (pull.pulls && going?.isActive != true) going = scope.launch { goOn() }
    }

    /** Near an edge the list goes on under the finger, and the mark with it, for as long as it stays there. */
    private suspend fun goOn() {
        var before = 0L
        while (pull.pulls) withFrameNanos { now ->
            // What it is on by now, as the list was laid out last. Then that goes on, in this same picture.
            extend()
            if (before != 0L) (pull.pace * density.density * (now - before).coerceAtMost(LATE) / 1e9f).let { list.dispatchRawDelta(if (list.layoutInfo.reverseLayout) -it else it) }
            before = now
        }
    }

    /** Marks as far as the finger is, and what it began with. Whether that is other than before. */
    private fun extend(): Boolean {
        val held = held ?: return false
        val box = box?.takeIf { it.isAttached } ?: return false
        val (text, seen) = nearest(finger + off, box) ?: return false
        val point = (finger + off).let { Offset(it.x.coerceIn(seen.left, seen.right), it.y.coerceIn(seen.top, max(seen.top, seen.bottom - 1))) }
        val here = ChatMarks.Place(text.key, text.offset(point, box))
        val first = if (marks.compare(here, held.first) < 0) here else held.first
        val last = if (marks.compare(held.last, here) < 0) here else held.last
        loupe = Offset(point.x, text.edge(here.offset, here == last, box)?.center?.y ?: point.y)
        // The ends may pass each other, and something stays between them.
        if (first == last || marks.span == ChatMarks.Span(first, last)) return false
        marks.mark(first, last)
        return true
    }

    private fun letGo() {
        held = null
        pull.end()
        going?.cancel()
        loupe = Offset.Unspecified
        if (marks.stands && box?.isAttached == true) showTools()
    }

    /** The text nearest to a point, with what of it is in sight: over all by how high they stand. */
    private fun nearest(point: Offset, box: LayoutCoordinates): Pair<ChatPieceNode, Rect>? =
        marks.views.mapNotNull { text -> text.sight(box)?.let { text to it } }.minByOrNull { (_, seen) ->
            max(0f, max(seen.top - point.y, point.y - seen.bottom)) * 1000 + max(0f, max(seen.left - point.x, point.x - seen.right))
        }

    /** The text whose words a finger is on. */
    private fun on(point: Offset): Pair<ChatPieceNode, LayoutCoordinates>? {
        val box = box?.takeIf { it.isAttached } ?: return null
        val (text, seen) = nearest(point, box) ?: return null
        return if (text.hasWords && seen.inflate(with(density) { NEAR.toPx() }).contains(point)) text to box else null
    }

    // What is over the list then.

    /** Where a finger takes hold of the handle at that end begins, as all of the chat has it. */
    fun hold(last: Boolean): IntOffset {
        list.layoutInfo
        val end = ends().firstOrNull { it.last == last } ?: return IntOffset(OUT, OUT)
        return with(density) { end.grip(GRIP.toPx()) + corner() - Offset(HOLD.toPx(), HOLD.toPx()) }.round()
    }

    /** Of what is seen larger, the middle, as all of the chat has it. */
    fun glass(): Offset = loupe.let { if (it.isSpecified) it + corner() else it }

    /** The handles are drawn as the system draws them: a drop that hangs from each end. */
    fun DrawScope.handles(color: Color) {
        // They go along with the list.
        list.layoutInfo
        val size = GRIP.toPx()
        val corner = corner()
        for (end in ends()) {
            val middle = end.grip(size) + corner
            drawCircle(color, size, middle)
            drawRect(color, Offset(if (end.last) middle.x - size else middle.x, middle.y - size), Size(size, size))
        }
    }

    /** What is marked goes on with its text, and the tools beside it. */
    suspend fun follows() = snapshotFlow { list.layoutInfo to marks.span }.collect { tools?.invalidateContentRect() }

    fun hideTools() {
        val old = tools
        tools = null
        old?.finish()
    }

    private fun showTools() {
        if (tools == null) tools = view.startActionMode(this, ActionMode.TYPE_FLOATING)
        tools?.invalidateContentRect()
    }

    override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
        if (quotes != null) menu.add(0, R.id.chat_quote, 0, R.string.chat_quote)
        menu.add(0, android.R.id.copy, 1, R.string.copy)
        menu.add(0, android.R.id.shareText, 2, R.string.share)
        menu.add(0, android.R.id.selectAll, 3, R.string.live_select_all)
        return true
    }
    override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false
    override fun onDestroyActionMode(mode: ActionMode) { if (tools === mode) tools = null }
    override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
        when (item.itemId) {
            R.id.chat_quote -> quotes?.invoke()
            android.R.id.copy -> copy()
            android.R.id.shareText -> if (!view.context.share(marks.copied)) says(R.string.failure_overflow)
            android.R.id.selectAll -> marks.markAll()
            else -> return false
        }
        return true
    }

    fun copy() {
        if (!view.context.copies(marks.copied)) return says(R.string.failure_overflow)
        marks.clear()
        says(R.string.copied)
    }

    override fun onGetContentRect(mode: ActionMode, view: View, outRect: Bounds) {
        val box = box?.takeIf { it.isAttached }
        val seen = if (box == null) emptyList() else marks.views.mapNotNull { it.marked(box) }
        // Nothing of it is in sight: the tools wait beyond every edge until it is.
        if (box == null || seen.isEmpty()) return outRect.set(0, OUT, 0, OUT)
        val from = box.localToRoot(Offset(seen.minOf { it.left }, seen.minOf { it.top }))
        val to = box.localToRoot(Offset(seen.maxOf { it.right }, seen.maxOf { it.bottom }))
        outRect.set(from.x.roundToInt(), from.y.roundToInt(), to.x.roundToInt(), to.y.roundToInt())
    }

    companion object {
        /** Half of a handle as it is seen, and of the room in which a finger takes hold of it. */
        private val GRIP = 12.dp
        val HOLD = 24.dp
        /** So near to words a finger is on them. */
        private val NEAR = 4.dp
        /** A picture that came late, in ns: the list does not leap for it. */
        private const val LATE = 50_000_000L
        private const val OUT = -100_000
    }
}

/** Marks the words of what [list] shows, to be copied, shared or quoted ([quotes]). It [says] when they are copied, or are too many for that. */
@Composable
internal fun rememberMarking(marks: ChatMarks, list: LazyListState, quotes: (() -> Unit)? = null, says: (Int) -> Unit): ChatMarking {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val view = LocalView.current
    val haptic = LocalHapticFeedback.current
    val feels = prefs.haptics
    val ground = LocalTextSelectionColors.current.backgroundColor
    val marking = remember(marks, list, density, view) { ChatMarking(marks, list, scope, density, view) }
    val tint = ink.tint
    val dark = ink.dark
    SideEffect {
        marks.ground = ground
        marks.block = tint.copy(alpha = if (dark) .22f else .09f)
        marks.word = tint.copy(alpha = if (dark) .55f else .32f)
        marking.says = says
        marking.quotes = quotes
        marking.feels = { if (feels) haptic.performHapticFeedback(it) }
    }
    return marking
}

/** What lies over all of a chat while something in it is marked: the handles, and what is under the finger, larger. */
@Composable
internal fun BoxScope.MarksOver(marking: ChatMarking) {
    if (!marking.marks.stands) return
    val color = LocalTextSelectionColors.current.handleColor
    BackHandler { marking.marks.clear() }
    LaunchedEffect(marking) { marking.follows() }
    DisposableEffect(marking) { onDispose { marking.hideTools() } }
    val focus = remember { FocusRequester() }
    LaunchedEffect(marking.mouse) { if (marking.mouse) focus.requestFocus() }
    Spacer(Modifier.matchParentSize().testTag("chat-marks").then(if (marking.mouse) Modifier.focusRequester(focus).focusable() else Modifier)
        .magnifier({ marking.glass() }, { marking.glass().let { if (it.isSpecified) it - Offset(0f, 56.dp.toPx()) else it } },
            zoom = 1.25f, size = DpSize(112.dp, 48.dp), cornerRadius = 24.dp)
        .drawBehind { with(marking) { handles(color) } })
    // A handle can hang at an edge of the screen: a finger that takes it from there is not the system's Back, which would take the mark away.
    for (last in listOf(false, true))
        Spacer(Modifier.align(AbsoluteAlignment.TopLeft).absoluteOffset { marking.hold(last) }.size(ChatMarking.HOLD * 2).systemGestureExclusion())
}
