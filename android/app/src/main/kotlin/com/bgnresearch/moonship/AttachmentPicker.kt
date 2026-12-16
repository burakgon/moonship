package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.net.Uri
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.*
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Failure
import kotlinx.coroutines.*

@Composable
internal fun References(
    links: FileReferences, text: String, enabled: Boolean, onChange: (String) -> Unit,
) {
    if (links.items.isEmpty()) return
    val current = remember(links, text, links.items.toList()) { links.items.filter { it.uniqueIn(text) } }
    if (current.isEmpty()) return
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((index, item) in current.withIndex()) Row(
            Modifier.clip(RoundedCornerShape(15.dp)).background(ink.tint.copy(alpha = 0.08f)).padding(start = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Glyph(G.Paperclip, size = 16.dp)
            Text(item.name, Modifier.widthIn(max = 170.dp).padding(start = 7.dp), color = ink.tint, maxLines = 1,
                overflow = TextOverflow.Ellipsis)
            Tool(G.X, t(R.string.attach_remove, item.name), Modifier.testTag("remove-file-$index"), enabled = enabled) {
                onChange(item.removeFrom(text))
                links.items.remove(item)
            }
        }
    }
}

internal enum class AttachStart { Photo, File }

@Composable
internal fun AttachmentPicker(
    pin: DraftDestination, close: () -> Unit, extra: @Composable () -> Unit = {}, start: AttachStart? = null,
) {
    val activity = LocalActivity.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var chosen by remember(pin) { mutableStateOf<Attachment?>(null) }
    var progress by remember(pin) { mutableStateOf<FileProgress?>(null) }
    var problem by remember(pin) { mutableStateOf<Int?>(null) }
    var path by remember(pin) { mutableStateOf<String?>(null) }
    var task by remember(pin) { mutableStateOf<Job?>(null) }
    var hovering by remember(pin) { mutableStateOf(false) }
    val available = pin.valid && pin.host.canUseFiles
    val ready = available && chosen == null && progress == null
    val label = t(R.string.attach_file)
    DisposableEffect(pin) { onDispose { task?.cancel(); chosen?.close() } }

    fun choose(uri: Uri?, image: Boolean = false, release: () -> Unit = {}) {
        if (uri == null || !pin.valid || chosen != null || progress != null) {
            release()
            return
        }
        problem = null
        progress = FileProgress(label, null)
        task = scope.launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                chosen = Attachment.read(context, uri, image)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                problem = if (error.failure() == Failure.Overflow) R.string.attach_oversize else R.string.failure_read
            } finally {
                release()
                progress = null
            }
        }
    }

    fun upload(item: Attachment) {
        if (!pin.valid || item !== chosen || progress != null || path != null) return
        val start = FileProgress(item.name, item.size)
        progress = start
        problem = null
        task = scope.launch {
            try {
                val remote = item.upload(pin.host) { bytes -> scope.launch {
                    if (progress != null) progress = start.copy(completed = bytes)
                } }
                path = remote
                problem = pin.add(FileReference(remote, item.name))
                if (problem == null) close()
            } catch (cancelled: CancellationException) {
                problem = R.string.file_cancelled
                throw cancelled
            } catch (error: Exception) {
                problem = error.failure().message()
            } finally { progress = null }
        }
    }

    // Started from the key bar's "+": the system picker comes first, and
    // nothing chosen there leaves nothing behind.
    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it == null && start != null) close() else choose(it)
    }
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) {
        if (it == null && start != null) close() else choose(it, true)
    }
    var started by rememberSaveable(pin) { mutableStateOf(false) }
    LaunchedEffect(pin, start) {
        if (start == null || started) return@LaunchedEffect
        started = true
        try {
            if (start == AttachStart.Photo) pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
            else pickFile.launch(arrayOf("*/*"))
        } catch (_: Exception) { problem = R.string.failure_read }
    }
    val target = remember(activity, pin) {
        object : DragAndDropTarget {
            override fun onEntered(event: DragAndDropEvent) { hovering = true }
            override fun onExited(event: DragAndDropEvent) { hovering = false }
            override fun onEnded(event: DragAndDropEvent) { hovering = false }
            override fun onDrop(event: DragAndDropEvent): Boolean {
                hovering = false
                val data = event.toAndroidDragEvent()
                val clip = data.clipData?.takeIf { it.itemCount == 1 } ?: return false
                val uri = clip.getItemAt(0).uri?.takeIf { it.scheme == "content" } ?: return false
                val grant = activity?.requestDragAndDropPermissions(data)
                choose(uri) { grant?.release() }
                return true
            }
        }
    }
    val item = chosen
    val remote = path
    val loading = progress
    Sheet(t(if (item == null) R.string.agent_attach else R.string.attach_review), close) {
        problem?.let { ErrorNote(t(it)) }
        when {
            remote != null -> {
                CopyText(t(R.string.attach_copy))
                CopyText(remote)
                Action(t(R.string.file_copy), icon = G.Copy) { context.copy(remote); close() }
            }
            loading != null -> TransferBar(loading) { task?.cancel() }
            item != null -> {
                if (!pin.valid) ErrorNote(t(R.string.target_changed))
                item.image?.let {
                    Image(it.asImageBitmap(), item.name, Modifier.fillMaxWidth().heightIn(max = 188.dp)
                        .clip(RoundedCornerShape(14.dp)).background(ink.layer))
                }
                Group {
                    Detail(item.name, subtitle = byteSize(item.size), icon = if (item.image == null) G.File else G.Image)
                    Rule()
                    Detail(t(R.string.attach_destination, pin.computer, pin.user),
                        subtitle = t(R.string.attach_where, pin.label), icon = G.LockKeyhole)
                }
                Action(t(R.string.attach_upload), Modifier.testTag("attachment-upload"), icon = G.Upload, enabled = available) {
                    upload(item)
                }
            }
            else -> {
                extra()
                Group(Modifier.dragAndDropTarget({ ready }, target)) {
                    Detail(t(R.string.attach_photo), Modifier.testTag("attachment-photo"), icon = G.Image, enabled = ready) {
                        try { pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
                        catch (_: Exception) { problem = R.string.failure_read }
                    }
                    Rule()
                    Detail(label, Modifier.testTag("attachment-file"), icon = G.File, enabled = ready) {
                        try { pickFile.launch(arrayOf("*/*")) } catch (_: Exception) { problem = R.string.failure_read }
                    }
                    Rule()
                    Detail(t(R.string.attach_paste), Modifier.testTag("attachment-paste"), icon = G.ClipboardPaste,
                        enabled = ready) {
                        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                        val uri = clip?.takeIf { it.itemCount == 1 && it.description.hasMimeType("image/*") }
                            ?.getItemAt(0)?.uri
                        if (uri == null) problem = R.string.file_paste_empty else choose(uri, true)
                    }
                }
                when {
                    !pin.valid -> ErrorNote(t(R.string.target_changed))
                    !pin.host.canUseFiles -> ErrorNote(t(R.string.file_sftp_missing))
                    else -> CopyText(t(if (hovering) R.string.file_drop else R.string.attach_drop),
                        color = if (hovering) ink.tint else ink.quiet)
                }
            }
        }
    }
}
