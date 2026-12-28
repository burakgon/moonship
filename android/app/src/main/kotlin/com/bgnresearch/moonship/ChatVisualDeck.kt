package com.bgnresearch.moonship

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.LayoutCoordinates
import kotlin.math.abs
import kotlin.math.max
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch

/** When a page stopped: it is loaded once more by itself, and not a second time so soon after. */
internal class PageStops {
    private var last: Long? = null

    /** It stopped [now], in ms; whether it is loaded anew by itself. */
    fun again(now: Long): Boolean {
        val soon = last?.let { now - it < SOON } == true
        last = now
        return !soon
    }

    /** A person has it tried again, or it is another one now. */
    fun forget() { last = null }

    companion object { const val SOON = 60_000L }
}

/** The place of an answer where a page stands: the page as it runs, while it does, and how it looked last. It outlives its row, which goes as it leaves the screen. */
@Stable
internal class PageSeat {
    /** None while others are nearer to what is read. */
    var web by mutableStateOf<PageWeb?>(null)
        internal set
    var picture by mutableStateOf<PagePicture?>(null)
        internal set
    /** It stopped, and once more soon after it was loaded anew: another time is for a person to say. */
    var stopped by mutableStateOf(false)
        internal set
    internal val stops = PageStops()
    /** Its picture is not how it looks now. */
    internal var stale = false
    /** Since when no row has it, in ms; none while one does. */
    internal var gone: Long? = null
}

/** How a page looked: in which colours, and which form of it. */
internal class PagePicture(val image: ImageBitmap, val stamp: String, val look: PageLook) {
    val bytes get() = image.width.toLong() * image.height * 4
}

/** The pages that run in the answers of a window: a few at a time, for each of them is a small browser. The main thread has it. */
@Stable
internal class PageDeck(private val most: Int = MOST, private val now: () -> Long = SystemClock::uptimeMillis) {
    private val awake = ArrayList<PageSeat>()
    /** Those that have a picture, the one seen last at the end. */
    private val pictures = LinkedHashSet<PageSeat>()
    /** The conversations whose pages a person had drawn, by computer and conversation, for as long as the app runs. */
    private val opened = mutableStateMapOf<String, Boolean>()

    fun isOpened(chat: String) = opened[chat] == true
    fun opens(chat: String) { opened[chat] = true }

    private val hand by lazy { Handler(Looper.getMainLooper()) }
    private val sweeps = Runnable { sweep() }

    /** A page of [seat] runs from now on, one of those of its conversation, [own]. One of them that is not among the [wanted] makes room for it, or one that is out of sight, the one that has been
     * so the longest first; where there is none, it has to wait. What stands in another conversation beside this one is none of its business. */
    fun wakes(seat: PageSeat, own: Set<PageSeat>, wanted: Collection<PageSeat>, make: () -> PageWeb) {
        if (seat.web != null) return
        while (true) {
            val mine = awake.filter { it.gone != null || it in own }
            if (mine.size < most) break
            sleeps(mine.filter { it !in wanted }.minByOrNull { it.gone ?: Long.MAX_VALUE } ?: return)
        }
        seat.web = make()
        awake += seat
    }

    /** The row of [seat] is there no more. For a while its page is kept as it is, for whoever comes right back to it. */
    fun leaves(seat: PageSeat) {
        seat.gone = now()
        val web = seat.web ?: return
        web.goes()
        hand.removeCallbacks(sweeps)
        hand.postDelayed(sweeps, RESTS)
    }

    private fun sweep() {
        for (seat in awake.filter { seat -> seat.gone?.let { now() - it >= RESTS } == true }) sleeps(seat)
        hand.removeCallbacks(sweeps)
        awake.mapNotNull { it.gone }.minOrNull()?.let { hand.postDelayed(sweeps, (it + RESTS - now()).coerceAtLeast(1_000)) }
    }

    /** The phone is short of memory: what nobody sees goes. */
    fun eases() {
        for (seat in awake.filter { it.gone != null }) sleeps(seat)
        for (seat in pictures.filter { it.gone != null }) {
            seat.picture = null
            pictures -= seat
        }
    }

    /** The page of [seat] runs no more. Its picture stands there. */
    fun sleeps(seat: PageSeat) {
        val web = seat.web ?: return
        awake -= seat
        if (seat.gone == null) keeps(seat)
        seat.web = null
        web.close()
    }

    /** How the page of [seat] looks now stays for when it runs no more. */
    fun keeps(seat: PageSeat) {
        val web = seat.web?.takeIf { it.drawn && !it.stopped } ?: return
        seat.picture = PagePicture((web.picture() ?: return).asImageBitmap(), web.page.stamp, web.look)
        seat.stale = false
        pictures -= seat
        pictures += seat
        var room = PICTURES
        // A set can be turned around by itself from Android 15 on alone.
        for (one in pictures.toList().asReversed()) {
            room -= one.picture?.bytes ?: 0
            if (room < 0) one.picture = null
        }
        pictures.removeAll { it.picture == null }
    }

    /** All pages run in one process: with one that brings it down the others stop as well. Each is loaded once more, and the one that is taken for it ([blamed]) no second time so soon. */
    fun mends() {
        val stopped = awake.filter { it.web?.stopped == true }.ifEmpty { return }
        val by = blamed(stopped.filter { it.web?.spared == false }, { it.web?.drawn == true }) { seat -> seat.web?.let { max(it.touched, it.made) } ?: 0L }
        for (one in by) if (!one.stops.again(now())) one.stopped = true
        stopped.forEach(::sleeps)
    }

    /** One that does not say a word any more is ended; asked again and again, while somebody looks. */
    fun asks() { for (seat in awake) seat.web?.takeIf { seat.gone == null }?.asks() }

    /** Whether one is loading yet: another one waits for that. */
    val loads get() = awake.any { seat -> seat.gone == null && seat.web?.let { !it.drawn && !it.stopped && now() - it.made < LOADS } == true }

    fun close() {
        hand.removeCallbacks(sweeps)
        awake.toList().forEach(::sleeps)
        for (one in pictures) one.picture = null
        pictures.clear()
    }

    companion object {
        const val MOST = 3
        /** So long one is kept running that is out of sight, and so long another one waits for one that loads, in ms. */
        const val RESTS = 90_000L
        const val LOADS = 4_000L
        /** So many bytes of pictures. */
        const val PICTURES = 40L shl 20

        /** A place where a page may run: [far] from the middle of what is in sight, in px, and whether some of it is [seen]. It [runs] there, and there is something to be [shown] of it. */
        class Place<T>(val seat: T, val far: Float, val seen: Boolean, val runs: Boolean, val shown: Boolean)

        /** Which of the [places] have a page that runs: the [most] nearest to the middle, where one that runs stays before one that is hardly nearer ([near]). One in sight of which there is nothing
         * to be shown yet has its turn in the place of the farthest that has a picture. */
        fun <T> chosen(places: List<Place<T>>, most: Int, near: Float): List<T> {
            val order = places.sortedBy { if (it.runs) it.far - near else it.far }
            val first = order.take(most).toMutableList()
            val owed = order.drop(most).firstOrNull { it.seen && !it.shown }
            if (owed != null) first.indexOfLast { it.shown }.takeIf { it >= 0 }?.let { first[it] = owed }
            return first.map { it.seat }
        }

        /** Which of those that [stopped] together are taken for the ones that did it: what was still loading, else the one that was loaded or touched [last]. */
        fun <T : Any> blamed(stopped: List<T>, drawn: (T) -> Boolean, last: (T) -> Long): List<T> = stopped.filterNot(drawn).ifEmpty { listOfNotNull(stopped.maxByOrNull(last)) }
    }
}

/** The pages of a conversation as its screen has them: which of its answers' places stand now, and which of those have a page that runs. */
@Stable
internal class ChatPages(val room: ChatRoom, private val deck: PageDeck, private val net: PageNet, private val list: LazyListState, private val hold: ListHold, private val density: Float,
    /** Follows a link of an answer. */ private val link: (String) -> Unit, /** Shows a page over the whole screen. */ val large: (ChatVisual) -> Unit) {
    val shelf get() = room.visuals
    val computer: String get() = room.host.profile.name

    /** What is to stand at one place, while its row is there. */
    class Here(val file: String, val page: VisualPage, val look: PageLook, val context: Context) {
        var at: LayoutCoordinates? = null
    }

    private val here = mutableStateMapOf<PageSeat, Here>()
    private var turns by mutableIntStateOf(0)
    /** How often a finger was at one of them. */
    private var uses by mutableIntStateOf(0)
    /** Whether this phone's web view can hold a page in; nothing as long as that is not known. */
    var able by mutableStateOf<Boolean?>(null)
        private set
    private val chat get() = "${room.host.id}/${room.chat}"

    /** Whether [page] is drawn by itself: a script in it could tell the web what it knows. An agent with full access reaches any place anyway; else a person has to say so, once for the
     * conversation. */
    fun draws(page: VisualPage) = !page.runs || full || deck.isOpened(chat)
    private val full get() = room.state?.options?.firstOrNull { it.id == "mode" }?.let { mode -> mode.choices.firstOrNull { it.id == mode.value }?.access == "full" } == true
    fun opens() = deck.opens(chat)

    fun stands(seat: PageSeat, here: Here) {
        here.at = this.here[seat]?.at
        this.here[seat] = here
        seat.gone = null
        // Another form of it: the one that stopped was the one before.
        if (seat.web?.page?.stamp.let { it != null && it != here.page.stamp }) again(seat)
        seat.web?.let {
            it.draw(here.look)
            it.link = link
        }
    }

    fun leaves(seat: PageSeat) {
        val before = here.remove(seat)
        deck.leaves(seat)
        // The person took back what let it run: it does nothing more, out of sight either.
        if (before != null && !draws(before.page)) deck.sleeps(seat)
    }

    /** Whether the window is in sight. */
    fun looked(at: Boolean) { for (seat in here.keys) seat.web?.looked(at) }
    fun eases() = deck.eases()

    /** It is loaded anew: a person says so, or it is another one now. */
    fun again(seat: PageSeat) {
        deck.sleeps(seat)
        seat.stops.forget()
        seat.stopped = false
    }

    fun placed(seat: PageSeat, at: LayoutCoordinates) { here[seat]?.at = at }

    /** A finger was at it: it may look otherwise now. */
    fun used(seat: PageSeat) {
        seat.stale = true
        uses++
    }

    /** How high the page [file] stands at [seat], in dp, where it is so [wide]: what it says itself, but as long as it is still put together no less than it was before. */
    fun high(seat: PageSeat, file: String, wide: Int, letters: Int): Int {
        val web = seat.web
        val told = web?.high
        if (told != null && abs(web.wide - wide) <= 1 && web.settled) return told
        val before = shelf.high(file, wide, letters) ?: PageHeight.USUAL
        return if (told != null && abs(web.wide - wide) <= 1) max(told, before) else before
    }

    /** Has the pages run that are nearest to what is read, for as long as somebody looks. */
    suspend fun watches() = coroutineScope {
        launch {
            while (true) {
                delay(ASKS)
                deck.asks()
                deck.mends()
                turns++
            }
        }
        launch {
            // How it looks stays once it has settled, and again after somebody was at it.
            snapshotFlow {
                Triple(list.isScrollInProgress, uses, here.keys.mapNotNull { seat -> seat.web?.takeIf { it.drawn && it.settled }?.let { Triple(seat, it.look, it.high) } })
            }.collectLatest { (moves, _, drawn) ->
                if (moves) return@collectLatest
                delay(SETTLES)
                for ((seat, look) in drawn) {
                    val picture = seat.picture
                    if (picture != null && !seat.stale && picture.stamp == seat.web?.page?.stamp && picture.look == look) continue
                    deck.keeps(seat)
                    delay(100)
                }
            }
        }
        var before = emptyMap<PageSeat, Float>()
        var at = SystemClock.uptimeMillis()
        snapshotFlow {
            listOf(turns, here.toMap(), here.keys.map { seat -> seat.web?.let { it.drawn to it.stopped } }, list.layoutInfo, list.isScrollInProgress)
        }.conflate().collect {
            deck.mends()
            val places = places()
            if (places.isEmpty()) return@collect
            // It is asked before the first page is made, and not in a conversation that shows none.
            if (able == null) able = PageWeb.begins(here.values.first().context)
            if (able == false) return@collect
            val now = SystemClock.uptimeMillis()
            val tops = places.associate { (place, top) -> place.seat to top }
            val went = tops.maxOfOrNull { (seat, top) -> before[seat]?.let { abs(top - it) } ?: 0f } ?: 0f
            val quick = list.isScrollInProgress && went / density / max(1, now - at) > QUICK
            before = tops
            at = now
            if (!quick) wakes(places.map { it.first })
            delay(PACE)
        }
    }

    /** The places that a page may run at, each with where its upper edge is. */
    private fun places(): List<Pair<PageDeck.Companion.Place<PageSeat>, Float>> {
        val view = hold.place?.takeIf { it.isAttached } ?: return emptyList()
        val high = view.size.height
        return here.entries.mapNotNull { (seat, here) ->
            val at = here.at?.takeIf { it.isAttached && !seat.stopped } ?: return@mapNotNull null
            val top = view.localPositionOf(at, Offset.Zero).y
            val end = top + at.size.height
            val far = max(0f, max(top - high / 2f, high / 2f - end))
            if (far > high) null else PageDeck.Companion.Place(seat, far, end > 0 && top < high, seat.web != null, seat.web?.drawn == true || seat.picture != null) to top
        }
    }

    private fun wakes(places: List<PageDeck.Companion.Place<PageSeat>>) {
        val wanted = PageDeck.chosen(places, PageDeck.MOST, NEAR * density)
        for (seat in wanted) {
            if (seat.web != null) continue
            // One after another: they load in one process.
            if (deck.loads) return
            val own = here[seat] ?: continue
            deck.wakes(seat, here.keys, wanted) { PageWeb(own.context, own.page, net, own.look).also { it.link = link } }
        }
    }

    companion object {
        /** So often a page is asked whether it still does something, in ms. */
        const val ASKS = 5_000L
        private const val SETTLES = 900L
        private const val PACE = 90L
        /** From so many dp in a ms on nothing is loaded for what only passes by. */
        private const val QUICK = 1.2f
        private const val NEAR = 48
    }
}
