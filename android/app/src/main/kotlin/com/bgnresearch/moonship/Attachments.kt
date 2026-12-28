package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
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
    val name: String, internal val file: File, val size: Long, val image: Bitmap?,
) : Closeable {
    override fun close() { file.delete() }

    /** As it goes to an agent: itself, or in its place a smaller one of a picture that is too large, or the JPEG of one that no model is shown. Null where none can be made of that. */
    suspend fun forAgent(): Attachment? {
        val made = File(file.parentFile, UUID.randomUUID().toString())
        try {
            val shown = !withContext(Dispatchers.IO) { AgentPictures.unshown(file) }
            if (if (shown) AgentPictures.smaller(file, made) else AgentPictures.jpeg(file, made))
                return Attachment(if (shown) name else name.substringBeforeLast('.') + ".jpg", made, made.length(), image).also { close() }
            made.delete()
            return if (shown) this else null
        } catch (error: Throwable) {
            made.delete()
            close()
            throw error
        }
    }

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

        suspend fun read(context: Context, uri: Uri, imageOnly: Boolean, most: Long = ATTACHMENT_LIMIT): Attachment {
            val document = SelectedDocument.read(context, uri) {}
            if ((document.size ?: 0) > most) throw LinkException(Failure.Overflow)
            return snapshot(context, document.name, imageOnly) { output ->
                val source = context.contentResolver.openInputStream(uri) ?: throw LinkException(Failure.CannotRead)
                val bytes = source.use { stageAttachment(it, output, most) }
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
                    // Not every phone reads every kind: such a photo goes as a file.
                    if (imageOnly && image == null && !AgentPictures.unshown(path)) throw LinkException(Failure.CannotRead)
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
}

/** Pin the actual editor, account, connection and pending question before
 * opening a picker or a voice dialog. Changing panes can never redirect it. */
internal class DraftDestination private constructor(
    val host: Computer, val label: String, private val check: () -> Boolean, private val read: () -> String, private val write: (String) -> Unit,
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

    fun add(value: FileReference): Int? = append(value::addTo)

    fun insert(text: String): Int? = append { before ->
        before + (if (before.lastOrNull()?.isWhitespace() == false) " " else "") + text
    }

    companion object {
        /** Types the path into the terminal itself, as a file dropped on a terminal does. Where a command is being written it goes on in that,
         * and where the terminal takes nothing now it waits there: the file has been sent already. */
        fun terminal(target: Target): DraftDestination {
            val session = target.session
            return DraftDestination(target.host, session.facts.label + " · #${target.id}", { target.selected },
                { if (session.composing) session.draft else "" }, { if (session.composing) session.draft = it else session.put(it) }, PASTE_LIMIT)
        }
    }
}
