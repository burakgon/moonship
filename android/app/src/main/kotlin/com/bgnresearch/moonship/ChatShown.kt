package com.bgnresearch.moonship

import android.content.Context
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatMedia
import com.bgnresearch.moonship.bridge.media
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.Type
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.IDN
import java.net.URI
import java.net.URL
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** One of the pictures that an answer shows where it is written, `![words](target)`. */
internal data class ShownPicture(
    /** What it is called there: "" where it has no words. */
    val words: String,
    /** How its file is written there. */
    val target: String,
    val state: State,
) {
    sealed interface State {
        /** This one of its answer's pictures. */
        data class There(val picture: ChatPicture) : State
        /** There is none to see, and why. */
        data class Not(val why: Why) : State
        /** No picture: a film or a sound, which plays there. */
        data class Plays(val media: ChatMedia) : State
        /** One of the web. Nothing fetches it before its reader asks for it: its server would be told that somebody reads the answer. */
        data class Web(val url: String) : State
    }
    enum class Why(val said: String, val words: Int) {
        Gone("gone", R.string.shown_gone), Kind("kind", R.string.shown_kind), Large("large", R.string.shown_large), Late("late", R.string.shown_late);
        companion object { fun of(said: String) = entries.firstOrNull { it.said == said } ?: Kind }
    }

    /** By its words, else by its file. */
    val name: String get() = visibleText(words.ifBlank { target.trimEnd('/').substringAfterLast('/').ifEmpty { target } })

    companion object {
        /** One is as large as it is, and never larger than this, or than its column is wide. */
        const val MOST = 480f
        private const val LEAST = 16f

        fun size(wide: Float, high: Float, room: Float = MOST): Pair<Float, Float> {
            val by = min(1f, min(min(MOST, room) / wide, MOST / high))
            return max(LEAST, (wide * by).roundToInt().toFloat()) to max(LEAST, (high * by).roundToInt().toFloat())
        }

        /** [blocks], the words of [item], with its pictures in the place of each paragraph that has nothing else, all of them known or of the web. */
        fun placed(blocks: List<MdBlock>, item: ChatItem): List<MdBlock> {
            if (item.kind != "text" || blocks.none(::shows)) return blocks
            val told = item.json.optJSONArray("pictures").objects()
            val here = ChatPicture.of(item).associateBy { it.n }
            val media = item.media
            fun all(blocks: List<MdBlock>): List<MdBlock> = blocks.map { block ->
                if (block is MdBlock.Paragraph) alone(block.spans, told, here, media)?.let(MdBlock::Pictures) ?: block else block.within(::all)
            }
            return all(blocks)
        }

        /** Whether a paragraph in it begins with a picture: of most answers there is none, and they are read at every word that comes. */
        private fun shows(block: MdBlock): Boolean =
            if (block is MdBlock.Paragraph) block.spans.firstOrNull { it.text.isNotBlank() }?.picture == true else block.inside.any { shows(it.second) }

        private fun alone(spans: List<MdSpan>, told: List<JSONObject>, here: Map<Int, ChatPicture>, media: List<ChatMedia>): List<ShownPicture>? {
            val all = ArrayList<ShownPicture>()
            for (span in spans) {
                val target = span.link
                if (!span.picture || target == null) { if (span.text.isBlank()) continue else return null }
                all += ShownPicture(if (span.text == target) "" else span.text, target, known(target, told, here, media) ?: return null)
            }
            return all.ifEmpty { null }
        }

        /** What the picture is that an answer shows by [target]. None where nothing is known of it. */
        private fun known(target: String, told: List<JSONObject>, here: Map<Int, ChatPicture>, media: List<ChatMedia>): State? {
            media.firstOrNull { it.written == target }?.let { return State.Plays(it) }
            val at = told.indexOfFirst { it.optString("as") == target }.takeIf { it >= 0 } ?: told.indexOfFirst { !it.has("as") && leads(target, it.optString("file")) }
            if (at < 0) return web(target)?.let(State::Web)
            return here[at]?.let { State.There(it.copy(shown = true)) } ?: told[at].optString("why").ifEmpty { null }?.let { State.Not(Why.of(it)) }
        }

        /** The address of one of the web that may be fetched from here: over a line nobody else reads, and with no name or word of a person in it. */
        fun web(target: String): String? {
            val whole = if (target.startsWith("//")) "https:$target" else target
            if (whole.length >= 4096 || !whole.startsWith("https://", ignoreCase = true)) return null
            return whole.takeIf { host(it) != null && try { URL(it).userInfo == null } catch (_: java.net.MalformedURLException) { false } }
        }

        /** The name of its server as the net has it: one of other letters that looks like a known one reads otherwise. */
        fun host(url: String): String? = try { IDN.toASCII(URL(url).host).lowercase().ifEmpty { null } } catch (_: Exception) { null }

        /** Whether the file at [path] is the one that [target] names, for a program that does not say so (before 0.52). */
        fun leads(target: String, path: String): Boolean {
            val file = target.removePrefix("file://")
            if (file.startsWith('/')) return file == path
            var within = file.removePrefix("~/")
            while (within.startsWith("./")) within = within.drop(2)
            return within.isNotEmpty() && path.endsWith("/$within")
        }

        /** Those of an answer that stand under it, as they have no place of their own in its [blocks]. */
        fun others(item: ChatItem, blocks: List<MdBlock>): List<ChatPicture> {
            val all = ChatPicture.of(item)
            if (all.isEmpty()) return all
            val shown = shown(blocks).mapNotNullTo(HashSet()) { (it.state as? State.There)?.picture?.n }
            return all.filter { it.n !in shown }
        }

        /** What plays under it, as it has no place of its own in its [blocks]. */
        fun playing(item: ChatItem, blocks: List<MdBlock>): List<ChatMedia> {
            val all = item.media
            if (all.isEmpty()) return all
            val shown = shown(blocks).mapNotNullTo(HashSet()) { (it.state as? State.Plays)?.media?.n }
            return all.filter { it.n !in shown }
        }

        private fun shown(blocks: List<MdBlock>): List<ShownPicture> = blocks.flatMap { block -> if (block is MdBlock.Pictures) block.shown else shown(block.inside.map { it.second }) }
    }
}

/** The chat whose answer is drawn: it brings its pictures, and shows them large. */
internal val LocalPictures = compositionLocalOf<ChatRoom?> { null }

/** The pictures that an answer shows where they are written, side by side as far as there is room, each with its words under it. How large one is, is known before a byte of it is here:
 * nothing moves as it comes. */
@Composable
internal fun ShownPictures(shown: List<ShownPicture>) {
    val room = LocalPictures.current
    BoxWithConstraints(Modifier.fillMaxWidth().testTag("chat-shown-pictures")) {
        val wide = maxWidth.value
        FlowRow(horizontalArrangement = Arrangement.spacedBy(ChatTiles.GAP.dp), verticalArrangement = Arrangement.spacedBy(ChatTiles.GAP.dp)) {
            for (one in shown) when (val state = one.state) {
                is ShownPicture.State.There -> if (room != null) {
                    val (w, h) = ShownPicture.size(state.picture.wide, state.picture.high, wide)
                    Captioned(one, w, wide) { PictureTile(room, ChatTiles.Tile(state.picture, w, h), one.words) }
                }
                is ShownPicture.State.Plays -> if (room != null) ChatPlayRow(room, state.media, wide)
                is ShownPicture.State.Not -> NoPicture(one, state.why)
                is ShownPicture.State.Web -> WebPicture(one, state.url, wide, room)
            }
        }
    }
}

/** A picture with what it is called under it. The words under a narrow one have room of their own. */
@Composable
private fun Captioned(one: ShownPicture, wide: Float, room: Float, picture: @Composable () -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
    picture()
    if (one.words.isNotBlank()) Text(visibleText(one.words), Modifier.widthIn(max = max(wide, min(room, 160f)).dp).clearAndSetSemantics {}, color = ink.muted, style = Type.second)
}

/** The sign of a picture with what it is called and what is to be said of it, where it is not to be seen. */
@Composable
private fun PicturePlate(name: String, under: String, modifier: Modifier = Modifier) =
    Row(modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Glyph(G.Image, Modifier.padding(top = 2.dp), tint = ink.muted, size = 16.dp)
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, color = ink.text, style = Type.row, maxLines = 3, overflow = TextOverflow.Ellipsis)
            Text(under, color = ink.muted, style = Type.second)
        }
    }

/** What stands where an answer shows a picture and there is none to see: what it is called and why. A press opens the file, where one is there. */
@Composable
private fun NoPicture(one: ShownPicture, why: ShownPicture.Why) {
    val open = LocalChatLink.current
    val leads = why != ShownPicture.Why.Gone && ChatLink.of(one.target) != null
    val name = t(R.string.chat_picture, one.name)
    PicturePlate(one.name, t(why.words), Modifier.clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .06f))
        .clickable(enabled = leads, role = Role.Button) { open(one.target) }.semantics(mergeDescendants = true) { contentDescription = name }.testTag("chat-no-picture"))
}

/** A picture of the web: what it is called, where it is, and Show Picture; and once somebody asked for it, itself. */
@Composable
private fun WebPicture(one: ShownPicture, url: String, wide: Float, room: ChatRoom?) {
    val here = WebPictures.here[url]
    val context = LocalContext.current
    val open = LocalChatLink.current
    var held by remember { mutableStateOf(false) }
    var looks by remember { mutableStateOf(false) }
    val name = t(R.string.chat_picture, one.name)
    if (here != null) {
        val (w, h) = ShownPicture.size(here.wide, here.high, wide)
        var image by remember(here) { mutableStateOf<ImageBitmap?>(null) }
        val density = androidx.compose.ui.platform.LocalDensity.current.density
        LaunchedEffect(here) { image = Darkroom.small(here.file, (max(w, h) * density).roundToInt()) }
        Captioned(one, w, wide) {
            val shape = RoundedCornerShape(8.dp)
            val out = pictureOut()
            Box(Modifier.size(w.dp, h.dp).clip(shape).background(ink.text.copy(alpha = .06f)).combinedClickable(role = Role.Button, onLongClick = { held = true }) { looks = true }
                .semantics { contentDescription = name }.border(1.dp, ink.text.copy(alpha = .14f), shape).testTag("chat-web-shown")) {
                image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = FilterQuality.Medium) }
                MenuPopup(held, { held = false }) { picture({ out.copy(here.file) }, { out.share(here.file) }) }
            }
        }
        if (looks) {
            var bars by remember { mutableStateOf(true) }
            var closer by remember { mutableStateOf(false) }
            var whole by remember { mutableStateOf<ImageBitmap?>(null) }
            LaunchedEffect(here) { whole = Darkroom.large(here.file) }
            LookFrame(closer, { looks = false }, bar = { if (bars) LookBar(one.name, null, here.file) { looks = false } }) {
                LookZoom(whole, name, "look-picture", here.file, closer = { closer = it }, tapped = { bars = !bars })
            }
        }
        return
    }
    val lost = WebPictures.lost[url]
    val loads = url in WebPictures.loads
    val host = ShownPicture.host(url).orEmpty()
    Box {
        FlowRow(Modifier.clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .06f)).combinedClickable(onLongClick = { held = true }) {}.testTag("chat-web-picture"),
            itemVerticalAlignment = Alignment.CenterVertically) {
            PicturePlate(one.name, if (lost == null) host else host + "\n" + t(lost), Modifier.semantics(mergeDescendants = true) { contentDescription = name })
            Box(contentAlignment = Alignment.Center) {
                WordButton(t(R.string.shown_show), "chat-show-picture", Modifier.padding(horizontal = 12.dp), enabled = !loads) { room?.host?.scope?.let { WebPictures.load(url, it, context) } }
                if (loads) WorkSign(size = 18.dp)
            }
        }
        MenuPopup(held, { held = false }) {
            group {
                item(t(R.string.held_browser), G.ArrowUpRight, "web-picture-open") { open(url) }
                item(t(R.string.held_link), G.Copy, "web-picture-copy") { context.copies(url) }
            }
        }
    }
}

/** The pictures of the web that were asked for: each is there in every chat until the app is closed, and none is fetched by itself, as its server would learn that somebody reads the
 * answer it is in. */
internal object WebPictures {
    class Here(val file: File, val wide: Float, val high: Float)
    class Lost(val words: Int) : Exception()

    val here = mutableStateMapOf<String, Here>()
    val loads = mutableStateMapOf<String, Unit>()
    /** Why one did not come. */
    val lost = mutableStateMapOf<String, Int>()
    private const val MOST = 20 shl 20
    private const val PIXELS = 50_000_000L
    private var begun = false

    /** A person asks for it. */
    fun load(url: String, scope: CoroutineScope, context: Context) {
        if (url in here || url in loads) return
        loads[url] = Unit
        lost -= url
        val folder = File(context.applicationContext.cacheDir, "web-pictures")
        scope.launch {
            try {
                here[url] = withContext(Dispatchers.IO) {
                    // Those of the app before this one go first.
                    if (!begun) folder.deleteRecursively()
                    begun = true
                    keep(data(url), url, folder)
                }
            } catch (cancelled: kotlinx.coroutines.CancellationException) { throw cancelled } catch (why: Lost) { lost[url] = why.words } catch (_: Exception) { lost[url] = R.string.shown_not_loaded } finally { loads -= url }
        }
    }

    /** All of it: over https alone, wherever it is sent on to, with nothing that says who reads, and no more than a chat shows. */
    fun data(url: String, open: (URL) -> HttpURLConnection = { it.openConnection() as HttpURLConnection }): ByteArray {
        var next = url
        repeat(6) {
            val line = open(URL(next)).apply {
                instanceFollowRedirects = false
                useCaches = false
                connectTimeout = 20_000
                readTimeout = 20_000
                setRequestProperty("User-Agent", "Mozilla/5.0")
                setRequestProperty("Accept", "image/*")
            }
            try {
                val code = line.responseCode
                if (code in 300..399) {
                    val to = line.getHeaderField("Location") ?: throw Lost(R.string.shown_not_loaded)
                    next = ShownPicture.web(URI(next).resolve(to).toString()) ?: throw Lost(R.string.shown_not_loaded)
                    return@repeat
                }
                if (code != 200) throw Lost(R.string.shown_not_loaded)
                if (line.contentLengthLong > MOST) throw Lost(R.string.shown_large)
                val out = ByteArrayOutputStream()
                line.inputStream.use { from ->
                    val part = ByteArray(64 shl 10)
                    while (true) {
                        val count = from.read(part)
                        if (count < 0) return out.toByteArray()
                        if (out.size() + count > MOST) throw Lost(R.string.shown_large)
                        out.write(part, 0, count)
                    }
                }
            } finally { line.disconnect() }
        }
        throw Lost(R.string.shown_not_loaded)
    }

    /** What it is, is what its bytes say, and not its name or its server: one of the kinds that a chat shows of files, too. */
    private fun keep(data: ByteArray, url: String, folder: File): Here {
        val told = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, told)
        val type = told.outMimeType
        if (type !in setOf("image/png", "image/jpeg", "image/gif", "image/webp") || told.outWidth < 1 || told.outHeight < 1) throw Lost(R.string.shown_kind)
        if (told.outWidth.toLong() * told.outHeight > PIXELS) throw Lost(R.string.shown_large)
        val file = File(File(folder, UUID.randomUUID().toString()).apply { mkdirs() }, ChatShelf.file(url.substringBefore('?').substringAfterLast('/'), type!!)).apply { writeBytes(data) }
        val lies = Darkroom.lies(file)
        return Here(file, (if (lies) told.outHeight else told.outWidth).toFloat(), (if (lies) told.outWidth else told.outHeight).toFloat())
    }
}
