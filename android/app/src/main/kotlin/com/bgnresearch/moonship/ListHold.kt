package com.bgnresearch.moonship

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.LayoutAwareModifierNode
import androidx.compose.ui.node.LayoutModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.TraversableNode
import androidx.compose.ui.node.findNearestAncestor
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.node.invalidateMeasurement
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.unit.Constraints
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

/** Keeps what is read in its place while a row of a [list] that is laid out from its end, as a chat's is, takes another height: by itself all that stands over
 * the change would move. While the end is followed ([follows]) that is what is wanted. */
internal class ListHold(private val list: LazyListState, private val top: TopHold? = null, private val follows: () -> Boolean) {
    /** Where the list stands. */
    var place: LayoutCoordinates? = null

    /** Whether what stands [at] a place is to keep its upper edge there: that is in sight or under it. Where it lies over the list's upper edge, what follows it is
     * read, and that stays by itself. What [grows] at its end keeps it for as long as that end is in sight or under it. */
    fun keeps(at: LayoutCoordinates?, grows: Boolean = false): Boolean {
        val own = place?.takeIf { it.isAttached } ?: return false
        if (at == null || !at.isAttached || follows()) return false
        return own.localPositionOf(at, Offset(0f, if (grows) at.size.height.toFloat() else 0f)).y >= 0f
    }

    /** What keeps its upper edge is higher by so many pixels as it is laid out next. */
    fun grows(by: Int) {
        val more = by - (top?.takes(by) ?: 0)
        // A list that is moving goes on: only what is over its end is asked for as a place of its own, which ends that.
        val left = if (list.isScrollInProgress && more != 0) more - list.dispatchRawDelta(more.toFloat()).roundToInt() else more
        if (left != 0) list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset + left)
    }

    /** [rows] come in the place of those laid out, from the item [ahead] on, and what is read stays where it is: the topmost row in sight, or the next one that is
     * left. By itself a list laid out from its end keeps the lowest, or the space under that ([sure]: then its hold is none). What moves it now goes on, and ends for no place. The key of the topmost
     * where none is left. */
    fun keep(rows: List<ChatRow>, ahead: Int, sure: Boolean = false): String? {
        val seen = list.layoutInfo
        val sight = seen.visibleItemsInfo.filter { it.offset + it.size > 0 && it.offset < seen.viewportEndOffset - seen.afterContentPadding }
        val top = sight.lastOrNull() ?: return null
        val places = HashMap<Any, Int>(rows.size * 2)
        rows.forEachIndexed { at, row -> places[row.key] = at }
        val held = sight.lastOrNull { it.key in places } ?: return top.key.toString()
        val at = places.getValue(held.key)
        // Nothing came or went under it as far as the list's own hold: that does the same.
        val own = sight.firstOrNull { it.index >= list.firstVisibleItemIndex } ?: held
        val from = places[own.key]
        val same = from != null && abs(from + ahead - own.index) <= NEAR && at - from == held.index - own.index &&
            sight.all { it.index !in own.index..held.index || rows.getOrNull(from + it.index - own.index)?.key == it.key }
        if ((sure || !same) && !list.isScrollInProgress) list.requestScrollToItem(at + ahead, -held.offset)
        return null
    }

    private companion object {
        /** How far from where it was the list itself looks for a row. */
        const val NEAR = 60
    }
}

/** What may take another height by itself, as words whose formulas are drawn, or whose end is still written ([grows]): a [hold] has it keep its place. */
internal fun Modifier.heldBy(hold: ListHold?, grows: Boolean = false): Modifier = if (hold == null) this else then(HeldElement(hold, grows))

private data class HeldElement(val hold: ListHold, val grows: Boolean) : ModifierNodeElement<HeldNode>() {
    override fun create() = HeldNode(hold, grows)
    override fun update(node: HeldNode) {
        node.hold = hold
        node.grows = grows
    }
    override fun InspectorInfo.inspectableProperties() { name = "heldBy" }
}

/** The list learns of another height before that is laid out: for the one frame until then the new content stands in the room of the old. What is held in it sees to its own height: that is no
 * growth of this. */
private class HeldNode(var hold: ListHold, var grows: Boolean) : Modifier.Node(), LayoutModifierNode, LayoutAwareModifierNode, DrawModifierNode, TraversableNode {
    override val traverseKey: Any get() = HeldNode
    private var at: LayoutCoordinates? = null
    private var wide = NONE
    /** Its height as it is laid out, and the one it wants. */
    private var high = NONE
    private var wanted = NONE
    private var told = false

    override fun onPlaced(coordinates: LayoutCoordinates) { at = coordinates }
    override fun onReset() {
        at = null
        high = NONE
        told = false
    }
    override fun onDetach() = onReset()

    override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
        val placed = measurable.measure(constraints)
        wanted = placed.height
        val same = high != NONE && wide == placed.width
        if (!same || wanted != high && !Snapshot.withoutReadObservation { hold.keeps(at, grows) }) {
            if (same) findNearestAncestor()?.within(wanted - high)
            high = wanted
        } else if (wanted != high) tell()
        wide = placed.width
        return layout(wide, high) { placed.place(0, 0) }
    }

    private fun tell() {
        if (told) return
        told = true
        coroutineScope.launch {
            told = false
            val by = wanted - high
            if (high == NONE || by == 0) return@launch
            high = wanted
            findNearestAncestor()?.within(by)
            invalidateMeasurement()
            invalidateDraw()
            if (hold.keeps(at, grows)) hold.grows(by)
        }
    }

    /** What is held in it is higher by so much, and with it this and all around it. Where that is not so, it is seen as it is measured. */
    private fun within(by: Int) {
        if (high == NONE) return
        high += by
        wanted += by
        findNearestAncestor()?.within(by)
    }

    override fun ContentDrawScope.draw() {
        if (wanted > high) clipRect(-size.width, -size.height, size.width * 2) { this@draw.drawContent() } else drawContent()
    }

    companion object { private const val NONE = -1 }
}
