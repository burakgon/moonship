package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Channel
import com.bgnresearch.moonship.bridge.GridSize
import java.io.Closeable
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.channels.Channel as Queue

/** A PTY has one reader and a single ordered stream for keys and size changes.
 * A shell never reconnects into a fresh prompt behind the user's back. */
internal class RawShell(private val channel: Channel) : Closeable {
    private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private class Write(val data: ByteArray? = null, val size: GridSize? = null)
    private val pending = AtomicInteger(0)
    private val queue = Queue<Write>(256)
    private var closed = false

    fun start(output: (ByteArray) -> Unit, finished: (Int?) -> Unit) {
        io.launch {
            try {
                for (next in queue) {
                    next.size?.let { channel.resize(it.columns, it.rows) }
                    next.data?.let {
                        channel.write(it)
                        pending.addAndGet(-it.size)
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                withContext(Dispatchers.Main.immediate) { if (!closed) finished(null) }
            }
        }
        io.launch {
            val bytes = ByteArray(64 shl 10)
            try {
                while (isActive) {
                    val size = channel.read(bytes)
                    if (size <= 0) break
                    val next = bytes.copyOf(size)
                    withContext(Dispatchers.Main.immediate) { if (!closed) output(next) }
                }
                val status = channel.exitCode()
                withContext(Dispatchers.Main.immediate) { if (!closed) finished(status) }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                withContext(Dispatchers.Main.immediate) { if (!closed) finished(null) }
            }
        }
    }

    fun send(data: ByteArray, quiet: Boolean): Boolean {
        if (closed || data.size > 1024 * 1024 || quiet && pending.get() > 96 * 1024) return false
        val total = pending.addAndGet(data.size)
        if (total <= 2 * 1024 * 1024 && queue.trySend(Write(data)).isSuccess) return true
        pending.addAndGet(-data.size)
        return false
    }

    fun resize(size: GridSize) {
        if (!closed) queue.trySend(Write(size = size))
    }

    override fun close() {
        if (closed) return
        closed = true
        io.cancel()
        queue.cancel()
        channel.close()
    }
}
