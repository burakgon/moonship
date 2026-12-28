package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageBitmapConfig
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.coroutines.CoroutineContext

/** A diagram or a formula of an answer, wherever it stands in this app's chats: what is drawn of it, or why nothing is. Until either is known its text stands as
 * it was written. */
internal class ChatDrawing(val what: What, val text: String, why: NotDrawn?) {
    /** A diagram, a formula on lines of its own, or one in a line. */
    enum class What(val word: String) { Diagram("diagram"), Block("block"), Line("line") }

    /** The colours one is drawn in, those of the words around it. */
    data class Colors(
        val dark: Boolean,
        /** What it lies on: a card of the chat. */
        val paper: Int,
        val ink: Int,
        val accent: Int,
    )

    var drawn by mutableStateOf<Drawing?>(null)
        private set
    var why by mutableStateOf(why)
        private set
    /** Its text stands in place of its picture. */
    var asText by mutableStateOf(false)
    /** The colours it was drawn in, and those it was asked for in. */
    var colors: Colors? = null
        private set
    var asked: Colors? = null
    /** When it was last to be seen. */
    var used = 0L
    /** The pictures painted of it last: in the words of an answer, and in a heading, a table or a quote. */
    var pictures: List<ImageBitmap> = emptyList()

    fun take(made: Drawn, colors: Colors) {
        // Whatever came of it, in these colours it did.
        this.colors = colors
        if (asked == colors) asked = null
        when (made) {
            is Drawing -> {
                pictures = emptyList()
                drawn = made
                why = null
            }
            // What was drawn stays.
            is NotDrawn -> if ((drawn?.weight ?: 0) == 0) {
                drawn = null
                why = made
            }
        }
    }

    /** It may be tried again. */
    fun forget() {
        why = null
        colors = null
    }

    /** Lets go of what is in its picture, but not of the room that takes: it is drawn again once it is seen. */
    fun rest() {
        colors = null
        pictures = emptyList()
        drawn = drawn?.room()
    }
}

/** Has the diagrams and the formulas of the chats drawn, by `draw/`, a library in this app: those asked for last first, for they are seen soonest. It is used on
 * the main thread alone. */
internal class ChatDrawings(
    private val scope: CoroutineScope,
    /** Where they are drawn and painted, away from the main thread: several at once, for one that takes too long is not waited for. */
    private val beside: CoroutineContext,
    /** Milliseconds that only go on. */
    private val clock: () -> Long,
    private val draw: (ChatDrawing.What, String, ChatDrawing.Colors) -> Drawn,
    /** A picture of one, so many pixels wide and high; none where there is no memory for it. */
    private val paint: (Drawing, wide: Int, high: Int) -> ImageBitmap?,
    /** How long a diagram is waited for, in milliseconds: the library gives itself less. */
    private val patience: Long = 3_000,
) {
    private data class Key(val what: ChatDrawing.What, val text: String)
    private class Ask(val one: ChatDrawing, val colors: ChatDrawing.Colors)

    private val kept = LinkedHashMap<Key, ChatDrawing>()
    private val waiting = ArrayList<Ask>()
    /** Counted up as some are drawn, and which are under way. */
    private var last = 0
    private var under = 0
    /** The pixels of all pictures that are kept. */
    var painted = 0L
        private set

    /** The diagram or the formula of a text. */
    fun one(what: ChatDrawing.What, text: String): ChatDrawing = kept.getOrPut(Key(what, text)) {
        val longest = if (what == ChatDrawing.What.Diagram) DIAGRAM else FORMULA
        ChatDrawing(what, text, NotDrawn.Large.takeIf { text.length > longest || text.toByteArray().size > longest })
    }.also { it.used = clock() }

    /** Has one drawn, where it is not in these colours yet. The picture it has stays until then. */
    fun ask(one: ChatDrawing, colors: ChatDrawing.Colors) {
        one.used = clock()
        if (one.colors == colors || one.asked == colors || one.why != null) return
        one.asked = colors
        waiting += Ask(one, colors)
        next()
    }

    /** Has all drawn again that were not for no fault of theirs: a formula among words has no Try Again of its own. */
    fun tryAgain() {
        for (one in kept.values.filter { it.why == NotDrawn.Failed }) {
            val colors = one.colors ?: continue
            one.forget()
            ask(one, colors)
        }
    }

    /** Has [one] drawn again that took too long, and no other: that may take as long once more. */
    fun tryAgain(one: ChatDrawing) {
        val colors = one.colors?.takeIf { one.why == NotDrawn.Slow } ?: return tryAgain()
        one.forget()
        ask(one, colors)
    }

    private fun next() {
        if (under != 0) return
        // One asked for in other colours since is drawn in those alone.
        waiting.removeAll { it.one.asked != it.colors }
        val first = waiting.lastOrNull() ?: return
        val alone = first.one.what == ChatDrawing.What.Diagram
        val asks = if (alone) listOf(first) else waiting.takeLast(TOGETHER).asReversed().takeWhile { it.one.what != ChatDrawing.What.Diagram }
        waiting.subList(waiting.size - asks.size, waiting.size).clear()
        val mine = ++last
        under = mine
        scope.launch { done(mine, asks, withContext(beside) { asks.map { draw(it.one.what, it.one.text, it.colors) } }) }
        // One that takes far longer than it may is given up, and the others go on beside it.
        if (alone) scope.launch {
            delay(patience)
            done(mine, asks, listOf(NotDrawn.Slow))
        }
    }

    private fun done(mine: Int, asks: List<Ask>, made: List<Drawn>) {
        if (under != mine) return
        under = 0
        asks.forEachIndexed { at, ask -> ask.one.take(made[at], ask.colors) }
        sweep()
        next()
    }

    /** Those not seen for longest let go of their pictures, once there are too many. One that is in sight has it drawn again at once. */
    private fun sweep() {
        val full = kept.values.filter { (it.drawn?.weight ?: 0) > 0 }
        if (full.size > ONES || full.sumOf { it.drawn?.weight ?: 0 } > WEIGHT) {
            val before = clock() - 20_000
            for (one in full.sortedBy { it.used }.take(full.size / 3)) if (one.used < before) one.rest()
        }
        if (kept.size > TEXTS) for (key in kept.entries.sortedBy { it.value.used }.take(kept.size / 3).map { it.key }) kept -= key
    }

    // Pictures.

    /** A picture of it that was painted so many pixels wide and high, while that is kept. */
    fun kept(one: ChatDrawing, wide: Int, high: Int): ImageBitmap? = one.pictures.firstOrNull { it.width == wide && it.height == high }

    /** The same, painted at once where it is not there: of a formula, for that takes no time. What shows one holds it itself. */
    fun picture(one: ChatDrawing, wide: Int, high: Int): ImageBitmap? {
        val drawn = one.drawn?.takeIf { it.weight > 0 } ?: return null
        return kept(one, wide, high) ?: paint(drawn, wide, high)?.also { keep(one, it) }
    }

    /** The same, painted beside the main thread: of a diagram. */
    suspend fun painted(one: ChatDrawing, wide: Int, high: Int): ImageBitmap? {
        val drawn = one.drawn?.takeIf { it.weight > 0 } ?: return null
        kept(one, wide, high)?.let { return it }
        val made = withContext(beside) { paint(drawn, wide, high) }
        if (made != null && one.drawn === drawn) keep(one, made)
        return made
    }

    private fun keep(one: ChatDrawing, picture: ImageBitmap) {
        painted -= pixels(one)
        one.pictures = one.pictures.takeLast(1) + picture
        painted += pixels(one)
        if (painted <= PICTURES) return
        // Counted anew: some went with what they show, or with those that are kept no more.
        painted = kept.values.sumOf(::pixels)
        if (painted <= PICTURES) return
        // The pictures of those not seen for longest go: half of all, so that this is seldom.
        for (other in kept.values.sortedBy { it.used }) {
            painted -= pixels(other)
            other.pictures = emptyList()
            if (painted <= PICTURES / 2) break
        }
    }

    /** A picture of one colour has a quarter of another's: it takes that much of the memory. */
    private fun pixels(one: ChatDrawing): Long =
        one.pictures.sumOf { it.width.toLong() * it.height / if (it.config == ImageBitmapConfig.Alpha8) 4 else 1 }

    companion object {
        /** The longest text that is drawn, in bytes: a diagram's, and a formula's. */
        const val DIAGRAM = 64 shl 10
        const val FORMULA = 8 shl 10
        /** How many are kept, how much there is to paint in all of them, and of how many texts it is known what came of them. */
        const val ONES = 600
        const val WEIGHT = 60_000
        const val TEXTS = 6_000
        /** The most pixels all pictures that are kept have together. */
        const val PICTURES = 48_000_000L
        /** How many formulas are drawn at once: they take no time. */
        const val TOGETHER = 32

        /** The app's own. */
        val shared by lazy {
            ChatDrawings(CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate), Dispatchers.IO, android.os.SystemClock::uptimeMillis,
                DrawingPainter::drawn, DrawingPainter::picture)
        }
    }
}
