package com.bgnresearch.moonship.bridge

import java.io.Closeable
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel as Queue
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

enum class ControlKind(internal val value: String) {
    Click("click"), DoubleClick("doubleClick"), AlternateClick("alternateClick"), Move("move"),
    Scroll("scroll"), Drag("drag"), Type("type"), Key("key"),
}

enum class ControlKey(internal val value: String) {
    Enter("enter"), Escape("escape"), Delete("delete"), Tab("tab"), Up("up"), Down("down"),
    Left("left"), Right("right"), Space("space"), Copy("copy"), Paste("paste"),
    Undo("undo"), SelectAll("selectAll"),
}

/** A drag is one completed gesture. Remote buttons are never held while
 * a local finger is down and can never be stranded by a route change. */
class ControlPacket(
    val kind: ControlKind, val x: Double = 0.5, val y: Double = 0.5,
    val dx: Double = 0.0, val dy: Double = 0.0,
    private val text: String = "", private val key: ControlKey? = null,
) {
    val valid: Boolean
        get() {
            if (x !in 0.0..1.0 || y !in 0.0..1.0 || !dx.isFinite() || !dy.isFinite()) return false
            if (kind != ControlKind.Type && text.isNotEmpty()) return false
            if ((kind == ControlKind.Key) != (key != null)) return false
            return when (kind) {
                ControlKind.Drag -> dx in 0.0..1.0 && dy in 0.0..1.0
                ControlKind.Scroll -> dx in -1200.0..1200.0 && dy in -1200.0..1200.0
                ControlKind.Type -> text.isNotEmpty() && text.length <= 512 && '\u0000' !in text &&
                    runCatching { text.encodeToByteArray(throwOnInvalidSequence = true) }.isSuccess
                else -> true
            }
        }

    internal fun encode(): ByteArray {
        verify(valid)
        val message = JSONObject().put("kind", kind.value).put("x", x).put("y", y)
            .put("dx", dx).put("dy", dy).put("text", text)
        if (key != null) message.put("key", key.value)
        return framedJson(message.toString(), 4096)
    }
}

/** Retain only send times for admitted packets and one optional pointer
 * sample. A key, click or completed drag always supersedes sampled motion. */
internal class ControlWindow {
    private val pending = ArrayDeque<Long>()
    private var latest: ControlPacket? = null
    private var lastSample = 0L
    val awaiting get() = pending.isNotEmpty()

    fun remaining(now: Long) = pending.firstOrNull()?.let { 2_000L - (now - it) }

    fun admit(packet: ControlPacket, now: Long): ControlPacket? {
        verify(packet.valid)
        if (pending.size >= 8 && (packet.kind == ControlKind.Move || packet.kind == ControlKind.Scroll)) {
            val old = latest
            latest = if (packet.kind == ControlKind.Scroll && old?.kind == ControlKind.Scroll &&
                now - lastSample < 90 && old.x == packet.x && old.y == packet.y
            ) ControlPacket(ControlKind.Scroll, packet.x, packet.y,
                (old.dx + packet.dx).coerceIn(-1200.0, 1200.0), (old.dy + packet.dy).coerceIn(-1200.0, 1200.0))
            else packet
            lastSample = now
            return null
        }
        latest = null
        verify(pending.size < 32, Failure.Overflow)
        pending.addLast(now)
        return packet
    }

    fun acknowledge(now: Long): Long {
        val sent = pending.firstOrNull() ?: throw LinkException(Failure.Invalid)
        verify(now - sent < 2_000L, Failure.Timeout)
        pending.removeFirst()
        return (now - sent).coerceAtLeast(0)
    }

    fun release(now: Long): ControlPacket? {
        if (pending.size >= 8) return null
        val sample = latest ?: return null
        latest = null
        return sample.takeIf { now - lastSample < 115 }
    }

    fun clear() {
        pending.clear()
        latest = null
    }
}

/** One input channel for one authenticated capture. All state belongs to
 * the UI dispatcher. Read and write have independent blocking I/O workers. */
class LiveInput internal constructor(
    private val pipe: BytePipe,
    private val allowed: () -> Boolean,
    private val dispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
    private val clock: () -> Long = { System.nanoTime() / 1_000_000 },
) : Closeable {
    private val scope = CoroutineScope(SupervisorJob() + dispatcher)
    private val outgoing = Queue<ByteArray>(32, onUndeliveredElement = { it.fill(0) })
    private val window = ControlWindow()
    private var deadline: Job? = null
    private var started = false
    private var lastSample: Long? = null
    private var closed = false
    val active get() = started && !closed && allowed()
    val awaiting get() = window.awaiting
    var onStopped: (unconfirmed: Boolean) -> Unit = {}
    var onLatency: (Long) -> Unit = {}

    fun start() {
        check(!started && !closed)
        started = true
        scope.launch(Dispatchers.IO) {
            try {
                for (packet in outgoing) {
                    try {
                        verify(allowed(), Failure.Ended)
                        pipe.write(packet)
                    } finally { packet.fill(0) }
                }
            } catch (_: Exception) {
                if (isActive) withContext(dispatcher) { interrupt() }
            }
        }
        scope.launch(Dispatchers.IO) {
            val answer = ByteArray(1)
            try {
                while (isActive) {
                    verify(pipe.read(answer) == 1 && answer[0] == 1.toByte(), Failure.Denied)
                    withContext(dispatcher) {
                        if (closed) return@withContext
                        val now = clock()
                        val latency = window.acknowledge(now)
                        window.release(now)?.let(::send)
                        if (!closed && !awaiting) {
                            deadline?.cancel()
                            deadline = null
                            if (lastSample?.let { now - it >= 200 } != false) {
                                lastSample = now
                                onLatency(latency)
                            }
                        }
                    }
                }
            } catch (_: Exception) {
                if (isActive) withContext(dispatcher) { interrupt() }
            }
        }
    }

    fun send(packet: ControlPacket): Boolean {
        if (!active || !packet.valid) return false
        try {
            val accepted = window.admit(packet, clock()) ?: return true
            val data = accepted.encode()
            if (!outgoing.trySend(data).isSuccess) {
                data.fill(0)
                interrupt()
                return false
            }
            if (deadline == null) deadline = scope.launch {
                while (isActive) {
                    val remaining = window.remaining(clock()) ?: return@launch
                    if (remaining <= 0) {
                        interrupt()
                        return@launch
                    }
                    delay(remaining)
                }
            }
            return true
        } catch (_: LinkException) {
            interrupt()
            return false
        }
    }

    private fun interrupt() {
        if (closed) return
        val uncertain = awaiting
        close()
        onStopped(uncertain)
    }

    override fun close() {
        if (closed) return
        closed = true
        deadline?.cancel()
        scope.cancel()
        outgoing.cancel()
        pipe.close()
        window.clear()
    }
}
