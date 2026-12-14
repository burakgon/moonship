package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer

private const val STATUS = 101
private const val HANDLE = 102
private const val DATA = 103
private const val NAME = 104
private const val ATTRS = 105
private const val EXTENDED = 200
private const val BLOCK = 32 * 1024
private const val PROGRESS = BLOCK * 8

private fun slots(completed: Long) = if (completed < PROGRESS) 8 else 32

private class Output(private val buffer: ByteArrayOutputStream = ByteArrayOutputStream()) : DataOutputStream(buffer) {
    fun field(bytes: ByteArray, count: Int = bytes.size) {
        writeInt(count)
        write(bytes, 0, count)
    }

    fun path(value: String) {
        val bytes = validated { value.encodeToByteArray(throwOnInvalidSequence = true) }
        verify(bytes.size in 1..(32 shl 10) && '\u0000' !in value)
        field(bytes)
    }

    fun data(): ByteArray = buffer.toByteArray()
}

private class Fields(bytes: ByteArray) {
    private val data = ByteBuffer.wrap(bytes)
    val finished get() = !data.hasRemaining()
    val type = data.get().toInt() and 255
    val id = number()
    fun number(): Int {
        verify(data.remaining() >= 4)
        return data.int
    }

    fun field(): ByteArray {
        val count = number()
        verify(count in 0..data.remaining())
        return ByteArray(count).also { data.get(it) }
    }

    fun text(): String {
        val bytes = field()
        verify(bytes.size <= 32 shl 10 && !bytes.contains(0))
        return validated { bytes.decodeToString(throwOnInvalidSequence = true) }
    }

    fun attributes(path: String): RemoteFile {
        val flags = number()
        verify(flags and 0x7ffffff0 == 0)
        val size = if (flags and 1 != 0) {
            verify(data.remaining() >= 8)
            data.long.also { verify(it >= 0, Failure.Overflow) }
        } else null
        val owner = if (flags and 2 != 0) number() else null
        val group = if (flags and 2 != 0) number() else null
        val mode = if (flags and 4 != 0) number() else null
        val modified = if (flags and 8 != 0) {
            number() // access time
            number().toLong() and 0xffffffffL
        } else null
        if (flags < 0) {
            val count = number()
            verify(count in 0..1024)
            repeat(count) {
                field()
                field()
            }
        }
        return RemoteFile(path, size, modified, mode, owner, group)
    }
}

/** Byte ranges already received but waiting for a preceding reply count against
 * the same window as network requests. A short reply is not evidence of EOF. */
internal class ReadWindow(private val limit: Long) {
    data class Span(val offset: Long, val count: Int)

    private val ready = mutableMapOf<Long, Pair<Span, ByteArray>>()
    private var tail: Span? = null
    private var end: Long? = null
    private var scheduled = 0L
    var received = 0L
        private set

    init {
        verify(limit in 0 until Long.MAX_VALUE, Failure.Overflow)
    }

    fun next(outstanding: Int): Span? {
        tail?.let {
            tail = null
            return it
        }
        if (end != null || scheduled > limit || outstanding + ready.size >= slots(received)) return null
        val span = Span(scheduled, minOf(BLOCK.toLong(), limit - scheduled + 1).toInt())
        scheduled += span.count
        return span
    }

    fun accept(span: Span, payload: ByteArray?, output: OutputStream) {
        val start = span.offset
        verify(start >= received && span.count in 1..BLOCK && start <= scheduled - span.count && start !in ready)
        if (payload == null) {
            verify(ready.keys.none { it >= start }, Failure.FileChanged)
            end = minOf(end ?: start, start)
            return
        }
        verify(payload.size in 1..span.count)
        verify(payload.size <= limit - start, Failure.Overflow)
        verify(start + payload.size <= (end ?: Long.MAX_VALUE), Failure.FileChanged)
        ready[start] = span to payload
        while (true) {
            val (range, bytes) = ready.remove(received) ?: break
            output.write(bytes)
            received += bytes.size
            if (range.count != bytes.size) {
                tail = Span(received, range.count - bytes.size)
                break
            }
        }
    }

    fun finish() = verify(received == end && ready.isEmpty() && tail == null, Failure.FileChanged)
}

/** One SFTP v3 session per operation. Only this worker reads or writes the channel. */
internal class Sftp(private val pipe: BytePipe, private val job: Job) {
    private val extensions = mutableMapOf<String, String>()
    private var next = 1
    @Volatile var lastRead = System.nanoTime()
        private set
    @Volatile var temporary: String? = null
        private set
    val atomic get() = extensions["posix-rename@openssh.com"] == "1"

    fun start() {
        pipe.writeMessage(byteArrayOf(1, 0, 0, 0, 3))
        val version = Fields(pipe.readMessage(64 shl 10))
        verify(version.type == 2 && version.id == 3, Failure.Incompatible)
        while (!version.finished) {
            val key = version.text()
            val value = version.field()
            verify(extensions.size < 128 && key !in extensions)
            extensions[key] = value.decodeToString()
        }
        lastRead = System.nanoTime()
    }

    private fun send(type: Int, args: Output.() -> Unit): Int {
        job.ensureActive()
        val id = next++
        val packet = Output()
        packet.writeByte(type)
        packet.writeInt(id)
        packet.args()
        pipe.writeMessage(packet.data())
        return id
    }

    private fun receive(type: Int, eof: Boolean = false): Pair<Int, Fields?> {
        val reply = Fields(pipe.readMessage())
        job.ensureActive()
        lastRead = System.nanoTime()
        if (reply.type == STATUS) {
            when (reply.number()) {
                0 -> Unit
                1 -> if (eof) return reply.id to null else throw LinkException(Failure.FileChanged)
                2 -> throw LinkException(Failure.NotFound)
                3 -> throw LinkException(Failure.Denied)
                8 -> throw LinkException(Failure.Unsupported)
                else -> throw LinkException(Failure.Remote)
            }
        }
        verify(reply.type == type)
        return reply.id to reply
    }

    private fun request(type: Int, expecting: Int = STATUS, args: Output.() -> Unit): Fields {
        val id = send(type, args)
        val (received, fields) = receive(expecting)
        verify(id == received)
        return fields ?: throw LinkException(Failure.Invalid)
    }

    fun resolve(path: String): String {
        val reply = request(16, NAME) { path(path.ifEmpty { "." }) }
        verify(reply.number() == 1)
        return reply.text().also { root ->
            verify(root.startsWith('/') && (root == "/" || root.drop(1).split('/').all { it.validSegment() }))
        }
    }

    private fun open(path: String, directory: Boolean = false, create: Boolean = false): ByteArray {
        val reply = request(if (directory) 11 else 3, HANDLE) {
            path(path)
            if (!directory) {
                writeInt(if (create) 0x2a else 1)
                writeInt(if (create) 4 else 0)
                if (create) writeInt(0x180) // 0600
            }
        }
        return reply.field().also { verify(it.size <= 256 && reply.finished) }
    }

    private fun close(handle: ByteArray) {
        request(4) { field(handle) }
    }

    fun list(path: String): Directory {
        val root = resolve(path)
        val handle = open(root, directory = true)
        val files = ArrayList<RemoteFile>()
        val seen = mutableSetOf<String>()
        var remaining = 20_000
        var budget = 8 shl 20
        while (true) {
            val id = send(12) { field(handle) }
            val (received, reply) = receive(NAME, eof = true)
            verify(id == received)
            if (reply == null) break
            val count = reply.number()
            verify(count in 1..remaining, Failure.Overflow)
            remaining -= count
            repeat(count) {
                val name = reply.text()
                reply.field() // display-only long name
                val file = reply.attributes(root.child(name))
                budget -= file.path.length
                verify(budget >= 0, Failure.Overflow)
                if (name.validSegment() && seen.add(name)) files.add(file)
            }
            verify(reply.finished)
        }
        close(handle)
        files.sortWith(compareByDescending<RemoteFile> { it.directory }.thenBy(String.CASE_INSENSITIVE_ORDER) { it.name })
        return Directory(root, files)
    }

    fun receiveFile(path: String, limit: Long, target: OutputStream, progress: (Long) -> Unit): Long {
        val window = ReadWindow(limit)
        val handle = open(path)
        val pending = mutableMapOf<Int, ReadWindow.Span>()
        var reported = 0L
        while (true) {
            while (true) {
                val range = window.next(pending.size) ?: break
                val id = send(5) {
                    field(handle)
                    writeLong(range.offset)
                    writeInt(range.count)
                }
                pending[id] = range
            }
            if (pending.isEmpty()) break
            val (id, reply) = receive(DATA, eof = true)
            val span = pending.remove(id) ?: throw LinkException(Failure.Invalid)
            val bytes = reply?.field()
            verify(reply == null || reply.finished)
            window.accept(span, bytes, target)
            if (window.received - reported >= PROGRESS) {
                reported = window.received
                progress(reported)
            }
        }
        window.finish()
        close(handle)
        if (reported == 0L || reported != window.received) progress(window.received)
        return window.received
    }

    fun attributes(path: String): RemoteFile {
        val reply = request(7, ATTRS) { path(path) }
        return reply.attributes(path).also { verify(reply.finished) }
    }

    fun folder(path: String) {
        request(14) {
            path(path)
            writeInt(4)
            writeInt(0x1c0) // 0700
        }
    }

    fun removeTemporary(path: String) {
        verify(path.substringAfterLast('/').matches(Regex("""\.moonship-[0-9a-f-]{36}\.part""")))
        request(13) { path(path) }
    }

    fun stage(
        temp: String,
        source: InputStream,
        expected: Long?,
        original: RemoteFile? = null,
        progress: (Long) -> Unit,
    ) {
        val handle = open(temp, create = true)
        temporary = temp
        if (original != null) {
            val file = attributes(temp)
            verify(file.regular && file.owner == original.owner && file.group == original.group, Failure.Denied)
        }
        val buffer = ByteArray(BLOCK)
        val pending = mutableMapOf<Int, Int>()
        var offset = 0L
        var completed = 0L
        var reported = 0L
        var done = false
        while (true) {
            while (!done && pending.size < slots(completed)) {
                job.ensureActive()
                val count = source.read(buffer)
                if (count < 0) {
                    done = true
                    break
                }
                verify(count in 1..BLOCK && offset <= Long.MAX_VALUE - count, Failure.CannotRead)
                if (expected != null) verify(count <= expected - offset, Failure.FileChanged)
                val id = send(6) {
                    field(handle)
                    writeLong(offset)
                    field(buffer, count)
                }
                pending[id] = count
                offset += count
            }
            if (pending.isEmpty()) break
            val (id, _) = receive(STATUS)
            completed += pending.remove(id) ?: throw LinkException(Failure.Invalid)
            if (completed - reported >= PROGRESS) {
                reported = completed
                progress(completed)
            }
        }
        verify(completed == offset && (expected == null || completed == expected), Failure.FileChanged)
        original?.mode?.let { mode ->
            request(10) {
                field(handle)
                writeInt(4)
                writeInt(mode and 0x1ff)
            }
        }
        if (extensions["fsync@openssh.com"] == "1") {
            request(EXTENDED) {
                path("fsync@openssh.com")
                field(handle)
            }
        }
        close(handle)
        if (reported == 0L || reported != completed) progress(completed)
    }

    fun finishUpload(path: String, replace: Boolean) {
        val temp = temporary ?: throw LinkException(Failure.Invalid)
        request(if (replace) EXTENDED else 18) {
            if (replace) path("posix-rename@openssh.com")
            path(temp)
            path(path)
        }
        temporary = null
    }
}
