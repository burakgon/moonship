package com.bgnresearch.moonship

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/* What a chat's agent works with, small over the chat: the page in its computer's browser (0.53), or a simulator or an emulator (0.61, [LittleDevice]). The page is made of what the chat tells
 * anyway: which one the agent's steps speak of, and the last picture it took of that. */

/** One command of Moonship's browser, as a step ran it: `moonship browser WHAT …`. */
internal class BrowserCommand(val what: String, private val rest: List<String>, out: String) {
    /** Which page of the browser it speaks of, where that is told. */
    val page: Int? = (if (what == "open") out.lineSequence().first() else rest.firstOrNull().orEmpty()).trim().toIntOrNull()?.takeIf { it > 0 }
    /** The address it opens. */
    val address: String? = if (what == "open") rest.lastOrNull()?.let { WebAddress.parse(it, typed = true) }?.url else null
    /** The file that a picture of the page was written to, by its name. */
    val picture: String? = if (what in PICTURES) rest.getOrNull(1)?.let(::fileName)?.ifEmpty { null } else null

    companion object {
        private val PICTURES = setOf("screenshot", "fullpage")
        /** Nobody looks at a page by these. */
        private val APART = setOf("close", "list", "status", "help", "profiles")
        private const val TOOL = "moonship_browser_"

        fun fileName(path: String) = path.trim().trimEnd('/').substringAfterLast('/')

        /** The last one of a [step]; none where it did something else. */
        fun of(step: ChatItem): BrowserCommand? {
            if (step.kind != "step") return null
            val what = step.json.optString("what")
            // A tool of the agent's says its name alone.
            for (said in listOf(what, step.title)) said.substringAfter(TOOL, "").takeWhile { it.isLetter() || it == '_' }.takeIf { it.isNotEmpty() && it !in APART }
                ?.let { return BrowserCommand(it, emptyList(), "") }
            if (step.json.optString("verb") != "run" || "browser" !in what) return null
            return parts(what).asReversed().firstNotNullOfOrNull { words ->
                val said = words.filterNot { it.startsWith("--") }
                if (said.size < 3 || fileName(said[0]) != "moonship" || said[1] != "browser") null else BrowserCommand(said[2], said.drop(3), step.out)
            }?.takeIf { it.what !in APART }
        }

        /** The commands of a line, each by its words: without what is set before it, and as the shell reads what stands between quotes. */
        fun parts(line: String): List<List<String>> {
            val all = ArrayList<List<String>>()
            var words = ArrayList<String>()
            val word = StringBuilder()
            var begun = false
            fun ends() {
                if (begun) words.add(word.toString())
                word.setLength(0)
                begun = false
            }
            fun next() {
                ends()
                val from = words.indexOfFirst { !SET.matches(it) }
                if (from >= 0) all.add(words.drop(from))
                words = ArrayList()
            }
            var at = 0
            while (at < line.length) {
                val c = line[at]
                when {
                    c == '\\' && at + 1 < line.length -> { if (line[at + 1] != '\n') { word.append(line[at + 1]); begun = true }; at++ }
                    c == '\'' || c == '"' -> {
                        val end = line.indexOf(c, at + 1).let { if (it < 0) line.length else it }
                        word.append(line, at + 1, end)
                        begun = true
                        at = end
                    }
                    c in ";&|()`\n" -> next()
                    c.isWhitespace() -> ends()
                    else -> { word.append(c); begun = true }
                }
                at++
            }
            next()
            return all
        }

        /** What is set for a command, or takes what one prints. */
        private val SET = Regex("[A-Za-z_][A-Za-z0-9_]*=.*|\\$", RegexOption.DOT_MATCHES_ALL)
    }
}

/** What stands small over a chat: the page of the [turn] under way, its [address] where that is known, and the [picture] of it that its agent took last. */
internal data class LittlePage(val turn: String, val address: String?, val picture: ChatPicture?) {
    /** The place it is of, as "localhost:5173". */
    val host: String? get() = address?.let { WebAddress.parse(it, typed = false) }?.authority?.removePrefix("www.")

    companion object {
        /** Of a conversation's [items]: none unless the turn under way worked in the browser. */
        fun of(items: List<ChatItem>): LittlePage? {
            val from = items.indexOfLast { it.kind == "turn" }
            val turn = items.getOrNull(from)?.takeUnless { it.json.has("end") } ?: return null
            var last: BrowserCommand? = null
            var picture: ChatPicture? = null
            val written = HashSet<String>()
            for (at in from until items.size) {
                val item = items[at]
                if (item.kind != "step" || item.turn != turn.id) continue
                val command = BrowserCommand.of(item)
                if (command != null) {
                    // What was seen of another page is no picture of this one.
                    if (last != null && command.page != null && last.page != null && command.page != last.page) picture = null
                    last = command
                    command.picture?.let(written::add)
                }
                // The agent looks at what was written there as a step of its own.
                if (command != null || item.json.optString("verb") == "read" && BrowserCommand.fileName(item.json.optString("what").lineSequence().first()) in written)
                    ChatPicture.of(item).lastOrNull()?.takeIf { it.bytes <= HEAVY }?.let { picture = it }
            }
            val page = last ?: return null
            // The page may have been opened in a turn before this one.
            val opened = if (page.address != null) page else items.asReversed().asSequence().mapNotNull(BrowserCommand::of)
                .filter { it.address != null }.let { all -> all.firstOrNull { page.page != null && it.page == page.page } ?: all.firstOrNull().takeIf { page.page == null } }
            return LittlePage(turn.id, opened?.address, picture)
        }

        /** A heavier one is not asked for only to be seen small. */
        private const val HEAVY = 3L shl 20
    }
}

/** The corner of a chat it stands in. */
internal enum class LittleCorner(val low: Boolean, val end: Boolean) {
    UpperStart(false, false), UpperEnd(false, true), LowerEnd(true, true), LowerStart(true, false);

    /** The next one, clockwise. */
    val next get() = entries[(ordinal + 1) % entries.size]

    companion object {
        fun of(name: String?) = entries.firstOrNull { it.name == name } ?: UpperEnd
        /** The one nearest to a middle that is so far across and down a chat, each as a part of it. */
        fun near(across: Float, down: Float) = entries.first { it.low == down > .5f && it.end == across > .5f }
    }
}

/** How large it stands, in dp. */
internal data class LittleSize(val wide: Int, val high: Int) {
    /** What it takes from the chat in a lower corner, so that it covers nothing there. */
    val room get() = high + Little.APART
}

/** Its measures, in dp. */
internal object Little {
    val PAGE = LittleSize(144, 90)
    const val APART = 12
    /** So much of a chat is left at the least, with the room a page takes. */
    private const val LEAST = 280

    /** The screen of a device, whichever way that is turned: it is known by its shape. */
    fun of(width: Int, height: Int): LittleSize {
        val by = 156f / maxOf(1, width, height)
        return LittleSize((width * by).roundToInt().coerceAtLeast(56), (height * by).roundToInt().coerceAtLeast(56))
    }

    /** Whether something of this [size] has a place in a chat that is so [high]. */
    fun fits(high: Float, size: LittleSize = PAGE) = high >= LEAST + size.high - PAGE.high

    /** How far down it stands. In an upper corner it lies over what was said long since; where the conversation ends beside it, [free] over its lower edge, it goes down into that empty room. */
    fun top(corner: LittleCorner, high: Float, free: Float, size: LittleSize = PAGE): Float = when {
        corner.low -> high
        high - free < size.high + APART * 2 && free >= size.high + APART * 2 -> high - size.high - APART
        else -> APART.toFloat()
    }
}

/** It, small in its corner: over the chat, whose room is [feed] in size and has [free] of it empty under the last row, both in pixels. A finger takes it to any corner, a press opens it, and X has it
 * gone until the agent begins with one in another turn. */
@Composable
internal fun LittleOver(room: ChatRoom, fleet: Fleet, sight: LittleSight, corner: LittleCorner, feed: IntSize, free: () -> Int, wide: Int, moves: (LittleCorner) -> Unit) {
    val density = LocalDensity.current
    val known = sight.size(room)
    val size = known ?: Little.PAGE
    val under = free()
    val still = prefs.reduceMotion
    val to = with(density) {
        val left = (wide - feed.width) / 2f
        Offset(if (corner.end) left + feed.width - (size.wide + Little.APART).dp.toPx() else left + Little.APART.dp.toPx(),
            Little.top(corner, feed.height.toDp().value, under.toDp().value, size).dp.toPx())
    }
    val at = remember { Animatable(to, Offset.VectorConverter) }
    var held by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val goes by rememberUpdatedState(to)
    var shown by remember { mutableStateOf(known != null) }
    LaunchedEffect(to, held) {
        if (held || at.value == to) return@LaunchedEffect
        // The chat moves under it with each line that comes over the field: it goes along at once, and glides only from corner to corner.
        if (still || !shown || (at.value - to).getDistance() < with(density) { 60.dp.toPx() }) at.snapTo(to) else at.animateTo(to)
    }
    val moved by rememberUpdatedState(moves)
    val around by rememberUpdatedState(feed)
    val large by rememberUpdatedState(size)
    fun lands() {
        held = false
        val middle = at.value + with(density) { Offset((large.wide / 2).dp.toPx(), (large.high / 2).dp.toPx()) }
        val left = (wide - around.width) / 2f
        moved(LittleCorner.near((middle.x - left) / around.width.coerceAtLeast(1), middle.y / around.height.coerceAtLeast(1)))
    }
    LaunchedEffect(known != null) { shown = known != null }
    val page = sight.page
    val host = page?.host
    val name = when {
        page == null -> t(R.string.dev_little, visibleText(room.littleScreen?.name.orEmpty()))
        host == null -> t(R.string.little_page)
        else -> t(R.string.little_page_of, visibleText(host))
    }
    val open = t(R.string.waits_open)
    val another = t(R.string.little_moves)
    val shape = RoundedCornerShape(12.dp)
    val turn by rememberUpdatedState(corner.next)
    // A device is watched before it is seen, and takes no room until its screen is here.
    val seen = known != null
    Box(Modifier.offset { IntOffset(at.value.x.roundToInt(), at.value.y.roundToInt()) }.size(size.wide.dp, size.high.dp).alpha(if (seen) 1f else 0f)) {
        Box(Modifier.fillMaxSize().shadow(4.dp, shape).background(Plane.field, shape).border(1.dp, Plane.line, shape).clip(shape).then(if (!seen) Modifier else Modifier
            .pointerInput(Unit) {
                detectDragGestures({ held = true }, ::lands, { held = false }) { change, by ->
                    change.consume()
                    scope.launch { at.snapTo(at.value + by) }
                }
            }
            .clickable(onClickLabel = open, role = Role.Button) {
                val address = page?.address
                when {
                    page == null -> fleet.openDevices(room.host, room.littleScreen?.id ?: sight.device?.name, room.terminal, straight = true)
                    address == null -> fleet.open(BrowserPage(room.host))
                    else -> fleet.browse(room.host, address)
                }
            }
            .semantics {
                contentDescription = name
                customActions = listOf(CustomAccessibilityAction(another) { moved(turn); true })
            }.testTag(if (page == null) "little-device" else "little-page")), Alignment.Center) {
            if (page != null) LittlePicture(room, page.picture, host) else sight.device?.let { LittleDeviceView(room, it) }
        }
        if (seen) Box(Modifier.align(Alignment.TopEnd).offset(11.dp, (-11).dp).size(Measure.target).clickable(role = Role.Button) { room.littleGone = sight.turn }
            .semantics { contentDescription = room.app(R.string.little_close) }.testTag("little-close"), Alignment.Center) {
            Box(Modifier.size(22.dp).background(Plane.field, CircleShape).border(1.dp, Plane.line, CircleShape), Alignment.Center) { Glyph(G.X, tint = ink.text, size = 12.dp) }
        }
    }
}

/** What is in it: its picture as soon as that is here, and until then the place it is of. */
@Composable
private fun LittlePicture(room: ChatRoom, picture: ChatPicture?, host: String?) {
    val shelf = room.shelf
    if (picture != null) LifecycleStartEffect(picture.id, shelf.age) {
        shelf.want(picture)
        onStopOrDispose { shelf.leave(picture) }
    }
    val seen = picture?.let { shelf.tiles[it.id] }
    // A page is read from its top.
    if (seen != null) Image(seen, null, Modifier.fillMaxSize(), Alignment.TopCenter, ContentScale.Crop, filterQuality = FilterQuality.Medium)
    else Column(Modifier.padding(horizontal = 12.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
        Glyph(G.Globe, tint = ink.muted, size = 20.dp)
        // Its room is as large as it is, however large the letters are.
        val letters = (12 / LocalDensity.current.fontScale.coerceAtLeast(1f)).sp
        Text(host?.let(::visibleText) ?: t(R.string.little_browser), color = ink.muted, fontSize = letters, lineHeight = letters * 1.3f, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
    }
}
