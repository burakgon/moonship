package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.app.UiModeManager
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt

internal val LocalPages = staticCompositionLocalOf<ChatPages?> { null }

/** The answer whose words are drawn, and whether it is still written. */
internal data class PageAnswer(val id: String, val written: Boolean)

internal val LocalPageAnswer = compositionLocalOf<PageAnswer?> { null }

/** The pages that the answers of [room] show, for as long as its [list] stands there. */
@Composable
internal fun chatPages(room: ChatRoom, fleet: Fleet, list: LazyListState, hold: ListHold, link: (String) -> Unit): ChatPages {
    val press by rememberUpdatedState(link)
    val density = LocalDensity.current.density
    val pages = remember(room, fleet, list, hold, density) { ChatPages(room, fleet.drawn, room.host.app.pageNet, list, hold, density, { press(it) }) { page -> fleet.open(PageLarge(room, page)) } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(pages, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            pages.looked(true)
            try { pages.watches() } finally { pages.looked(false) }
        }
    }
    val context = LocalContext.current
    DisposableEffect(pages, context) {
        val memory = object : ComponentCallbacks2 {
            override fun onTrimMemory(level: Int) { if (level != ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) pages.eases() }
            override fun onConfigurationChanged(now: Configuration) = Unit
            @Deprecated("Older phones say it by this alone.") override fun onLowMemory() = pages.eases()
        }
        context.registerComponentCallbacks(memory)
        onDispose { context.unregisterComponentCallbacks(memory) }
    }
    return pages
}

/** How a page is drawn here: in the colours of the chat around it, and in letters as large as the person has them. */
@Composable
internal fun pageLook(): PageLook {
    val palette = ink
    val ground = chatGround()
    val context = LocalContext.current
    val letters = with(LocalDensity.current) { (16.sp.toDp().value / 16 * 100).roundToInt() }.coerceIn(LETTERS)
    return remember(palette, ground, letters, context) {
        val contrast = if (Build.VERSION.SDK_INT >= 34) context.getSystemService(UiModeManager::class.java)?.contrast ?: 0f else 0f
        PageLook(PageColors.of(palette, ground, contrast), ground.toArgb(), palette.dark, letters)
    }
}

/** So much larger than usual the letters of a page get, in percent: beyond that what it draws no longer has the room it was made for. */
private val LETTERS = 90..160

/** A page that an agent drew, in the place of the line that shows it: what it is called, a press on which shows it large, and under that the page itself, as wide as the words and as high as it
 * is. Where it can't be drawn, or only once the person says so, a card says that. It is the page [at] this place of its answer. */
@Composable
internal fun AnswerPage(page: ChatVisual, at: Int) {
    val pages = LocalPages.current
    val answer = LocalPageAnswer.current
    // Words of an answer that stand elsewhere than in their conversation.
    if (pages == null || answer == null) return PageCard(page, null)
    val shown = pages.shelf.of(page.file)
    DisposableEffect(pages, page.file, answer) {
        pages.shelf.comes(page.file, answer.id, answer.written)
        onDispose { pages.shelf.goes(page.file, answer.id) }
    }
    val seat = remember(pages, answer.id, at, page.file) { pages.shelf.seat(answer.id, at, page.file) }
    val drawn = shown.page
    val computer = visibleText(pages.computer)
    Box(Modifier.fillMaxWidth().heldBy(LocalDraws.current?.hold)) {
        when {
            drawn != null && pages.able == false -> PageCard(page, t(R.string.web_missing))
            drawn != null && !pages.draws(drawn) -> PageCard(page, null, button = t(R.string.page_show), press = pages::opens)
            seat.stopped -> PageCard(page, t(R.string.page_stopped), button = t(R.string.chat_try_again)) { pages.again(seat) }
            drawn != null -> PageStands(pages, page, drawn, seat)
            shown.why == NoPage.Older -> PageCard(page, t(R.string.page_older, computer))
            shown.why != null -> {
                val words = when (shown.why) {
                    NoPage.Gone -> t(R.string.page_gone)
                    NoPage.Large -> t(R.string.page_large)
                    else -> shown.said?.let { said(it) } ?: t(R.string.page_unread)
                }
                // Its agent may have written it anew meanwhile.
                PageCard(page, words, button = t(R.string.chat_try_again)) { pages.shelf.again(page.file) }
            }
            !pages.room.knows -> PageCard(page, t(R.string.page_away, computer))
            else -> Column(Modifier.fillMaxWidth().testTag("chat-page")) {
                PageHeading(page.title, null)
                PageRoom(pages, page.file, seat, pageLook(), Modifier) { PageComes() }
            }
        }
    }
}

/** What a page is called. A [press] shows it large. */
@Composable
private fun PageHeading(title: String, press: (() -> Unit)?) {
    val large = t(R.string.drawing_large)
    Row(Modifier.fillMaxWidth().then(if (press == null) Modifier else Modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = large, role = Role.Button, onClick = press)).testTag("page-head")
        .heightIn(min = 40.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Text(visibleText(title), Modifier.weight(1f), color = ink.muted, fontSize = 12.5.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (press != null) Glyph(G.Expand, tint = ink.muted, size = ANSWER_SIGN.grown())
    }
}

/** A page that isn't drawn, by its name: why that is, and what a person can do about it. */
@Composable
internal fun PageCard(page: ChatVisual, words: String?, modifier: Modifier = Modifier, button: String? = null, press: () -> Unit = {}) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = CARD)).then(if (button == null) Modifier.semantics(mergeDescendants = true) {} else Modifier)
        .testTag("chat-page").padding(start = 14.dp, top = 12.dp, end = 14.dp, bottom = if (button == null) 12.dp else 2.dp), Arrangement.spacedBy(4.dp)) {
        Text(visibleText(page.title), color = ink.text, style = TextStyle(fontSize = ChatSizes.text, lineHeight = ChatSizes.line, fontWeight = FontWeight.Medium))
        if (words != null) Text(words, color = ink.muted, style = Type.second)
        if (button != null) WordButton(button, "page-act", press = press)
    }
}

/** The room of the page [file] as wide as the words: as high as it says it is, and until then as it was where it stood last. */
@Composable
private fun PageRoom(pages: ChatPages, file: String, seat: PageSeat, look: PageLook, modifier: Modifier, content: @Composable () -> Unit) =
    Box(Modifier.fillMaxWidth().then(modifier).layout { measurable, constraints ->
        val wide = constraints.maxWidth
        val high = pages.high(seat, file, (wide / density).roundToInt(), look.letters)
        val placed = measurable.measure(Constraints.fixed(wide, high.dp.roundToPx()))
        layout(wide, placed.height) { placed.place(0, 0) }
    }.testTag("page-room")) { content() }

@Composable
private fun PageStands(pages: ChatPages, one: ChatVisual, page: VisualPage, seat: PageSeat) =
    Column(Modifier.fillMaxWidth().testTag("chat-page")) {
        PageHeading(one.title) { pages.large(one) }
        PageItself(pages, one.file, page, seat)
    }

/** The page itself, in its place among what is read. */
@Composable
internal fun PageItself(pages: ChatPages, file: String, page: VisualPage, seat: PageSeat) {
    val look = pageLook()
    val context = LocalContext.current
    SideEffect { pages.stands(seat, ChatPages.Here(file, page, look, context)) }
    DisposableEffect(pages, seat) { onDispose { pages.leaves(seat) } }
    PageRoom(pages, file, seat, look, Modifier.onPlaced { pages.placed(seat, it) }) {
            val web = seat.web
            val runs = web != null && web.drawn && web.page.stamp == page.stamp
            if (!runs) seat.picture?.let { picture ->
                Canvas(Modifier.fillMaxSize().testTag("page-still")) {
                    drawImage(picture.image, dstSize = IntSize(size.width.roundToInt(), (picture.image.height * size.width / picture.image.width).roundToInt()), filterQuality = FilterQuality.Medium)
                }
            } ?: PageComes()
            if (web != null) key(web) {
                LaunchedEffect(web, look.letters) { snapshotFlow { web.high?.takeIf { web.settled }?.let { it to web.wide } }.collect { it?.let { (high, wide) -> pages.shelf.stands(file, wide, look.letters, high) } } }
                PageView(web, Modifier.fillMaxSize().alpha(if (runs) 1f else 0f).testTag(if (runs) "page-web" else "page-loads")) { pages.used(seat) }
            }
        }
}

/** The room of a page that is on its way. */
@Composable
private fun PageComes() = Box(Modifier.fillMaxSize().clip(RoundedCornerShape(10.dp)).background(ink.text.copy(alpha = CARD)), Alignment.Center) { PageTurns() }

/** A page is on its way: that is said only where it takes more than a moment. */
@Composable
internal fun PageTurns() {
    var late by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(600)
        late = true
    }
    if (late) CircularProgressIndicator(Modifier.size(20.dp), color = ink.muted, strokeWidth = 2.dp)
}

/** The view of a page. [used]: a finger was at it. */
@Composable
internal fun PageView(web: PageWeb, modifier: Modifier, used: () -> Unit = {}) =
    AndroidView(::PageHolder, modifier, onRelease = { it.holds(null) }, update = {
        it.used = used
        it.holds(web)
    })

/** Holds the view of a page where it stands, and settles whose a finger on it is: a part of the page has it that goes where the finger does, and else the conversation, which goes on under it. */
@SuppressLint("ViewConstructor")
internal class PageHolder(context: Context) : FrameLayout(context) {
    private var web: PageWeb? = null
    var used: () -> Unit = {}
    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private var x = 0f
    private var y = 0f
    /** The finger did not say yet where it goes. */
    private var open = false

    fun holds(next: PageWeb?) {
        val before = web
        if (before === next) return
        web = next
        if (before != null && before.view.parent === this) removeView(before.view)
        if (next == null) return
        (next.view.parent as? ViewGroup)?.removeView(next.view)
        next.comes(context)
        addView(next.view, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        val web = web ?: return false
        fun parts(): List<PagePart> {
            val by = web.view.resources.displayMetrics.density
            return web.parts.filter { it.has(x / by, y / by) }
        }
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                x = event.x
                y = event.y
                open = true
                // Both have a use for it: the page keeps it until it is known which way it goes.
                if (parts().any { it.upright }) parent?.requestDisallowInterceptTouchEvent(true)
            }
            MotionEvent.ACTION_MOVE -> if (open) {
                val (across, down) = event.x - x to event.y - y
                if (max(abs(across), abs(down)) > slop) {
                    open = false
                    parent?.requestDisallowInterceptTouchEvent(parts().any { it.goes(across, down) })
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                open = false
                used()
            }
        }
        return super.dispatchTouchEvent(event)
    }
}
