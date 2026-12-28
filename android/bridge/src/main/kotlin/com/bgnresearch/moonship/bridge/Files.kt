package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID

data class RemoteFile(
    val path: String, val size: Long?, val modified: Long?, val mode: Int?,
    internal val owner: Int?, internal val group: Int?,
) {
    val name get() = path.substringAfterLast('/')
    val parent get() = path.parent()
    val directory get() = (mode ?: 0) and 0xf000 == 0x4000
    val regular get() = (mode ?: 0) and 0xf000 == 0x8000
    val link get() = (mode ?: 0) and 0xf000 == 0xa000

    companion object {
        /** One that is known by its [path] alone. */
        fun folder(path: String) = RemoteFile(path, null, null, 0x4000, null, null)
    }
}

data class Directory(val path: String, val files: List<RemoteFile>) {
    val parent get() = path.parent()
}

class RemoteRevision internal constructor(
    val file: RemoteFile, internal val data: ByteArray, internal val account: String,
) {
    fun bytes(): ByteArray = data.copyOf()
    val digest: String by lazy {
        val attrs = listOf(file.size, file.modified, file.mode, file.owner, file.group, data.sha256().base64())
        attrs.joinToString("|").encodeToByteArray().sha256().base64()
    }
    companion object { const val LIMIT = 512 * 1024 }
}

internal fun String.validSegment() = isNotEmpty() && this != "." && this != ".." && '/' !in this && '\u0000' !in this
internal fun String.child(name: String) = if (this == "/") "/$name" else "$this/$name"
private fun String.parent() = substringBeforeLast('/', "").ifEmpty { "/" }
private fun String.temporary() = child(".moonship-${UUID.randomUUID()}.part")

object Shell {
    fun quote(value: String): String = "'" + value.replace("'", "'\\''") + "'"
    fun safe(value: String) = value.none {
        it.isISOControl() || it in '\u2028'..'\u202e' || it in '\u2066'..'\u2069' ||
            it == '\u061c' || it == '\u200e' || it == '\u200f'
    }

    fun pathForPaste(path: String): String {
        verify(path.isNotEmpty() && safe(path))
        return quote(path)
    }

    fun validName(name: String) = name.validSegment() && name.isNotBlank() && safe(name) &&
        name.toByteArray().size < 240 && name.toByteArray().decodeToString() == name
}

/** The opener captures the verified connection and must reject a reconnect or
 * account change. Each file operation uses an independent stream, including cleanup. */
class RemoteFiles(val account: String, private val open: suspend () -> BytePipe) {
    private suspend fun <T> execute(clean: Boolean = true, operation: Sftp.() -> T): T {
        val pipe = open()
        val session = Sftp(pipe, currentCoroutineContext().job)
        try {
            return supervisorScope {
                var expired = false
                val timeout = launch {
                    while (isActive) {
                        delay(1_000)
                        if (System.nanoTime() - session.lastRead > 20_000_000_000L) {
                            expired = true
                            pipe.close()
                            break
                        }
                    }
                }
                val worker = async(Dispatchers.IO) {
                    session.start()
                    session.operation()
                }
                try {
                    worker.await()
                } catch (error: Exception) {
                    if (expired) throw LinkException(Failure.Timeout)
                    throw error
                } finally {
                    timeout.cancel()
                    pipe.close()
                }
            }
        } finally {
            pipe.close()
            val temp = session.temporary
            if (temp != null && clean) withContext(NonCancellable) {
                try {
                    withTimeoutOrNull(4_000) { execute(clean = false) { removeTemporary(temp) } }
                } catch (_: Exception) {
                    // Never retry writes or remove anything except our private staging name.
                }
            }
        }
    }

    suspend fun list(path: String = "."): Directory = execute { list(path) }

    /** What is at [path]: a file or a folder, whatever links lead to it. */
    suspend fun entry(path: String): RemoteFile = execute { attributes(resolve(path)) }

    suspend fun makeFolder(folder: String, name: String): String = execute {
        verify(Shell.validName(name))
        val path = resolve(folder).child(name)
        folder(path)
        path
    }

    suspend fun preview(
        source: RemoteFile, limit: Int = 32 shl 20, progress: (Long) -> Unit = {},
    ): ByteArray = execute {
        verify(limit in 0..(32 shl 20), Failure.Overflow)
        verify(source.regular, Failure.CannotRead)
        verify((source.size ?: 0) <= limit, Failure.Overflow)
        val output = ByteArrayOutputStream()
        checkedRead(source, limit.toLong(), output, progress)
        output.toByteArray()
    }

    /** The caller owns the stream. Publish the destination only after successful return. */
    suspend fun download(source: RemoteFile, output: OutputStream, progress: (Long) -> Unit = {}) {
        execute {
            verify(source.regular && source.size != null, Failure.CannotRead)
            checkedRead(source, source.size ?: throw LinkException(Failure.CannotRead), output, progress)
        }
    }

    private fun Sftp.checkedRead(
        source: RemoteFile, limit: Long, target: OutputStream, progress: (Long) -> Unit,
    ) {
        verify(attributes(source.path) == source, Failure.FileChanged)
        val count = receiveFile(source.path, limit, target, progress)
        verify((source.size == null || count == source.size) && attributes(source.path) == source, Failure.FileChanged)
    }

    suspend fun revision(path: String): RemoteRevision = execute { current(path) }

    private fun Sftp.current(path: String): RemoteRevision {
        verify(path.startsWith('/') && resolve(path) == path, Failure.CannotRead)
        val file = attributes(path)
        verify(file.regular, Failure.CannotRead)
        verify((file.size ?: Long.MAX_VALUE) <= RemoteRevision.LIMIT, Failure.Overflow)
        val bytes = ByteArrayOutputStream()
        checkedRead(file, RemoteRevision.LIMIT.toLong(), bytes) {}
        return RemoteRevision(file, bytes.toByteArray(), account)
    }

    /** Only an explicit edit may replace anything. Re-read bytes and metadata
     * immediately before atomic rename. SFTP cannot CAS an intervening write. */
    suspend fun replace(original: RemoteRevision, content: ByteArray) {
        verify(original.account == account, Failure.Identity)
        verify(content.size <= RemoteRevision.LIMIT, Failure.Overflow)
        val file = original.file
        val mode = file.mode ?: throw LinkException(Failure.Denied)
        verify(mode and 0xe00 == 0 && mode and 0x80 != 0 && file.owner != null && file.group != null, Failure.Denied)
        val bytes = content.copyOf()
        execute {
            verify(atomic, Failure.Unsupported)
            verify(resolve(file.parent) == file.parent, Failure.FileChanged)
            stage(file.parent.temporary(), bytes.inputStream(), bytes.size.toLong(), file) {}
            verify(attributes(file.path) == file, Failure.FileChanged)
            val refreshed = current(file.path)
            verify(refreshed.file == file && refreshed.data.contentEquals(original.data), Failure.FileChanged)
            finishUpload(file.path, replace = true)
        }
    }

    suspend fun upload(
        source: InputStream, size: Long?, name: String, folder: String? = null, progress: (Long) -> Unit = {},
    ): String = execute {
        verify(Shell.validName(name) && (size == null || size >= 0))
        val root = if (folder == null) privateFolder() else resolve(folder)
        val path = root.child(if (folder == null) UUID.randomUUID().toString().take(8) + "-" + name else name)
        stage(root.temporary(), source, size, progress = progress)
        try {
            finishUpload(path, replace = false)
        } catch (error: LinkException) {
            if (error.failure == Failure.Remote && runCatching { attributes(path) }.isSuccess) {
                throw LinkException(Failure.Conflict)
            }
            throw error
        }
        path
    }

    suspend fun upload(bytes: ByteArray, name: String, folder: String? = null) =
        upload(bytes.inputStream(), bytes.size.toLong(), name, folder)

    private fun Sftp.privateFolder(): String {
        val path = resolve(".").child(".moonship-uploads")
        try {
            folder(path)
        } catch (error: LinkException) {
            if (error.failure != Failure.Remote) throw error
        }
        verify(resolve(path) == path, Failure.Denied)
        val info = attributes(path)
        verify(info.directory && info.mode != null && info.mode and 0x3f == 0, Failure.Denied)
        return path
    }
}
