package com.bgnresearch.moonship

import android.content.Context
import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A file that was sent with a message and is no picture to be seen in it. */
internal data class SentFile(val name: String, val bytes: Long?, /** Where it is on its computer. A program of before does not say. */ val path: String?) {
    val ending: String get() = name.substringAfterLast('.', "").takeIf { it.length in 1..5 && it.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' } }.orEmpty().uppercase()

    /** The sign of its kind. */
    val sign get() = when (ending.lowercase()) {
        in PICTURES -> G.Image
        in FILMS -> G.Video
        in WORDS -> G.FileText
        else -> G.File
    }

    companion object {
        private val PICTURES = setOf("png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "ico")
        private val FILMS = setOf("mp4", "mov", "m4v", "webm", "mkv", "avi", "3gp")
        private val WORDS = setOf("txt", "md", "pdf", "doc", "docx", "rtf", "odt", "csv")
        private val SOUNDS = setOf("mp3", "m4a", "wav", "ogg", "oga", "opus", "flac", "aac")
        private val PAPERS = setOf("pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "epub", "pages", "numbers", "key")
        private val PACKED = setOf("zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "tar", "zst", "dmg", "iso", "apk", "ipa", "jar", "exe", "msi", "deb", "rpm", "ttf", "otf", "woff", "woff2", "sqlite", "db")

        fun of(item: ChatItem): List<SentFile> = item.json.optJSONArray("files").objects().mapNotNull { one ->
            if (one.has("w") && one.has("h")) return@mapNotNull null
            SentFile(one.optString("name").ifEmpty { return@mapNotNull null }, one.optLong("bytes", -1).takeIf { it >= 0 }, one.optString("path").ifEmpty { null })
        }

        /** Whether the file at [path] is no text, by its name: nothing of it could be read or changed as one here. */
        fun noText(path: String): Boolean = path.substringAfterLast('/').substringAfterLast('.', "").lowercase().let { it in PICTURES || it in FILMS || it in SOUNDS || it in PAPERS || it in PACKED }
    }
}

/** Files of its computer that a chat brings here, each at a press: one that was sent with a message, or one that an answer names and that is no text to change here. Another app shows it
 * then, or is given it. [bring] fetches one, says how large it is once that is known, and how much of it is here; [there] tells whether what it brought is still kept. */
internal class ChatFetched<T : Closeable>(
    private val scope: CoroutineScope, private val there: (T) -> Boolean, private val bring: suspend (path: String, name: String, sized: (Long) -> Unit, reached: (Long) -> Unit) -> T,
) {
    inner class Coming(val name: String, size: Long?) {
        var size by mutableStateOf(size)
        var reached by mutableLongStateOf(0L)
        internal var job: Job? = null
        fun stop() { job?.cancel() }
    }
    /** One that is here and is to be shown, or handed on. */
    data class Ready<T>(val file: T, val share: Boolean)

    /** Those on their way, by their paths. */
    val coming = mutableStateMapOf<String, Coming>()
    /** Why one is not here. */
    val lost = mutableStateMapOf<String, Int>()
    /** What the page of the chat is to show: where none stands by then, nothing comes in front of what does. */
    var ready by mutableStateOf<Ready<T>?>(null)
    /** The one on its way that a link in an answer led to: nothing else says how far it is. */
    var pressed by mutableStateOf<Coming?>(null)
        private set
    private val here = HashMap<String, T>()
    /** Those that were asked for while their computer was away. */
    private val unreached = HashSet<String>()

    /** A press on the card of one: it opens, or no longer comes. It stays as it was sent, and is brought once. */
    fun press(file: SentFile, share: Boolean = false) {
        val path = file.path ?: return
        coming[path]?.let { return it.stop() }
        here[path]?.takeIf(there)?.let { ready = Ready(it, share); return }
        lost -= path
        val one = Coming(file.name, file.bytes)
        start(path, one, {
            here[path] = it
            ready = Ready(it, share)
        }) { why ->
            lost[path] = why(why, linked = false)
            if (why.failure() == Failure.Offline) unreached += path
        }
    }

    /** A press on a link that leads to one: it is brought as it is now, also where it was here before. The one before it gives way. */
    fun open(path: String, share: Boolean = false, says: (Int) -> Unit) {
        pressed?.stop()
        coming[path]?.stop()
        val one = Coming(path.substringAfterLast('/'), null)
        pressed = one
        start(path, one, { ready = Ready(it, share) }) { says(why(it, linked = true)) }
    }

    private fun start(path: String, one: Coming, got: (T) -> Unit, fails: (Exception) -> Unit) {
        coming[path] = one
        one.job = scope.launch {
            try {
                one.size?.let { if (it > MOST) throw LinkException(Failure.Overflow) }
                val file = bring(path, one.name, { size -> if (size > MOST) throw LinkException(Failure.Overflow); one.size = size }) { one.reached = it }
                if (coming[path] === one) got(file) else file.close()
            } catch (stopped: CancellationException) { throw stopped } catch (error: Exception) { if (coming[path] === one) fails(error) } finally {
                if (coming[path] === one) coming -= path
                if (pressed === one) pressed = null
            }
        }
    }

    /** Its computer is there again: that it was not is no longer said. */
    fun back() {
        unreached.forEach(lost::remove)
        unreached.clear()
    }

    /** Its chat is gone: nothing more comes. */
    fun end() {
        coming.values.toList().forEach { it.stop() }
        here.values.forEach { it.close() }
        here.clear()
    }

    companion object {
        /** The most that is brought here. */
        const val MOST = 64L shl 20

        /** [linked]: an answer names it, and it may never have been there. */
        fun why(error: Exception, linked: Boolean): Int = when (val failure = error.failure()) {
            Failure.Overflow -> R.string.fetched_large
            Failure.Offline -> R.string.fetched_away
            Failure.NotFound -> if (linked) R.string.fetched_none else R.string.fetched_gone
            else -> failure.message()
        }
    }
}

/** Those of [host]'s computer, each as a file of its own for other apps. */
internal fun fetchedOf(host: Computer) = ChatFetched<SharedDocument>(host.scope, { it.file.exists() }) { path, _, sized, reached ->
    if (!host.online) throw LinkException(Failure.Offline)
    if (!host.canUseFiles) throw LinkException(Failure.Unsupported)
    val files = host.files()
    // What is written from the home folder is found from there.
    val entry = files.entry(path.removePrefix("~/"))
    if (!entry.regular) throw LinkException(Failure.CannotRead)
    sized(entry.size ?: 0)
    SharedDocument.download(host.app, files, entry, reached)
}

/** Shows what comes, as long as the chat is in sight. */
@Composable
internal fun FetchedShown(room: ChatRoom) {
    val context = LocalContext.current
    val ready = room.fetched.ready
    LaunchedEffect(ready) {
        if (ready == null) return@LaunchedEffect
        room.fetched.ready = null
        try { ready.file.present(context, ready.share) } catch (_: Exception) { room.host.notice = R.string.fetched_no_app }
    }
    LaunchedEffect(room.host.online) { if (room.host.online) room.fetched.back() }
    DisposableEffect(room) { onDispose { room.fetched.ready = null } }
}

/** What comes of a link that was pressed, and Cancel. */
@Composable
internal fun FetchedLine(room: ChatRoom, modifier: Modifier) {
    val one = room.fetched.pressed ?: return
    var shows by remember(one) { mutableStateOf(false) }
    LaunchedEffect(one) {
        delay(450)
        shows = true
    }
    if (shows) Row(modifier.testTag("chat-fetched-line").padding(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        WorkSign(size = 16.dp)
        Column(Modifier.weight(1f)) {
            Text(visibleText(one.name), color = ink.text, style = Type.row, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            Text(far(one.reached, one.size), color = ink.muted, style = Type.second)
        }
        WordButton(t(R.string.cancel), "chat-fetched-cancel") { one.stop() }
    }
}

@Composable
internal fun far(reached: Long, size: Long?): String {
    val context: Context = LocalContext.current
    fun words(bytes: Long) = Formatter.formatShortFileSize(context, bytes)
    return if (size == null || size <= 0) words(reached) else t(R.string.fetched_of, words(reached), words(size))
}

/** A file sent with a message: what it is called, its kind and size. A press opens it in another app. */
@Composable
internal fun SentFileCard(room: ChatRoom, file: SentFile, modifier: Modifier = Modifier) {
    val fetched = room.fetched
    val context = LocalContext.current
    val coming = file.path?.let(fetched.coming::get)
    val lost = file.path?.let(fetched.lost::get)
    var held by remember { mutableStateOf(false) }
    Box(modifier) {
        Row(Modifier.width(280.dp).heightIn(min = 52.dp).clip(RoundedCornerShape(12.dp)).background(Plane.field)
            .combinedClickable(enabled = file.path != null, role = Role.Button, onLongClick = { held = true }) { fetched.press(file) }
            .semantics(mergeDescendants = true) {}.testTag("chat-sent-file").padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { if (coming == null) Glyph(file.sign, tint = ink.muted, size = 18.dp) else WorkSign(size = 18.dp) }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(visibleText(file.name), color = ink.text, style = Type.row, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
                val under = when {
                    coming != null -> far(coming.reached, coming.size)
                    lost != null -> t(lost)
                    else -> listOfNotNull(file.ending.ifEmpty { null }, file.bytes?.let { Formatter.formatShortFileSize(context, it) }).joinToString(" · ")
                }
                if (under.isNotEmpty()) Text(under, color = if (lost != null && coming == null) ink.danger else ink.muted, style = Type.second)
            }
        }
        MenuPopup(held, { held = false }) { sentFile(room, file, context) }
    }
}

/** What a finger held on a file of the chat offers. */
internal fun MenuRows.sentFile(room: ChatRoom, file: SentFile, context: Context) {
    val path = file.path ?: return
    val comes = path in room.fetched.coming
    group {
        item(t(R.string.open), G.File, "sent-open") { if (!comes) room.fetched.press(file) }
        item(t(R.string.held_share), G.Share2, "sent-share") { if (!comes) room.fetched.press(file, share = true) }
        item(t(R.string.held_path), G.Copy, "sent-path") { room.host.notice = if (context.copies(path)) R.string.copied else R.string.failure_overflow }
    }
}
