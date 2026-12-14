package com.bgnresearch.moonship.bridge

import java.io.Closeable
import java.nio.ByteBuffer
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONObject

enum class ScreenKind(internal val value: String) {
    Display("display"), Window("window"), Browser("browser"), Simulator("simulator")
}

enum class SharingState(internal val value: String) {
    Off("off"), Permission("permission"), Available("available")
}

enum class VideoQuality(internal val value: String) {
    Adaptive("adaptive"), Sharp("sharp"), LowData("lowData")
}

private fun JSONObject.boolean(name: String) = get(name) as? Boolean ?: throw LinkException(Failure.Invalid)

private fun JSONObject.bounded(name: String, range: IntRange): Int {
    val value = number(name)
    verify(value >= range.first && value <= range.last)
    return value.toInt()
}

private fun JSONObject.label(name: String, limit: Int): String {
    val raw = text(name)
    verify(raw.encodeToByteArray(throwOnInvalidSequence = true).size <= limit)
    // Titles belong to other applications. Keep them on one visual line.
    return buildString(raw.length) {
        for (c in raw) append(if (c.isISOControl() || c.code in 0x2028..0x202e ||
            c.code in 0x2066..0x2069 || c.code in 0x200e..0x200f || c.code == 0x061c) ' ' else c)
    }.trim()
}

internal fun framedJson(message: String, maximum: Int): ByteArray = validated {
    val utf8 = message.encodeToByteArray(throwOnInvalidSequence = true)
    verify(utf8.size in 1..maximum, Failure.Overflow)
    ByteBuffer.allocate(utf8.size + 4).putInt(utf8.size).put(utf8).array()
}

class SharedScreen internal constructor(
    val id: String,
    val kind: ScreenKind,
    val name: String,
    val title: String,
    val width: Int,
    val height: Int,
)

class ScreenCatalog private constructor(
    val state: SharingState,
    val allowsInput: Boolean,
    val sources: List<SharedScreen>,
) {
    companion object {
        internal fun decode(data: ByteArray): ScreenCatalog = validated {
            verify(data.size in 1..MIB, Failure.Overflow)
            val item = JSONObject(data.decodeToString(throwOnInvalidSequence = true))
            val state = SharingState.entries.firstOrNull { it.value == item.text("state") }
                ?: throw LinkException(Failure.Invalid)
            val values = item.getJSONArray("sources")
            verify(values.length() <= 512, Failure.Overflow)
            val ids = mutableSetOf<String>()
            val screens = List(values.length()) { index ->
                val json = values.getJSONObject(index)
                val id = json.text("id")
                verify(id.safeLabel(128) && ids.add(id))
                val name = json.label("name", 1024)
                verify(name.isNotBlank())
                val kind = ScreenKind.entries.firstOrNull { it.value == json.text("kind") }
                    ?: throw LinkException(Failure.Invalid)
                SharedScreen(id, kind, name, json.label("title", 4096),
                    json.bounded("width", 1..32768), json.bounded("height", 1..32768))
            }
            val available = state == SharingState.Available
            ScreenCatalog(state, item.boolean("allowsInput") && available, if (available) screens else emptyList())
        }
    }
}

suspend fun Direct.screenCatalog(): ScreenCatalog = open(Capability.Displays).use { pipe ->
    pipe.exchange(6_000) { ScreenCatalog.decode(readMessage()) }
}

/** The viewer identifies this user's viewing session across transports.
 * It never authorizes input. Each capture grants a distinct identifier. */
class VideoRequest(val source: SharedScreen, val quality: VideoQuality, val viewer: UUID) {
    internal fun encode() = framedJson(
        JSONObject().put("source", source.id).put("quality", quality.value).put("viewer", viewer.toString())
            .put("idleSignals", true).toString(), 1024,
    )
}

class VideoHeader private constructor(
    internal val id: UUID,
    val width: Int,
    val height: Int,
    val rate: Int,
    val allowsInput: Boolean,
    val idleSignals: Boolean,
) {
    internal fun inputOpening() = framedJson("\"$id\"", 128)

    companion object {
        internal fun decode(data: ByteArray): VideoHeader = validated {
            verify(data.size in 1..1024, Failure.Overflow)
            val json = JSONObject(data.decodeToString(throwOnInvalidSequence = true))
            val raw = json.text("id")
            val id = UUID.fromString(raw)
            verify(id.toString().equals(raw, ignoreCase = true))
            val width = json.bounded("width", 16..2048)
            val height = json.bounded("height", 16..2048)
            verify(width % 2 == 0 && height % 2 == 0)
            VideoHeader(id, width, height, json.bounded("rate", 1..60), json.boolean("allowsInput"),
                json.has("idleSignals") && json.boolean("idleSignals"))
        }
    }
}

/** An authenticated video capability. Preparing another route never
 * requests a second capture. Only the chosen route receives the request. */
class VideoChannel internal constructor(
    val path: Direct, private val pipe: Channel, private val sent: VideoRequest?,
) : Closeable {
    private val started = AtomicBoolean()
    val active get() = pipe.active

    suspend fun start(request: VideoRequest): VideoStream {
        verify(started.compareAndSet(false, true) && (sent == null || sent === request))
        try {
            val header = pipe.exchange(6_000) {
                if (sent == null) write(request.encode())
                VideoHeader.decode(readMessage(1024))
            }
            return VideoStream(path, pipe, header)
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    override fun close() = pipe.close()
}

suspend fun Direct.videoChannel(request: VideoRequest? = null, timeout: Long = 4_000): VideoChannel =
    VideoChannel(this, open(Capability.Video, request?.encode() ?: byteArrayOf(), timeout), request)

/** One blocking decoder loop owns next and acknowledge, including idle
 * receipts. Closing this object interrupts any blocked reads or writes. */
class VideoStream internal constructor(
    val path: Direct, private val pipe: Channel, val header: VideoHeader,
) : Closeable {
    private val reader = VideoReader(pipe, header)
    val active get() = pipe.active
    val progress get() = reader.progress
    fun next() = reader.next()
    fun acknowledge(frame: VideoFrame) = reader.acknowledge(frame)

    suspend fun control(): LiveInput {
        verify(header.allowsInput && active, Failure.Denied)
        val channel = path.open(Capability.Input, header.inputOpening())
        if (!active) {
            channel.close()
            throw LinkException(Failure.Ended)
        }
        return LiveInput(channel, { active && channel.active })
    }

    override fun close() = pipe.close()
}
