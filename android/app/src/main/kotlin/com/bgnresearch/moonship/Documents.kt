package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.storage.StorageManager
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.Shell
import java.io.Closeable
import java.io.File
import java.io.FileNotFoundException
import java.io.InputStream
import java.nio.charset.CharacterCodingException
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

/** What is shared is read and no more. Only the phone's camera writes, and only the picture it was asked for, which has a folder of its own. */
class ShareProvider : FileProvider() {
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r" && uri.pathSegments.firstOrNull() != "photo") throw FileNotFoundException()
        return super.openFile(uri, mode) ?: throw FileNotFoundException()
    }
}

internal class SelectedDocument private constructor(
    val uri: Uri, val name: String, val size: Long?, private val release: () -> Unit,
) : Closeable {
    override fun close() = release()

    suspend fun stream(context: Context, task: suspend (InputStream) -> Unit) = withContext(Dispatchers.IO) {
        context.contentResolver.openInputStream(uri).use {
            if (it == null) throw LinkException(Failure.CannotRead)
            withContext(Dispatchers.Main.immediate) { task(it) }
        }
    }

    companion object {
        suspend fun read(context: Context, uri: Uri, release: () -> Unit): SelectedDocument = withContext(Dispatchers.IO) {
            if (uri.scheme != ContentResolver.SCHEME_CONTENT || uri.authority.isNullOrBlank()) {
                throw LinkException(Failure.CannotRead)
            }
            var display: String? = null
            var size: Long? = null
            val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
            context.contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val label = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val bytes = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (label >= 0 && !cursor.isNull(label)) display = cursor.getString(label)
                    if (bytes >= 0 && !cursor.isNull(bytes)) size = cursor.getLong(bytes).takeIf { it >= 0 }
                }
            }
            val type = context.contentResolver.getType(uri)
            val suffix = MimeTypeMap.getSingleton().getExtensionFromMimeType(type) ?: "bin"
            SelectedDocument(uri, display?.takeIf(Shell::validName) ?: "Upload.$suffix", size, release)
        }
    }
}

/** Keep incomplete files inside the private cache. A content URI is granted
 * only for a finished export, on an explicit Share, Open or Copy gesture. */
internal class SharedDocument private constructor(val file: File, val mime: String) : Closeable {
    private var granted = false
    val size get() = file.length()
    val name get() = file.name

    /** Where another app finds it, once it is given to one. */
    fun shared(context: Context): Uri = FileProvider.getUriForFile(context, context.packageName + ".exports", file).also { granted = true }

    fun present(context: Context, share: Boolean, text: String? = null) {
        val uri = FileProvider.getUriForFile(context, context.packageName + ".exports", file)
        val intent = if (share) Intent(Intent.ACTION_SEND).apply {
            type = mime
            putExtra(Intent.EXTRA_STREAM, uri)
            if (!text.isNullOrBlank()) putExtra(Intent.EXTRA_TEXT, text)
        } else Intent(Intent.ACTION_VIEW).apply { setDataAndType(uri, mime) }
        intent.clipData = ClipData.newRawUri(name, uri)
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        context.startActivity(Intent.createChooser(intent, null))
        granted = true
    }

    /** On the clipboard as the file it is: only an app that pastes it may read it. Android 13 and later show what was copied by themselves. */
    fun copy(context: Context) {
        val uri = FileProvider.getUriForFile(context, context.packageName + ".exports", file)
        context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newUri(context.contentResolver, name, uri))
        granted = true
    }

    suspend fun export(context: Context, uri: Uri) = withContext(Dispatchers.IO) {
        if (uri.scheme != "content" || uri.authority == context.packageName + ".exports") {
            throw LinkException(Failure.CannotWrite)
        }
        val output = context.contentResolver.openOutputStream(uri, "wt") ?: throw LinkException(Failure.CannotWrite)
        output.use { out ->
            file.inputStream().use { input ->
                val bytes = ByteArray(64 shl 10)
                while (true) {
                    currentCoroutineContext().ensureActive()
                    val count = input.read(bytes)
                    if (count < 0) break
                    out.write(bytes, 0, count)
                }
            }
        }
    }

    override fun close() {
        if (!granted) {
            file.delete()
            file.parentFile?.delete()
        }
    }

    companion object {
        private fun storage(context: Context) = File(context.cacheDir, "exports")
        private fun photos(context: Context) = File(context.cacheDir, "photos")
        fun prune(context: Context) {
            val expired = System.currentTimeMillis() - 60 * 60 * 1000
            for (folder in listOf(storage(context), photos(context))) folder.listFiles()?.forEach { dir ->
                if (dir.lastModified() < expired) dir.deleteRecursively()
            }
        }

        /** Where the phone's camera puts the picture it is asked for. */
        fun photo(context: Context): File = File(photos(context).apply { mkdirs() }, "Photo-${System.currentTimeMillis()}.jpg")

        fun create(context: Context, name: String): SharedDocument {
            val directory = File(storage(context), UUID.randomUUID().toString())
            if (!directory.mkdirs()) throw LinkException(Failure.CannotWrite)
            val file = File(directory, name.takeIf(Shell::validName) ?: "Moonship.bin")
            val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())
            return SharedDocument(file, type ?: "application/octet-stream")
        }

        suspend fun download(
            context: Context, files: RemoteFiles, entry: RemoteFile, progress: (Long) -> Unit,
        ): SharedDocument {
            val target = create(context, entry.name)
            try {
                val size = entry.size ?: throw LinkException(Failure.CannotRead)
                val available = withContext(Dispatchers.IO) {
                    val storage = context.getSystemService(StorageManager::class.java)
                    storage?.getAllocatableBytes(storage.getUuidForPath(context.cacheDir)) ?: 0L
                }
                if (size > available - (8 shl 20)) throw LinkException(Failure.CannotWrite)
                target.file.outputStream().use { files.download(entry, it, progress) }
                return target
            } catch (error: Throwable) {
                target.close()
                throw error
            }
        }
    }
}

internal class FilePreview(
    val entry: RemoteFile, val document: SharedDocument, val image: Bitmap?, val lines: List<String>?,
) : Closeable {
    override fun close() = document.close()

    companion object {
        suspend fun read(entry: RemoteFile, document: SharedDocument): FilePreview = withContext(Dispatchers.IO) {
            val file = document.file
            if (file.length() <= 32 shl 20) {
                val bitmap = try { decode(file) } catch (_: Exception) { null } catch (_: OutOfMemoryError) { null }
                if (bitmap != null) return@withContext FilePreview(entry, document, bitmap, null)
                if (file.length() <= 2 shl 20) {
                    val text = try {
                        file.readBytes().decodeToString(throwOnInvalidSequence = true).removePrefix("\ufeff")
                    } catch (_: CharacterCodingException) { null }
                    if (text != null && '\u0000' !in text) {
                        val lines = text.lineSequence().flatMap { line ->
                            if (line.length < 8192) sequenceOf(line) else line.asSequence().chunked(8192) { it.joinToString("") }
                        }.take(50_001).toList()
                        if (lines.size <= 50_000) return@withContext FilePreview(entry, document, null, lines)
                    }
                }
            }
            FilePreview(entry, document, null, null)
        }

        @Suppress("DEPRECATION")
        internal fun decode(file: File): Bitmap? {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.path, bounds)
            val longest = maxOf(bounds.outWidth, bounds.outHeight)
            if (bounds.outWidth < 1 || bounds.outHeight < 1 || longest > 65_536) return null
            var sample = 1
            while (longest / sample > 2048) sample *= 2
            return if (Build.VERSION.SDK_INT >= 28) {
                ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, _, _ ->
                    decoder.setTargetSampleSize(sample)
                    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                }
            } else BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })
        }
    }
}
