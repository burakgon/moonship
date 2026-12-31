package com.bgnresearch.moonship.bridge

import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.thread
import kotlin.concurrent.withLock
import kotlin.math.round
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

/** How the devices of a computer are reached: by a stream of their own on the way that leads to the computer now, so that their pictures never hold up a Terminal. */
class DeviceWay(internal val open: suspend () -> BytePipe) {
    companion object {
        /** By the road, or over Moonship Direct. */
        fun direct(direct: Direct) = DeviceWay {
            try { direct.open(Capability.Devices, timeoutMillis = 4_000) } catch (error: LinkException) {
                // So a Moonship says that it does not know what is asked for.
                throw if (error.failure == Failure.Denied || error.failure == Failure.Ended) LinkException(Failure.Refused) else error
            }
        }
        fun ssh(ssh: SSH) = DeviceWay { Passage(ssh.exec(Desktop.DEVICES, told = true), asked = true) }
        /** The computer in between hands the bytes on as they are. */
        fun through(way: Through) = DeviceWay { way.devices() }
    }
}

/** Takes what comes over the line apart: after the words it begins with, each time a length of four bytes, one byte for what it is, and that. */
internal class DeviceReader {
    private var held = ByteArray(0)
    var begun = false
        private set

    fun take(bytes: ByteArray, count: Int = bytes.size): List<DeviceLine.Said> {
        held = held.copyOf(held.size + count).also { bytes.copyInto(it, it.size - count, 0, count) }
        var at = 0
        if (!begun) {
            val words = indexOf(BEGINS)
            if (words < 0) {
                verify(held.size < 64 shl 10)
                return emptyList()
            }
            at = words + BEGINS.size
            begun = true
        }
        val said = mutableListOf<DeviceLine.Said>()
        val all = ByteBuffer.wrap(held)
        while (held.size - at >= 5) {
            val size = all.getInt(at)
            verify(size in 0..LONGEST, Failure.Overflow)
            if (held.size - at < 5 + size) break
            val from = at + 5
            when (held[at + 4].toInt()) {
                1 -> said += DeviceLine.Said.Told(validated { JSONObject(held.decodeToString(from, from + size, throwOnInvalidSequence = true)) })
                // The number of the watch, and the length of the picture, which this has already.
                2 -> if (size > 8) said += DeviceLine.Said.Picture(all.getInt(from), held.copyOfRange(from + 8, from + size))
                // What a later Moonship says besides is passed over.
                else -> Unit
            }
            at = from + size
        }
        if (at > 0) held = held.copyOfRange(at, held.size)
        return said
    }

    private fun indexOf(words: ByteArray) = (0..held.size - words.size).firstOrNull { at -> words.indices.all { held[at + it] == words[it] } } ?: -1

    companion object {
        /** What stands before all else: an account's shell may say something of its own first (`crates/moonship/src/devices/mod.rs`). */
        val BEGINS = "MOONDV01".toByteArray()
        /** The most that one of them holds: a picture of a device, whole, as text. */
        private const val LONGEST = 24 shl 20

        fun frame(told: JSONObject): ByteArray {
            val body = told.toString().toByteArray()
            return ByteBuffer.allocate(5 + body.size).putInt(body.size).put(1).put(body).array()
        }
    }
}

/** The pictures of one watch, in their order. They say themselves how large they are, which changes as the device is turned: with each beginning comes all that a
 * decoder needs. */
class DevicePictures {
    private var format: AvcFormat? = null
    private var next = 0L

    /** The picture in [packet]. It throws where one is missing before it: then the computer is asked for a [whole][DeviceLine.whole] one. */
    fun take(packet: ByteArray): VideoFrame {
        val frame = VideoFrame.decode(null, packet, null, format)
        // A device that was off begins to count anew.
        verify(frame.sync || format != null && frame.number == next)
        format = frame.format
        next = frame.number + 1
        return frame
    }
}

/** The line to the simulators and emulators of a computer. Whatever is said is said in order, by any thread and without waiting; what comes is read by one. */
class DeviceLine private constructor(private val pipe: BytePipe, private val reader: DeviceReader, private var early: List<Said>) : Closeable {
    sealed interface Said {
        data class Told(val told: JSONObject) : Said
        /** The next picture of one watch, as [DevicePictures] takes it. */
        class Picture(val watch: Int, val packet: ByteArray) : Said
        /** How long the way there and back took just now, in milliseconds. */
        data class Trip(val millis: Double) : Said
    }

    private val lock = ReentrantLock()
    private val more = lock.newCondition()
    private val waiting = ByteArrayOutputStream()
    private val ended = AtomicBoolean()
    private val work = ByteArray(256 shl 10)
    @Volatile private var heard = System.nanoTime()
    /** When the line was asked how far it is, as long as it has not answered. */
    @Volatile private var asked = 0L
    val active get() = !ended.get()

    /** What came next: one or several at once, and none once it has ended. It blocks, on a thread for that. */
    fun next(): List<Said> {
        early.takeIf(List<Said>::isNotEmpty)?.let { first ->
            early = emptyList()
            return first.map(::measured)
        }
        while (active) {
            val count = try { pipe.read(work) } catch (error: LinkException) { if (active) throw error else 0 }
            if (count <= 0) break
            heard = System.nanoTime()
            reader.take(work, count).takeIf(List<Said>::isNotEmpty)?.let { return it.map(::measured) }
        }
        return emptyList()
    }

    /** The answer to what the line itself asked is how far it is. */
    private fun measured(said: Said): Said {
        if (said !is Said.Told || said.told.opt("answer") != 0) return said
        val since = asked
        asked = 0
        return Said.Trip(if (since == 0L) 0.0 else (System.nanoTime() - since) / 1e6)
    }

    fun say(what: String, told: JSONObject = JSONObject()) {
        val frame = DeviceReader.frame(told.put("do", what))
        lock.withLock {
            if (!active) return
            waiting.write(frame)
            more.signalAll()
        }
    }

    /** [at]: by a clock of this phone, in milliseconds. A line may bring several at once, and a flick is as quick as its times say. */
    fun touch(device: String, fingers: List<DeviceTouch>, at: Double) =
        say("touch", JSONObject().put("device", device).put("at", JSONArray(fingers.map(DeviceTouch::told))).put("when", round(at * 10) / 10))

    /** A picture of this watch was shown: the next ones may come. */
    fun saw(watch: Int, number: Long) = say("ack", JSONObject().put("watch", watch).put("number", number))

    /** A picture of this watch was lost: the next one is to need none before it. */
    fun whole(watch: Int) = say("whole", JSONObject().put("watch", watch))

    /** Says what waits, all of it at once. A line that broke says nothing of that by itself for a long while: every two seconds it is asked how far it is. */
    private fun says() {
        var beat = 0L
        try {
            while (active) {
                val frames = lock.withLock {
                    val now = System.nanoTime()
                    if (asked != 0L && now - maxOf(asked, heard) > PATIENCE) return
                    if (asked == 0L && (beat == 0L || now - beat >= BEAT)) {
                        beat = now
                        asked = now
                        waiting.write(DeviceReader.frame(JSONObject().put("do", "beat").put("ask", 0)))
                    }
                    if (waiting.size() == 0) more.awaitNanos(maxOf(20_000_000, BEAT - (now - beat)))
                    waiting.toByteArray().also { waiting.reset() }
                }
                if (frames.isNotEmpty()) pipe.write(frames)
            }
        } catch (_: LinkException) {
            // Whoever reads hears of it.
        } finally {
            close()
        }
    }

    override fun close() {
        if (!ended.compareAndSet(false, true)) return
        lock.withLock { more.signalAll() }
        pipe.close()
    }

    companion object {
        /** How long a computer has to say something: it answers at once. */
        private const val PATIENCE = 5_000_000_000L
        private const val BEAT = 2_000_000_000L

        /** Comes to the devices. Where they are not to be had it throws: [Failure.Refused] with what was said of it in [LinkException.detail], which is nothing where the
         * Moonship there does not know what was asked for. */
        suspend fun open(way: DeviceWay, millis: Long = 15_000): DeviceLine {
            val pipe = way.open()
            try {
                return begin(pipe, millis)
            } catch (error: Throwable) {
                pipe.close()
                throw error
            }
        }

        internal suspend fun begin(pipe: BytePipe, millis: Long): DeviceLine = withTimeoutOrNull(millis) {
            suspendCancellableCoroutine { waits ->
                waits.invokeOnCancellation { pipe.close() }
                Dispatchers.IO.dispatch(waits.context) { if (waits.isActive) waits.resumeWith(runCatching { stands(pipe) }) }
            }
        } ?: throw LinkException(Failure.Timeout)

        private fun stands(pipe: BytePipe): DeviceLine {
            val reader = DeviceReader()
            val work = ByteArray(16 shl 10)
            var first = emptyList<Said>()
            while (!reader.begun) {
                val count = pipe.read(work)
                verify(count > 0, Failure.Refused)
                first = reader.take(work, count)
            }
            return DeviceLine(pipe, reader, first).also { line -> thread(name = "devices-says", isDaemon = true) { line.says() } }
        }
    }
}
