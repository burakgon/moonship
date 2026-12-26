package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import java.io.Closeable
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean

internal object Native {
    init { System.loadLibrary("moonship_link") }
    external fun reserve(): Long
    external fun release(handle: Long)
    external fun operate(handle: Long, input: ByteBuffer, size: Int, output: ByteBuffer, capacity: Int): Int
    external fun read(handle: Long, target: ByteBuffer, size: Int): Int
    external fun write(handle: Long, source: ByteBuffer, size: Int): Int
}

internal fun operation(name: String) = JSONObject().put("op", name)

/** A reserved handle can be closed while native DNS or a handshake is running. */
internal class Handle(private val released: (() -> Unit)? = null) : Closeable {
    val id = Native.reserve()
    private val finished = AtomicBoolean()
    val active get() = !finished.get()

    override fun close() {
        if (finished.compareAndSet(false, true)) {
            try { Native.release(id) } finally { released?.invoke() }
        }
    }

    fun call(message: JSONObject, capacity: Int = 32 shl 10): JSONObject = validated {
        verify(active, Failure.Offline)
        val data = message.toString().toByteArray()
        verify(data.size <= 256 shl 10, Failure.Overflow)
        val input = ByteBuffer.allocateDirect(data.size)
        input.put(data)
        data.fill(0)
        val output = ByteBuffer.allocateDirect(capacity)
        val length = Native.operate(id, input, input.capacity(), output, output.capacity())
        verify(length in 1..output.capacity())
        val bytes = ByteArray(length)
        output.get(bytes)
        val result = try {
            JSONObject(String(bytes, Charsets.UTF_8))
        } finally {
            bytes.fill(0)
            output.rewind()
            output.put(bytes)
        }
        if (result.has("error")) {
            val code = result.getString("error")
            val error = Failure.entries.firstOrNull { it.name.equals(code, ignoreCase = true) } ?: Failure.Invalid
            throw LinkException(error, (result.opt("why") as? String)?.let(Through::sentence), result.optString("fingerprint").takeIf(::validFingerprint))
        }
        result
    }

    suspend fun <T : Any> timed(millis: Long, block: () -> T): T =
        withTimeoutOrNull(millis) { onIO(block) } ?: throw LinkException(Failure.Timeout)

    suspend fun <T> onIO(block: () -> T): T = suspendCancellableCoroutine { c ->
        c.invokeOnCancellation { close() }
        Dispatchers.IO.dispatch(c.context) {
            if (c.isActive) c.resumeWith(runCatching(block))
        }
    }
}

/** Exactly one ordered reader and writer. Blocking calls belong on I/O workers. */
interface BytePipe : Closeable {
    fun read(target: ByteArray, offset: Int = 0, count: Int = target.size - offset): Int
    fun write(bytes: ByteArray, offset: Int = 0, count: Int = bytes.size - offset)
}

fun BytePipe.readExactly(count: Int): ByteArray {
    verify(count in 0..(16 shl 20), Failure.Overflow)
    val data = ByteArray(count)
    var index = 0
    while (index < count) {
        val read = read(data, index)
        verify(read > 0, Failure.Ended)
        index += read
    }
    return data
}

class Channel internal constructor(
    internal val handle: Handle,
    val alpn: String = "",
) : BytePipe {
    private var input: ByteBuffer? = null
    private var output: ByteBuffer? = null
    val active get() = handle.active
    val offersFiles get() = alpn == "moonship-terminal-lz4-2"

    private fun buffer(original: ByteBuffer?, size: Int): ByteBuffer {
        if (original == null || original.capacity() < size) {
            return ByteBuffer.allocateDirect(size.coerceAtLeast(4096))
        }
        original.clear()
        return original
    }

    override fun read(target: ByteArray, offset: Int, count: Int): Int {
        require(offset >= 0 && count >= 0 && count <= target.size - offset)
        if (count == 0) return 0
        val requested = minOf(count, 256 shl 10)
        val direct = buffer(input, requested)
        input = direct
        val size = Native.read(handle.id, direct, requested)
        if (size < 0) throw LinkException(Failure.Offline)
        direct.get(target, offset, size)
        return size
    }

    override fun write(bytes: ByteArray, offset: Int, count: Int) {
        require(offset >= 0 && count >= 0 && count <= bytes.size - offset)
        var done = 0
        while (done < count) {
            val n = minOf(count - done, 256 shl 10)
            val direct = buffer(output, n)
            output = direct
            direct.put(bytes, offset + done, n)
            if (Native.write(handle.id, direct, n) != 0) throw LinkException(Failure.Offline)
            done += n
        }
    }

    fun finishWriting() { handle.call(operation("eof")) }
    fun exitCode() = ended().status
    /** How the command ended, and the last it said for a person where that was asked for ([SSH.exec]). */
    internal fun ended(): End = handle.call(operation("wait")).let { End(it.optInt("status", 0), it.optString("why")) }
    internal class End(val status: Int, val why: String)
    fun resize(columns: Int, rows: Int) {
        handle.call(operation("resize").put("columns", columns).put("rows", rows))
    }

    suspend fun <T : Any> exchange(millis: Long, body: Channel.() -> T): T = handle.timed(millis) { body() }
    override fun close() = handle.close()
}

internal suspend inline fun <T : Any> openHandle(
    message: JSONObject,
    timeoutMillis: Long,
    noinline released: (() -> Unit)? = null,
    make: (Handle, JSONObject) -> T,
): T {
    val handle = Handle(released)
    return try {
        // By the app's own way into a network the first word goes over a relay.
        val own = message.optLong("parent") == 0L && message.isNull("proxy") && Tailnet.arrives(message.optString("host", message.optJSONObject("invitation")?.optString("host").orEmpty()))
        val millis = if (own) maxOf(timeoutMillis, 5_000) else timeoutMillis
        message.put("timeout", millis)
        val reply = handle.timed(millis + 200) { handle.call(message) }
        make(handle, reply)
    } catch (error: Throwable) {
        handle.close()
        throw error
    }
}
