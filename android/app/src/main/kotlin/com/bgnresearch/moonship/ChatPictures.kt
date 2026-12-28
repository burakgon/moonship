package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import androidx.compose.animation.core.animate
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** A picture of a conversation: one its agent looked at or a tool gave it, or
 * one sent with a message. */
internal data class ChatPicture(
    val item: String,
    /** Its number among the item's. */
    val n: Int,
    /** Its file's name, else what was done with it. */
    val name: String,
    val wide: Float,
    val high: Float,
    val bytes: Long,
) {
    val id get() = "$n $item"

    companion object {
        /** The pictures of an item, as far as they say how large they are: the computer gives only those. */
        fun of(item: ChatItem): List<ChatPicture> {
            val all = item.json.optJSONArray(if (item.kind == "user") "files" else "pictures") ?: return emptyList()
            return (0 until all.length()).mapNotNull { n ->
                val one = all.optJSONObject(n) ?: return@mapNotNull null
                val wide = one.optDouble("w").toFloat()
                val high = one.optDouble("h").toFloat()
                if (!(wide >= 1f && high >= 1f) || wide.isInfinite() || high.isInfinite()) return@mapNotNull null
                val path = one.optString("name").ifEmpty { item.json.optString("what").lineSequence().first() }
                ChatPicture(item.id, n, path.trimEnd('/').substringAfterLast('/').ifEmpty { item.title }, wide, high, one.optLong("bytes"))
            }
        }

        /** What was sent with a message and can't be shown: its name. */
        fun others(item: ChatItem): List<String> {
            val all = item.json.optJSONArray("files") ?: return emptyList()
            return (0 until all.length()).mapNotNull { all.optJSONObject(it) }.filter { !it.has("w") || !it.has("h") }
                .map { it.optString("name") }.filter { it.isNotEmpty() }
        }
    }
}

/** Pictures side by side in one line, as many as have room, as in the
 * computer's window: the first ones and how many more there are, or of what
 * is folded away the last ones, small, after how many came before. In dp. */
internal class ChatTiles(pictures: List<ChatPicture>, room: Float, folded: Boolean) {
    data class Tile(val picture: ChatPicture, val wide: Float, val high: Float)

    val shown: List<Tile>
    val more: Int
    /** The first that has no room. */
    val next: ChatPicture?
    /** How high the line is. */
    val high: Float get() = shown.maxOfOrNull { it.high } ?: 0f

    init {
        val rest = rest(folded)
        // On a narrow screen the first leaves room for how many more there are.
        val widest = max(LEAST_WIDE, if (pictures.size > 1) room - rest - GAP else room)
        val order = if (folded) pictures.asReversed() else pictures
        val all = ArrayList<Tile>()
        var wide = 0f
        for ((k, picture) in order.withIndex()) {
            val tile = size(picture, widest, folded)
            val after = if (k + 1 < order.size) rest + GAP else 0f
            if (k > 0 && wide + tile.wide + after > room) break
            wide += tile.wide + GAP
            all.add(tile)
        }
        more = order.size - all.size
        next = order.getOrNull(all.size)
        shown = if (folded) all.asReversed() else all
    }

    companion object {
        const val GAP = 8f
        private const val MOST_WIDE = 240f
        private const val MOST_HIGH = 120f
        private const val LEAST_WIDE = 48f
        private const val LEAST_HIGH = 28f
        /** Of what is folded away: so high, and so wide. */
        private const val SMALL = 56f
        private const val SMALL_LEAST = 40f
        private const val SMALL_MOST = 112f

        /** How wide "+3" is. */
        fun rest(folded: Boolean) = if (folded) 44f else 64f

        fun size(picture: ChatPicture, widest: Float = MOST_WIDE, folded: Boolean): Tile {
            if (folded) {
                val wide = min(min((picture.wide * SMALL / picture.high).roundToInt().toFloat(), SMALL_MOST), widest)
                return Tile(picture, max(wide, SMALL_LEAST), SMALL)
            }
            val by = min(min(min(MOST_WIDE, widest) / picture.wide, MOST_HIGH / picture.high), 1f)
            return Tile(picture, max((picture.wide * by).roundToInt().toFloat(), LEAST_WIDE), max((picture.high * by).roundToInt().toFloat(), LEAST_HIGH))
        }
    }
}

/** A chat's pictures on this phone. Each comes whole from its computer, part
 * after part, a few at once and only while it is in sight; it is kept as a
 * file until the chat goes, or with the conversation's own copy where there is
 * one ([Kept]), and read small for its tile. */
internal class ChatShelf(
    private val scope: CoroutineScope,
    root: File,
    /** A tile as it is drawn, of a file: none when it can't be. */
    private val small: suspend (File, ChatPicture) -> ImageBitmap?,
    private val kept: Kept? = null,
    private val ask: suspend (ChatPicture, Int) -> Part,
) {
    class Part(val data: ByteArray, val bytes: Int, val type: String)

    /** Where the pictures of a conversation stay on this phone ([ChatCopies]), by what the conversation calls each. */
    interface Kept {
        suspend fun find(id: String): File?
        /** The one that came as [picture] stays as a file called [called]; none where it can't. */
        suspend fun keep(id: String, called: String, picture: ByteArrayOutputStream): File?
    }

    /** The tiles that were read, by picture. */
    val tiles = mutableStateMapOf<String, ImageBitmap>()
    /** Why one can't be shown, in words. */
    val lost = mutableStateMapOf<String, String>()
    /** Those that are here, whole. */
    val files = mutableStateMapOf<String, File>()
    /** Another conversation is shown: what was held went, and what is in sight asks anew. */
    var age by mutableIntStateOf(0)
        private set

    private val folder = File(root, UUID.randomUUID().toString())
    /** Those in sight or looked at, the last one asked for last. */
    private val wanted = ArrayList<ChatPicture>()
    private var large: String? = null
    private val under = HashSet<String>()
    /** What came of one that went out of sight. */
    private val parts = HashMap<String, ByteArrayOutputStream>()
    private val tileOrder = ArrayList<String>()
    private val fileOrder = ArrayList<Pair<String, Long>>()

    fun waitsForPress(picture: ChatPicture) = picture.bytes > HEAVY && picture.id !in tiles && large != picture.id

    /** A picture came in sight, or is [looked] at large. */
    fun want(picture: ChatPicture, looked: Boolean = false) {
        val id = picture.id
        if (looked) large = id
        if (id in lost || (id in tiles && !(looked && id !in files))) return
        if (!looked && waitsForPress(picture)) return
        wanted.removeAll { it.id == id }
        wanted.add(picture)
        go()
    }

    /** It went out of sight: what is under way stops at its next part. */
    fun leave(picture: ChatPicture) {
        if (large != picture.id) wanted.removeAll { it.id == picture.id }
    }

    /** None is looked at large any more. */
    fun done() {
        large?.let { id -> wanted.removeAll { it.id == id } }
        large = null
    }

    /** Another conversation. */
    fun clear() {
        val old = place
        age++
        tiles.clear()
        lost.clear()
        files.clear()
        wanted.clear()
        parts.clear()
        tileOrder.clear()
        fileOrder.clear()
        under.clear()
        large = null
        scope.launch(Dispatchers.IO) { old.deleteRecursively() }
    }

    /** Where those of the conversation shown now are kept. */
    private val place get() = File(folder, age.toString())

    private fun go() {
        while (under.size < AT_ONCE) {
            val next = wanted.lastOrNull { it.id !in under } ?: return
            under.add(next.id)
            val now = age
            scope.launch { load(next, now) }
        }
    }

    private suspend fun load(picture: ChatPicture, now: Int) {
        val id = picture.id
        var words: String? = null
        var found: File? = null
        var tile: ImageBitmap? = null
        try {
            found = files[id] ?: kept?.find(id) ?: run {
                val data = parts.remove(id) ?: ByteArrayOutputStream()
                val type: String
                while (true) {
                    val part = ask(picture, data.size())
                    if (now != age) return
                    data.write(part.data)
                    if (part.data.isEmpty() || data.size() >= part.bytes) {
                        type = part.type
                        break
                    }
                    if (wanted.none { it.id == id }) {
                        parts[id] = data
                        under.remove(id)
                        return go()
                    }
                }
                val called = file(picture.name, type)
                kept?.keep(id, called, data)?.also { missed() } ?: withContext(Dispatchers.IO) {
                    val own = File(place, UUID.randomUUID().toString())
                    own.mkdirs()
                    File(own, called).apply { outputStream().use { data.writeTo(it) } }
                }
            }
            tile = small(found, picture)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (refusal: ChatRefusal) {
            words = refusal.words
        } catch (_: Exception) {
            words = GONE
        }
        if (now != age) return
        under.remove(id)
        wanted.removeAll { it.id == id }
        if (words != null) lost[id] = words
        else if (found != null) {
            if (files.put(id, found) == null) fileOrder.add(id to found.length())
            if (tile != null) {
                tiles[id] = tile
                tileOrder.remove(id)
                tileOrder.add(id)
            }
            letGo()
        }
        go()
    }

    /** Those that went as another one stayed come again when they are looked at. */
    private suspend fun missed() {
        val all = files.toMap()
        val gone = withContext(Dispatchers.IO) { all.filterValues { !it.isFile }.keys }
        for (id in gone) files.remove(id)
        if (gone.isNotEmpty()) fileOrder.removeAll { it.first in gone }
    }

    /** The oldest go once there are too many: they come again when seen. What stays with the conversation's copy goes with that alone. */
    private fun letGo() {
        while (tileOrder.size > KEPT_TILES) tiles.remove(tileOrder.removeAt(0))
        var bytes = fileOrder.sumOf { it.second }
        while (bytes > KEPT_BYTES && fileOrder.size > 1 && fileOrder[0].first != large) {
            val (id, size) = fileOrder.removeAt(0)
            bytes -= size
            files.remove(id)?.takeIf { it.startsWith(folder) }?.let { file -> scope.launch(Dispatchers.IO) { file.parentFile?.deleteRecursively() } }
        }
    }

    companion object {
        /** One over this comes only once it is pressed. */
        const val HEAVY = 8L shl 20
        private const val AT_ONCE = 3
        private const val KEPT_TILES = 48
        private const val KEPT_BYTES = 256L shl 20
        private const val GONE = "The picture is no longer there."
        private var begun = false

        /** Where the pictures of every chat are kept: what the app before this one left goes first. */
        fun root(context: Context): File = File(context.cacheDir, "chat-pictures").also {
            if (!begun) it.deleteRecursively()
            begun = true
        }

        /** A file's name whose ending says what it is, as other apps look for it. */
        fun file(name: String, type: String): String {
            val endings = when (type) {
                "image/jpeg" -> listOf("jpg", "jpeg")
                "image/gif" -> listOf("gif")
                "image/webp" -> listOf("webp")
                else -> listOf("png")
            }
            val plain = name.map { if (it in "/\\:*?\"<>|" || it.isISOControl()) '-' else it }.joinToString("").trimStart('.').takeLast(100)
            if (plain.isEmpty()) return "picture." + endings[0]
            return if (plain.substringAfterLast('.', "").lowercase() in endings) plain else plain + "." + endings[0]
        }
    }
}

/** Reads pictures from their files, one at a time and off the main thread. */
internal object Darkroom {
    private val one = Mutex()
    /** Larger ones have no tile: they are read only to be looked at. */
    private const val PIXELS = 50_000_000f

    /** As a tile has pixels on this screen. */
    suspend fun tile(file: File, picture: ChatPicture, density: Float): ImageBitmap? {
        if (picture.wide * picture.high > PIXELS) return null
        val tile = ChatTiles.size(picture, folded = false)
        val by = min(1f, max(tile.wide * density / picture.wide, tile.high * density / picture.high))
        return read(file, max(1, (max(picture.wide, picture.high) * by).roundToInt()))
    }

    /** Small, as a person's own that goes with their words: so many pixels at its longest side. */
    suspend fun small(file: File, longest: Int): ImageBitmap? = read(file, longest)

    /** To be looked at: whole, but no larger than memory bears. */
    suspend fun large(file: File): ImageBitmap? = read(file, 4096)

    private suspend fun read(file: File, longest: Int): ImageBitmap? = one.withLock {
        withContext(Dispatchers.IO) {
            try { decode(file, longest)?.asImageBitmap() } catch (_: Exception) { null } catch (_: OutOfMemoryError) { null }
        }
    }

    private fun decode(file: File, longest: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        val most = max(bounds.outWidth, bounds.outHeight)
        if (most < 1) return null
        // The next power of two above, then to its size: no more is ever held.
        val raw = BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = Integer.highestOneBit(max(1, most / longest)) })
            ?: return null
        val to = turned(file)
        val by = min(1f, longest.toFloat() / max(raw.width, raw.height))
        if (by == 1f && to.isIdentity) return raw
        to.postScale(by, by)
        return Bitmap.createBitmap(raw, 0, 0, raw.width, raw.height, to, true)
    }

    private fun held(file: File) = try { ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) } catch (_: Exception) { 1 }

    /** What is wide in its file is high as it was held. */
    fun lies(file: File) = held(file) in 5..8

    /** A photograph stands as it was held. */
    private fun turned(file: File): Matrix = Matrix().apply {
        when (held(file)) {
            2 -> setScale(-1f, 1f)
            3 -> setRotate(180f)
            4 -> setScale(1f, -1f)
            5 -> { setRotate(90f); postScale(-1f, 1f) }
            6 -> setRotate(90f)
            7 -> { setRotate(-90f); postScale(-1f, 1f) }
            8 -> setRotate(-90f)
        }
    }
}

/** The line of an item's pictures, or of what is folded away and opens by [unfold]. */
@Composable
internal fun ChatStrip(
    room: ChatRoom, pictures: List<ChatPicture>, modifier: Modifier = Modifier,
    /** How much of the column it may take. */
    share: Float = 1f,
    atEnd: Boolean = false, unfold: (() -> Unit)? = null,
) {
    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = if (atEnd) Alignment.CenterEnd else Alignment.CenterStart) {
        val wide = maxWidth.value * share
        val tiles = remember(pictures, wide, unfold != null) { ChatTiles(pictures, wide, unfold != null) }
        Row(horizontalArrangement = Arrangement.spacedBy(ChatTiles.GAP.dp), verticalAlignment = Alignment.Top) {
            if (unfold != null && tiles.more > 0) More(tiles, true, unfold)
            for (tile in tiles.shown) PictureTile(room, tile)
            if (unfold == null) tiles.next?.let { next -> More(tiles, false) { room.looking = next } }
        }
    }
}

@Composable
private fun More(tiles: ChatTiles, folded: Boolean, open: () -> Unit) {
    val label = pluralStringResource(R.plurals.chat_more_pictures, tiles.more, tiles.more)
    Box(Modifier.size(ChatTiles.rest(folded).dp, tiles.high.dp).clip(RoundedCornerShape(8.dp)).background(ink.text.copy(alpha = .08f))
        .clickable(role = Role.Button, onClick = open).semantics { contentDescription = label }
        .testTag(if (folded) "chat-pictures-fold" else "chat-pictures-more"), contentAlignment = Alignment.Center) {
        Text("+${tiles.more}", color = ink.muted, fontSize = unscaled(14.5f), fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

/** The size of words that stand in a place of their own size, at every size of the text. */
@Composable
private fun unscaled(size: Float) = (size / androidx.compose.ui.platform.LocalDensity.current.fontScale.coerceAtLeast(1f)).sp

@Composable
private fun PictureTile(room: ChatRoom, tile: ChatTiles.Tile) {
    val shelf = room.shelf
    val picture = tile.picture
    val seen = shelf.tiles[picture.id]
    DisposableEffect(picture.id, shelf.age) {
        shelf.want(picture)
        onDispose { shelf.leave(picture) }
    }
    val label = t(R.string.chat_picture, said(picture.name))
    val loaded = t(R.string.chat_picture_loaded)
    val shape = RoundedCornerShape(8.dp)
    val file = shelf.files[picture.id]
    val out = pictureOut()
    var held by remember { mutableStateOf(false) }
    Box(Modifier.size(tile.wide.dp, tile.high.dp).clip(shape).background(ink.text.copy(alpha = .06f))
        .combinedClickable(role = Role.Button, onLongClickLabel = if (file == null) null else t(R.string.more),
            onLongClick = if (file == null) null else ({ held = true })) { room.looking = picture }
        .semantics { contentDescription = label; if (seen != null) stateDescription = loaded }
        .testTag("chat-picture"), contentAlignment = Alignment.Center) {
        if (seen != null) Image(seen, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = FilterQuality.Medium)
        else Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Glyph(G.Image, tint = ink.quiet, size = 18.dp)
            if (shelf.waitsForPress(picture) && tile.high > 60) Text(
                android.text.format.Formatter.formatShortFileSize(LocalContext.current, picture.bytes),
                color = ink.quiet, fontSize = unscaled(11.5f), maxLines = 1)
        }
        Box(Modifier.fillMaxSize().border(1.dp, ink.text.copy(alpha = .14f), shape))
        if (file != null) MenuPopup(held, { held = false }) { picture({ out.copy(file) }, { out.share(file) }) }
    }
}

/** Gives a chat's picture to other apps: a copy of its own, since the chat's go with the chat. */
internal class PictureOut(private val context: Context, private val scope: CoroutineScope) {
    fun copy(file: File) = give(file) { it.copy(context) }
    fun share(file: File) = give(file) { it.present(context, share = true) }

    private fun give(file: File, to: (SharedDocument) -> Unit) {
        scope.launch {
            try {
                val shared = SharedDocument.create(context, file.name)
                withContext(Dispatchers.IO) { file.copyTo(shared.file, overwrite = true) }
                to(shared)
            } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }
}

@Composable
internal fun pictureOut(): PictureOut {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    return remember(context, scope) { PictureOut(context, scope) }
}

/** What a finger held on a picture offers. */
internal fun MenuRows.picture(copy: () -> Unit, share: () -> Unit) = group {
    item(t(R.string.copy), G.Copy, "picture-copy", onClick = copy)
    item(t(R.string.share), G.Share2, "picture-share", onClick = share)
}

/** The menu of something large, where the finger was [held] on it. */
@Composable
internal fun BoxScope.MenuAt(held: Offset?, dismiss: () -> Unit, rows: MenuRows.() -> Unit) {
    // On its way out it stays where it was.
    val last = remember { arrayOf(Offset.Zero) }
    if (held != null) last[0] = held
    Box(Modifier.align(Alignment.TopStart).offset { IntOffset(last[0].x.roundToInt(), last[0].y.roundToInt()) }) {
        MenuPopup(held != null, dismiss, rows = rows)
    }
}

/** A file sent with a message that is no picture: its name. */
@Composable
internal fun ChatFileChip(name: String, modifier: Modifier = Modifier) {
    Row(modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(10.dp)).background(ink.text.copy(alpha = .08f)).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Glyph(G.File, tint = ink.muted, size = 15.dp)
        Text(name, color = ink.text, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
    }
}

/** A picture large, over the app, and from there every other of the
 * conversation: a swipe to the next one, two fingers or two taps to come
 * closer, down to close, Copy and Share, and a finger held on it for both. */
@Composable
internal fun ChatLook(room: ChatRoom, picture: ChatPicture, close: () -> Unit) {
    // Those there were when it was pressed: none comes in between.
    val pictures = remember(room) { room.items.flatMap(ChatPicture::of) }
    if (pictures.isEmpty()) return LaunchedEffect(Unit) { close() }
    val shelf = room.shelf
    val pages = rememberPagerState(pictures.indexOfFirst { it.id == picture.id }.coerceAtLeast(0)) { pictures.size }
    var bars by remember { mutableStateOf(true) }
    var closer by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val at = pages.currentPage.coerceIn(pictures.indices)
    LaunchedEffect(at) {
        closer = false
        shelf.want(pictures[at], looked = true)
        for (beside in listOf(at + 1, at - 1)) pictures.getOrNull(beside)?.let { shelf.want(it) }
    }
    DisposableEffect(Unit) { onDispose { shelf.done() } }
    LookFrame(closer, close, beside = { by -> scope.launch { pages.animateScrollToPage((at + by).coerceIn(pictures.indices)) } },
        bar = { if (bars) LookBar(said(pictures[at].name), t(R.string.chat_picture_place, at + 1, pictures.size), shelf.files[pictures[at].id], close) }) {
        HorizontalPager(pages, Modifier.fillMaxSize(), userScrollEnabled = !closer, key = { pictures[it].id }) { page ->
            LookPage(shelf, pictures[page], page == at, { closer = it }) { bars = !bars }
        }
    }
}

/** What is seen large, over the app, with its [bar] over it. It is dark in every theme: a picture is seen best so, and its bar stays readable whatever
 * lies under it. Down closes it while it is not seen [closer], and the keys to either side go to what is [beside] it. */
@Composable
internal fun LookFrame(closer: Boolean, close: () -> Unit, beside: ((Int) -> Unit)? = null, bar: @Composable () -> Unit, look: @Composable () -> Unit) {
    // How far it was drawn down.
    var pull by remember { mutableFloatStateOf(0f) }
    val scope = rememberCoroutineScope()
    val aside by rememberUpdatedState(beside)
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val view = LocalView.current
        SideEffect {
            (view.parent as? DialogWindowProvider)?.window?.let { window ->
                window.setDimAmount(0f)
                WindowCompat.getInsetsController(window, view).apply { isAppearanceLightStatusBars = false; isAppearanceLightNavigationBars = false }
            }
        }
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        Box(Modifier.fillMaxSize().testTag("look")
            .background(Color.Black.copy(alpha = 1f - min(.7f, pull / 1500f)))
            .focusRequester(focus).onKeyEvent { event ->
                val by = when (event.key) { Key.DirectionLeft -> -1; Key.DirectionRight -> 1; else -> 0 }
                if (by != 0 && event.type == KeyEventType.KeyDown) aside?.invoke(by)
                by != 0
            }.focusable()
            .pointerInput(closer) {
                // Down, while it is not seen closer.
                if (!closer) detectVerticalDragGestures(
                    onDragEnd = { if (pull > 110.dp.toPx()) close() else scope.launch { animate(pull, 0f) { value, _ -> pull = value } } },
                    onDragCancel = { pull = 0f },
                ) { change, by ->
                    pull = max(0f, pull + by)
                    change.consume()
                }
            }) {
            Box(Modifier.fillMaxSize().offset { IntOffset(0, pull.roundToInt()) }) { look() }
            if (pull == 0f) bar()
        }
    }
}

/** What is seen large by its [name], its [place] among others where it has one, the way back, and Copy and Share once its [file] is here. */
@Composable
internal fun LookBar(name: String, place: String?, file: File?, close: () -> Unit) {
    val out = pictureOut()
    val ground = Color(0xD91C1C1E)
    var copies by remember(file) { mutableIntStateOf(0) }
    var copied by remember(file) { mutableStateOf(false) }
    LaunchedEffect(file, copies) {
        if (copies > 0) {
            delay(1_600)
            copied = false
        }
    }
    @Composable fun button(glyph: G, label: String, tag: String, press: () -> Unit) =
        Box(Modifier.size(44.dp).clip(CircleShape).background(ground).border(1.dp, Color.White.copy(alpha = .12f), CircleShape)
            .clickable(role = Role.Button, onClick = press).semantics { contentDescription = label }.testTag(tag), contentAlignment = Alignment.Center) {
            Glyph(glyph, tint = Color.White, size = 19.dp)
        }
    Row(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 14.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        button(G.X, t(R.string.close), "look-close", close)
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
            Column(Modifier.widthIn(max = 420.dp).heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).background(ground)
                .border(1.dp, Color.White.copy(alpha = .12f), RoundedCornerShape(22.dp)).padding(horizontal = 18.dp, vertical = 5.dp),
                verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                Text(name, Modifier.testTag("look-name"), color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.MiddleEllipsis, lineHeight = 18.sp)
                if (place != null) Text(place, Modifier.testTag("look-place"), color = Color.White.copy(alpha = .75f),
                    fontSize = 12.5.sp, lineHeight = 16.sp)
            }
        }
        // The room of both, so that the name stays where it is.
        if (file == null) Box(Modifier.size(100.dp, 44.dp))
        else {
            button(if (copied) G.Check else G.Copy, t(if (copied) R.string.copied else R.string.copy), "look-copy") { out.copy(file); copied = true; copies++ }
            button(G.Share2, t(R.string.share), "look-share") { out.share(file) }
        }
    }
}

/** How close a picture is seen, and which part of it. */
internal class ChatLens {
    var by by mutableFloatStateOf(1f)
        private set
    var to by mutableStateOf(Offset.Zero)
        private set
    val closer get() = by > 1.01f

    fun back() {
        by = 1f
        to = Offset.Zero
    }

    /** Closer or farther around [spot], and [moved]; the picture never leaves its [place]. Says whether it is closer than whole. */
    fun come(place: IntSize, picture: ImageBitmap, more: Float, spot: Offset, moved: Offset = Offset.Zero): Boolean {
        val next = (by * more).coerceIn(1f, 8f)
        val from = spot - Offset(place.width / 2f, place.height / 2f)
        val kept = (to - from) * (next / by) + from + moved
        val fit = min(place.width / picture.width.toFloat(), place.height / picture.height.toFloat())
        val wide = max(0f, picture.width * fit * next - place.width) / 2f
        val high = max(0f, picture.height * fit * next - place.height) / 2f
        by = next
        to = Offset(kept.x.coerceIn(-wide, wide), kept.y.coerceIn(-high, high))
        return closer
    }
}

/** One picture of a conversation, as large as its place and closer. */
@Composable
private fun LookPage(shelf: ChatShelf, picture: ChatPicture, seen: Boolean, closer: (Boolean) -> Unit, tapped: () -> Unit) {
    val file = shelf.files[picture.id]
    var image by remember { mutableStateOf<ImageBitmap?>(null) }
    // It is here, but it is nothing this phone can draw.
    var broken by remember { mutableStateOf(false) }
    LaunchedEffect(file) {
        if (file == null) return@LaunchedEffect
        val read = Darkroom.large(file)
        image = read
        broken = read == null
    }
    val why = shelf.lost[picture.id]?.let { said(it) } ?: if (broken) t(R.string.chat_picture_broken) else null
    LookZoom(image, t(R.string.chat_picture, said(picture.name)), "look-picture", file, seen, closer, tapped, why)
}

/** A picture ([whole]) in the middle of its place: closer with two fingers or two taps, and whole again once it is no longer [seen]. A finger held on it
 * offers what can be done with its [file]. Until it is here, that it is waited for, or [why] it does not come. */
@Composable
internal fun LookZoom(whole: ImageBitmap?, label: String, tag: String, file: File?, seen: Boolean = true, closer: (Boolean) -> Unit, tapped: () -> Unit, why: String? = null) {
    val lens = remember { ChatLens() }
    val out = pictureOut()
    val haptic = LocalHapticFeedback.current
    val here by rememberUpdatedState(file)
    var held by remember { mutableStateOf<Offset?>(null) }
    LaunchedEffect(seen) { if (!seen) lens.back() }
    // Each listens for itself: a touch is heard by both from the first one on.
    Box(Modifier.fillMaxSize()
        .pointerInput(whole) {
            detectTapGestures(onTap = { tapped() }, onLongPress = { spot ->
                if (whole != null && here != null) {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    held = spot
                }
            }, onDoubleTap = { spot ->
                if (whole != null) closer(lens.come(size, whole, if (lens.closer) 1f / lens.by else 3f, spot))
            })
        }
        .pointerInput(whole) {
            awaitEachGesture {
                awaitFirstDown(requireUnconsumed = false)
                do {
                    val event = awaitPointerEvent()
                    if (whole != null && (event.changes.size > 1 || lens.closer)) {
                        val zoom = event.calculateZoom()
                        val pan = event.calculatePan()
                        if (zoom != 1f || pan != Offset.Zero) closer(lens.come(size, whole, zoom, event.calculateCentroid(useCurrent = false), pan))
                        for (change in event.changes) if (change.positionChanged()) change.consume()
                    }
                } while (event.changes.any { it.pressed })
            }
        }, contentAlignment = Alignment.Center) {
        when {
            whole != null -> Image(whole, label, Modifier.fillMaxSize().testTag(tag).graphicsLayer {
                scaleX = lens.by; scaleY = lens.by; translationX = lens.to.x; translationY = lens.to.y
            }, contentScale = ContentScale.Fit, filterQuality = FilterQuality.High)
            why != null -> Text(why, Modifier.padding(24.dp), color = Color.White.copy(alpha = .75f), fontSize = 16.sp)
            else -> WorkSign(size = 26.dp)
        }
        MenuAt(held, { held = null }) { picture({ here?.let(out::copy) }, { here?.let(out::share) }) }
    }
}
