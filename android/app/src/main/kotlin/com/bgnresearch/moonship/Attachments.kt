package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.runtime.mutableStateListOf
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Shell
import java.io.Closeable
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

internal const val ATTACHMENT_LIMIT = 64L shl 20

internal suspend fun stageAttachment(source: InputStream, output: OutputStream, max: Long = ATTACHMENT_LIMIT): Long {
    val bytes = ByteArray(64 shl 10)
    var size = 0L
    while (true) {
        currentCoroutineContext().ensureActive()
        val count = source.read(bytes)
        if (count < 0) break
        if (count <= 0) throw LinkException(Failure.CannotRead)
        if (count > max - size) throw LinkException(Failure.Overflow)
        output.write(bytes, 0, count)
        size += count
    }
    return size
}

/** The document provider may give different bytes on a subsequent read.
 * Review and upload one private, capped snapshot, outside the share provider. */
internal class Attachment private constructor(
    val name: String, private val file: File, val size: Long, val image: Bitmap?,
) : Closeable {
    override fun close() { file.delete() }

    suspend fun export(context: Context): SharedDocument {
        val document = SharedDocument.create(context, name)
        try {
            withContext(Dispatchers.IO) {
                file.inputStream().use { input ->
                    val written = document.file.outputStream().use { output -> stageAttachment(input, output) }
                    if (written != size) throw LinkException(Failure.CannotWrite)
                }
            }
            return document
        } catch (error: Throwable) {
            document.close()
            throw error
        }
    }

    suspend fun upload(host: Computer, progress: (Long) -> Unit): String {
        val files = host.files()
        return withContext(Dispatchers.IO) {
            file.inputStream().use { stream ->
                withContext(Dispatchers.Main.immediate) { files.upload(stream, size, name, progress = progress) }
            }
        }
    }

    companion object {
        private fun root(context: Context) = File(context.cacheDir, "attachments")
        fun prune(context: Context) {
            val cutoff = System.currentTimeMillis() - 60 * 60 * 1000
            root(context).listFiles()?.filter { it.lastModified() < cutoff }?.forEach { it.delete() }
        }

        suspend fun read(context: Context, uri: Uri, imageOnly: Boolean): Attachment {
            val document = SelectedDocument.read(context, uri) {}
            if ((document.size ?: 0) > ATTACHMENT_LIMIT) throw LinkException(Failure.Overflow)
            return snapshot(context, document.name, imageOnly) { output ->
                val source = context.contentResolver.openInputStream(uri) ?: throw LinkException(Failure.CannotRead)
                val bytes = source.use { stageAttachment(it, output) }
                if (document.size?.let { it != bytes } == true) throw LinkException(Failure.CannotRead)
                bytes
            }
        }

        suspend fun movie(context: Context, file: File): Attachment =
            snapshot(context, "Preview.mp4", imageOnly = false, decode = false) { output ->
                val length = file.length()
                if (length !in 1L..ATTACHMENT_LIMIT) throw LinkException(Failure.Overflow)
                val size = file.inputStream().use { stageAttachment(it, output) }
                if (length != size) throw LinkException(Failure.CannotRead)
                size
            }

        suspend fun capture(context: Context, render: () -> Bitmap): Attachment =
            snapshot(context, "Preview.png", imageOnly = true) { output ->
                val flat = render()
                try {
                    if (!flat.compress(Bitmap.CompressFormat.PNG, 100, output)) throw LinkException(Failure.CannotWrite)
                } finally {
                    flat.recycle()
                }
                // The final length comes from the closed file, never an estimate.
                null
            }

        private suspend fun snapshot(
            context: Context, name: String, imageOnly: Boolean, decode: Boolean = true,
            copy: suspend (OutputStream) -> Long?,
        ): Attachment {
            val path = File(root(context), UUID.randomUUID().toString())
            try {
                return withContext(Dispatchers.IO) {
                    path.parentFile?.mkdirs()
                    val expected = path.outputStream().use { copy(it) }
                    val bytes = path.length()
                    if (bytes > ATTACHMENT_LIMIT) throw LinkException(Failure.Overflow)
                    if (expected != null && expected != bytes) throw LinkException(Failure.CannotRead)
                    val image = if (!decode) null else try {
                        FilePreview.decode(path)
                    } catch (_: Exception) { null } catch (_: OutOfMemoryError) { null }
                    if (imageOnly && image == null) throw LinkException(Failure.CannotRead)
                    Attachment(name, path, bytes, image)
                }
            } catch (error: Throwable) {
                path.delete()
                throw error
            }
        }
    }
}

internal data class FileReference(val path: String, val name: String = path.substringAfterLast('/')) {
    val quoted = Shell.pathForPaste(path)
    fun addTo(text: String) = text + (if (text.lastOrNull()?.isWhitespace() == false) " " else "") + quoted + " "
    fun uniqueIn(text: String) = text.indexOf(quoted).let { it >= 0 && text.indexOf(quoted, it + 1) < 0 }
    fun removeFrom(text: String): String {
        if (!uniqueIn(text)) return text
        val at = text.indexOf(quoted)
        val end = at + quoted.length
        return text.removeRange(at, if (text.getOrNull(end) == ' ') end + 1 else end)
    }
}

/** The strings in the editor are the source of truth. Chips only provide a
 * shortcut to remove one unchanged, unambiguous uploaded path. */
internal class FileReferences {
    val items = mutableStateListOf<FileReference>()
    fun add(value: FileReference) {
        items.removeAll { it.path == value.path }
        items.add(value)
        if (items.size > 32) items.removeAt(0)
    }
}

/** Pin the actual editor, account, connection and pending question before
 * opening a picker or a voice dialog. Changing panes can never redirect it. */
internal class DraftDestination private constructor(
    val host: Computer, val label: String, private val references: FileReferences,
    private val check: () -> Boolean, private val read: () -> String, private val write: (String) -> Unit,
    private val max: Int,
) {
    private val token = host.connectionId
    private val account = host.accountKey
    private val profile = host.profile
    val computer = profile.name
    val user = profile.endpoint.user
    val valid get() = host.interactive && host.connectionId == token && host.accountKey == account &&
        profile.sameTarget(host.profile) && check()

    private fun append(update: (String) -> String): Int? {
        if (!valid) return R.string.target_changed
        val next = update(read())
        if (next.toByteArray().size > max || '\u0000' in next) return R.string.attach_long
        write(next)
        return null
    }

    fun add(value: FileReference): Int? {
        val problem = append(value::addTo)
        if (problem == null) references.add(value)
        return problem
    }

    fun insert(text: String): Int? = append { before ->
        before + (if (before.lastOrNull()?.isWhitespace() == false) " " else "") + text
    }

    companion object {
        fun command(target: Target): DraftDestination {
            val session = target.session
            return DraftDestination(target.host, session.facts.label + " · #${target.id}", session.references,
                { target.selected }, { session.draft }, { session.draft = it }, 1_048_576)
        }

        fun agent(page: AgentPage): DraftDestination {
            val base = page.parent
            val terminal = page.shown
            val key = page.destination
            val waiting = page.waiting?.id
            val draft = page.draft
            val program = page.program
            val label = program.agentTitle() + " · #${key ?: page.source ?: "?"}"
            return DraftDestination(page.host, label, draft.references, {
                page.ready && page.parent === base && page.shown === terminal && page.destination == key &&
                    page.draft === draft && page.program == program && draft.editable && page.waiting?.id == waiting &&
                    !draft.stale(page.waiting)
            }, { draft.text }, { draft.change(it, page.waiting) }, AgentMessage.MAX_BYTES)
        }
    }
}
