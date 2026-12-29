package com.bgnresearch.moonship

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.text.format.Formatter
import android.webkit.MimeTypeMap
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.content.ReceiveContentListener
import androidx.compose.foundation.content.TransferableContent
import androidx.compose.foundation.content.contentReceiver
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.FootField
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** What is being written, and takes files of this phone with its words: a chat's message, or new work. */
internal interface TakesFiles {
    /** The file the camera writes into, until the picture is here. */
    var shot: File?
    /** Where its files are kept. */
    val folder: File
    /** Puts [words] in where the caret is. */
    fun insert(words: String)
    /** A file for the words that stand there now, once it is read. */
    fun take(name: String?, failed: () -> Unit, read: suspend () -> ChatFile)
    /** One that another app has: what it is called is there before it is. Where it cannot be read it stays beside the words to be read once more, or is [failed]. */
    fun fetch(failed: () -> Unit, read: suspend (named: (String) -> Unit) -> ChatFile)
    /** One that is not here yet is not wanted any more. */
    fun let(one: ChatReadingFile)
    /** Whether another one can go along. */
    val takesMore: Boolean get() = true
}

/** A file that is being read for a message, or could not be ([failed]): then it is read once more ([again]) or let go. [of] is the waiting message being changed as it was chosen, by its
 * key, and [card] the question it is an answer to. */
@Stable
internal class ChatReadingFile(name: String?, of: String? = null, val card: String? = null, private val reads: (ChatReadingFile) -> Job) {
    var name by mutableStateOf(name)
    var of by mutableStateOf(of)
    var failed by mutableStateOf(false)
    private var job: Job? = null

    fun begin() { job = reads(this) }
    fun again() {
        if (!failed) return
        failed = false
        begin()
    }
    fun end() { job?.cancel() }
}

/** It can never go along, and [message] says why in the phone's own words. */
internal class NoFile(override val message: String) : Exception()

/** What the phone is asked for to go with the words [writing] holds: photos of its own, one of the camera's, files, what was copied. What
 * went wrong with one is [tell] to say.
 *
 * Each is asked for under a [name] of these words', and not under the place of a button on the screen: while the phone shows its photos or its
 * camera it may fold, turn or let the app go, and what was chosen still comes to the message it was chosen for. */
internal class ChatPickers(private val name: String, private val writing: TakesFiles, private val app: Context, private val tell: (Int) -> Unit) {
    private var photos: ActivityResultLauncher<PickVisualMediaRequest>? = null
    private var files: ActivityResultLauncher<Array<String>>? = null
    private var camera: ActivityResultLauncher<Uri>? = null
    private var allow: ActivityResultLauncher<String>? = null
    /** Several chosen at once come in the order they were chosen, however long each takes to read. */
    private val order = Mutex()

    fun register(registry: ActivityResultRegistry) {
        photos = registry.register("$name-photo", ActivityResultContracts.PickMultipleVisualMedia(PHOTOS)) { all -> for (uri in all) take(uri, image = app.contentResolver.getType(uri)?.startsWith("video/") != true) }
        files = registry.register("$name-file", ActivityResultContracts.OpenMultipleDocuments()) { all -> for (uri in all) take(uri, image = false) }
        camera = registry.register("$name-camera", ActivityResultContracts.TakePicture()) { taken -> if (taken) developed() else writing.shot = null }
        allow = registry.register("$name-allow", ActivityResultContracts.RequestPermission()) { granted ->
            val shot = writing.shot
            if (granted && shot != null) {
                if (!open(camera, uri(shot))) writing.shot = null
            } else {
                writing.shot = null
                if (!granted) tell(R.string.foot_no_camera)
            }
        }
    }

    fun unregister() {
        for (one in listOfNotNull(photos, files, camera, allow)) one.unregister()
        photos = null
        files = null
        camera = null
        allow = null
    }

    fun photo() { open(photos, PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
    fun file() { open(files, arrayOf("*/*")) }

    /** Goes to the app that has it, unless the phone has none: then that is said. */
    private fun <T> open(way: ActivityResultLauncher<T>?, with: T): Boolean = try {
        way?.launch(with)
        true
    } catch (_: ActivityNotFoundException) {
        tell(R.string.foot_no_app)
        false
    }

    fun photograph() {
        writing.shot = SharedDocument.photo(app)
        allow?.launch(Manifest.permission.CAMERA)
    }

    /** The camera's picture is there. One that nobody told of, for the app was gone meanwhile, is taken too. */
    fun developed() {
        val shot = writing.shot ?: return
        writing.shot = null
        if (shot.length() > 0) take(uri(shot), image = true)
    }

    /** Waits for whoever tells of a picture before it is looked for. */
    suspend fun late() {
        if (writing.shot?.takeIf { it.length() > 0 } == null) return
        delay(2_000)
        developed()
    }

    private fun uri(file: File): Uri = FileProvider.getUriForFile(app, app.packageName + ".exports", file)

    /** What was copied: a picture or a file goes with the words, where that takes [files]; words go where the caret is. */
    fun paste(files: Boolean) = paste(app.getSystemService(ClipboardManager::class.java)?.primaryClip, files)

    private fun paste(clip: ClipData?, files: Boolean) {
        val items = clip?.let { all -> (0 until all.itemCount).map(all::getItemAt) }.orEmpty()
        // The address of a page is words.
        val uris = items.mapNotNull { it.uri }.filter { it.scheme == ContentResolver.SCHEME_CONTENT }
        if (uris.isNotEmpty() && files) {
            // What was copied can be words and pictures at once: both come, the words first, where the caret is.
            val beside = items.mapNotNull { it.text?.toString() }.filter { said -> said.isNotBlank() && uris.none { it.toString() == said } }.joinToString("\n")
            if (beside.isNotEmpty()) writing.insert(beside)
            return bring(uris)
        }
        val words = items.firstOrNull()?.coerceToText(app)?.toString()
        if (words.isNullOrEmpty()) tell(R.string.clipboard_empty) else writing.insert(words)
    }

    /** What a keyboard gave may be read for as long as somebody has this. */
    @OptIn(ExperimentalFoundationApi::class)
    private var given: TransferableContent? = null

    /** What is pasted into the field, dropped on it or given by the keyboard, where that is more than words: these are the field's own. */
    @OptIn(ExperimentalFoundationApi::class)
    fun received(content: TransferableContent, files: Boolean): TransferableContent? {
        val clip = content.clipEntry.clipData
        if (!files || (0 until clip.itemCount).none { clip.getItemAt(it).uri != null }) return content
        given = content
        paste(clip, true)
        return null
    }

    /** Files that another app gave, in their order. */
    fun bring(files: List<Uri>) = files.forEach { take(it, image = app.isPicture(it)) }

    private fun take(uri: Uri, image: Boolean) {
        if (writing.takesMore) read(uri, image) else tell(R.string.card_files_most)
    }

    private fun read(uri: Uri, image: Boolean) = writing.fetch({ tell(R.string.failure_read) }) { named ->
        val name = SelectedDocument.read(app, uri) {}.name
        named(name)
        order.withLock {
            val read = try { Attachment.read(app, uri, image, MOST_BYTES) } catch (error: LinkException) {
                throw if (error.failure == Failure.Overflow) NoFile(app.getString(R.string.foot_too_large, visibleText(name), Formatter.formatShortFileSize(app, MOST_BYTES))) else error
            }
            val shown = read.forAgent()
            val staged = shown ?: read
            try {
                val target = File(writing.folder.apply { mkdirs() }, UUID.randomUUID().toString() + "-" + staged.name.replace('/', '_'))
                try { withContext(Dispatchers.IO) { staged.file.copyTo(target) } } catch (error: Throwable) {
                    target.delete()
                    throw error
                }
                val type = when (shown) {
                    // A picture no model is shown is a file like any other.
                    null -> null
                    else -> if (shown.name != read.name) "image/jpeg"
                        else app.contentResolver.getType(uri) ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(staged.name.substringAfterLast('.', "").lowercase())
                }
                ChatFile(staged.name, type ?: "application/octet-stream", target.length(), target, staged.image,
                    if (shown == null) app.getString(R.string.foot_as_file, staged.name) else null)
            } finally {
                staged.close()
            }
        }
    }
}

@Composable
internal fun chatPickers(room: ChatRoom) = chatPickers("chat-${room.host.id}-${room.chat}", room.writing) { room.host.notice = it }

@Composable
internal fun chatPickers(name: String, writing: TakesFiles, tell: (Int) -> Unit): ChatPickers {
    val app = LocalContext.current.applicationContext
    val registry = checkNotNull(LocalActivityResultRegistryOwner.current).activityResultRegistry
    val pickers = remember(name, writing) { ChatPickers(name, writing, app, tell) }
    DisposableEffect(pickers, registry) {
        pickers.register(registry)
        onDispose { pickers.unregister() }
    }
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(pickers, owner) { owner.repeatOnLifecycle(Lifecycle.State.RESUMED) { pickers.late() } }
    return pickers
}

/** A picture or a file that is pasted into a field goes with its words, as one chosen under "+" does; so does one that is dropped on it, and what a keyboard gives. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun Modifier.takesFiles(pickers: ChatPickers, files: Boolean): Modifier {
    val takes by rememberUpdatedState(files)
    return contentReceiver(remember(pickers) { ReceiveContentListener { pickers.received(it, takes) } })
}

/** What goes with the words, over them in the pill: each file with its size, those that are being read, and what a window put beside the words,
 * each with its way out. */
@Composable
internal fun ChatEnclosed(room: ChatRoom) {
    val writing = room.writing
    val here = writing.editing?.key
    val reading = writing.reading.filter { it.of == here }
    var read by remember(room) { mutableStateOf<ChatFile?>(null) }
    read?.let { file -> if (file.isPicture) AttachedLook(writing.files, file) { read = null } else PastedSheet(file, { writing.words(file) }) { read = null } }
    if (writing.files.isEmpty() && reading.isEmpty() && writing.quotes.isEmpty() && writing.kept.isEmpty()) return
    val app = LocalContext.current
    EnclosedRow("chat-files") {
        for (quote in writing.quotes) SaidQuote(quote.optString("from"), quote.optString("text"), quote.opt("code") as? String).let { said ->
            var menu by remember(quote) { mutableStateOf(false) }
            var remarks by remember(quote) { mutableStateOf(false) }
            val remark = quote.optString("remark")
            Box {
                Enclosed(quotedFrom(said.from).ifEmpty { t(R.string.foot_quote) }, remark.ifEmpty { said.first }, { Glyph(if (remark.isEmpty()) G.Reply else G.Pencil, tint = ink.muted, size = 18.dp) },
                    Modifier.testTag("quote-${said.from}"), open = { menu = true }) { writing.removeKept(quote) }
                MenuPopup(menu, { menu = false }) {
                    group {
                        item(t(if (remark.isEmpty()) R.string.quote_remark else R.string.quote_remark_change), G.Pencil, "quote-remark") { remarks = true }
                        item(t(R.string.quote_shows), G.Reply, "quote-shows") { room.leadsBack(said, null) }
                    }
                }
            }
            if (remarks) RemarkSheet(said, remark, { writing.remark(quote, it) }) { remarks = false }
        }
        // One that a window calls a paste has its lines here, too; its words are on the computer.
        for (file in writing.kept) file.optInt("pasted").let { lines ->
            Enclosed(if (lines > 0) t(R.string.foot_pasted) else named(file), if (lines > 0) linesSaid(lines) else size(app, file),
                { Glyph(G.FileText, tint = ink.muted, size = 18.dp) }) { writing.removeKept(file) }
        }
        EnclosedFiles(writing.files, reading, writing::remove, writing::let) { read = it }
    }
}

/** What a person has to say to a quote, under its first line. */
@Composable
private fun RemarkSheet(said: SaidQuote, before: String, keep: (String) -> Unit, dismiss: () -> Unit) {
    val field = remember { TextFieldState(before) }
    Sheet(t(R.string.quote_remark_title), dismiss) {
        QuotedWords(listOf(said), Modifier.fillMaxWidth().padding(bottom = Measure.gap))
        FootField(field, t(R.string.quote_remark_hint), G.Check, t(R.string.plan_save_note), { keep(field.text.toString()); dismiss() }, tag = "remark", keyboard = true, takesNothing = before.isNotEmpty())
    }
}

/** What goes with words, in one row over them however large they are: the words over the keyboard need the room more. */
@Composable
internal fun EnclosedRow(tag: String, content: @Composable () -> Unit) {
    val scroll = rememberScrollState()
    // One more makes it longer: what was added is seen.
    LaunchedEffect(scroll) {
        var before = Int.MAX_VALUE
        snapshotFlow { scroll.maxValue }.collect { now ->
            if (now > before) launch { scroll.animateScrollTo(now) }
            before = now
        }
    }
    OneRow {
        Row(Modifier.padding(start = 8.dp, end = 8.dp, top = 8.dp).clip(RoundedCornerShape(CORNER))
            .fades(16.dp, vertical = false, { if (scroll.canScrollBackward) 0f else 1f }, { if (scroll.canScrollForward) 0f else 1f }).horizontalScroll(scroll)
            .testTag(tag), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) { content() }
    }
}

/** The files of this phone among them, and those that are still being read: one that could not be is read once more at a press, or [let] go. A picture can be seen whole first, and a long
 * text that was pasted [read]. */
@Composable
internal fun EnclosedFiles(files: List<ChatFile>, reading: List<ChatReadingFile>, remove: (ChatFile) -> Unit, let: (ChatReadingFile) -> Unit, read: (ChatFile) -> Unit) {
    val app = LocalContext.current
    for (file in files)
        if (file.isPicture) AttachedPicture(file, { read(file) }) { remove(file) }
        else if (file.isFilm) AttachedFilm(file) { remove(file) }
        else if (file.pasted == null) Enclosed(file.name, Formatter.formatShortFileSize(app, file.size), { Glyph(G.File, tint = ink.muted, size = 18.dp) }) { remove(file) }
        else Enclosed(t(R.string.foot_pasted), linesSaid(file.pasted), { Glyph(G.FileText, tint = ink.muted, size = 18.dp) }, Modifier.testTag("pasted-chip"), { read(file) }, t(R.string.foot_pasted_open)) { remove(file) }
    for (one in reading) {
        val name = one.name?.let(::visibleText) ?: t(R.string.foot_a_file)
        if (one.failed) Enclosed(name, t(R.string.foot_unread), { Glyph(G.RotateCw, tint = ink.danger, size = 18.dp) }, Modifier.testTag("file-again"), one::again, t(R.string.foot_unread_again)) { let(one) }
        else Enclosed(name, null, { TurningRing(size = 18.dp) }) { let(one) }
    }
}

/** Files that lie on the computer already, by their paths there. */
@Composable
internal fun EnclosedThere(paths: List<String>, remove: (String) -> Unit) {
    for (path in paths) Enclosed(visibleText(path.substringAfterLast('/')), null, { Glyph(G.File, tint = ink.muted, size = 18.dp) }) { remove(path) }
}

private fun named(file: JSONObject) = file.optString("name").ifEmpty { file.optString("path").substringAfterLast('/') }
private fun size(app: Context, file: JSONObject) = file.optLong("bytes").takeIf { it > 0 }?.let { Formatter.formatShortFileSize(app, it) }

@Composable
internal fun Enclosed(name: String, note: String?, sign: @Composable () -> Unit, modifier: Modifier = Modifier, open: (() -> Unit)? = null, opens: String? = null, remove: (() -> Unit)?) {
    Row(modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(CORNER)).background(ink.text.copy(alpha = .08f)), verticalAlignment = Alignment.CenterVertically) {
        Row(if (open == null) Modifier else Modifier.heightIn(min = Measure.target).clickable(onClickLabel = opens, role = Role.Button, onClick = open), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) { sign() }
            Column(Modifier.padding(start = 2.dp, end = if (remove == null) 12.dp else 0.dp).widthIn(max = 150.dp)) {
                Text(name, color = ink.text, style = Type.second, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                if (!note.isNullOrEmpty()) Text(note, color = ink.muted, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (remove != null) {
            val label = t(R.string.foot_remove, name)
            Box(Modifier.width(40.dp).height(Measure.target).clickable(role = Role.Button, onClick = remove).semantics { contentDescription = label },
                contentAlignment = Alignment.Center) { Glyph(G.X, tint = ink.muted, size = 16.dp) }
        }
    }
}

private val CORNER = 14.dp
/** As many photos as can be chosen at once. */
private const val PHOTOS = 4
/** As large as a chat takes a file. */
private const val MOST_BYTES = 50L shl 20
