package com.bgnresearch.moonship.bridge

import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.json.JSONException
import org.json.JSONObject

/** What a computer that hears somebody tells of it (0.30). */
sealed interface HeardThere {
    /** Its model is loaded: from here on it takes sound. */
    data object Listens : HeardThere
    /** [settled] comes after all that was settled before, and stays; [open] stands in the place of what was open before it. */
    data class Words(val settled: String, val open: String) : HeardThere
    /** It is slower than one speaks. */
    data object Slow : HeardThere
    data object Done : HeardThere
    /** It hears no more, for this reason: in its own words, or with none where the connection went. */
    data class Failed(val why: String) : HeardThere
}

/** Somebody who is heard by a computer, over a stream of its own ([Bridge.hear]). */
interface HearPipe : Closeable {
    /** What is said: samples from -1 to 1, 16,000 of a second, in one channel. False where it did not go: the connection is over, or too slow for sound. */
    fun sound(samples: FloatArray): Boolean
    /** So many bytes wait on this side to go yet, of this and of all else that goes by the same connection. Whoever has much to say at once looks here first. */
    val waits: Int
    /** Nothing more is said: the last words come. */
    fun finish()
}

/** One of the models with which a computer hears, that has been downloaded there. */
data class HearModel(val id: String, val name: String, /** The one it proposes. */ val first: Boolean)

/** What a computer says of how it hears: its [models] that are there, and whether it has the program for them. */
data class HearModels(val models: List<HearModel>, val can: Boolean) {
    /** The model that hears where nobody chose one: the one that is in memory already, else the one it proposes. */
    var loaded: String = ""
        private set
    val usual: HearModel? get() = models.firstOrNull { it.id == loaded } ?: models.firstOrNull { it.first } ?: models.firstOrNull()

    companion object {
        fun of(text: String): HearModels {
            val told = try { JSONObject(text) } catch (_: JSONException) { throw LinkException(Failure.Invalid) }
            val rows = told.optJSONArray("models")
            val all = (0 until (rows?.length() ?: 0).coerceAtMost(100)).mapNotNull { rows?.optJSONObject(it) }.filter { it.optString("state") == "ready" }
                .map { HearModel(it.optString("id"), it.optString("name").ifEmpty { it.optString("id") }, it.optBoolean("first")) }.filter { it.id.isNotEmpty() && it.id.length <= 80 }
            return HearModels(all, told.optBoolean("helper", true)).apply { loaded = told.optString("loaded") }
        }
    }
}

/** The lines of a hearing out of the bytes of its stream. */
internal class HearLines(private val tell: (HeardThere) -> Unit) {
    private val bytes = ByteQueue()
    private var over = false

    fun take(more: ByteArray) {
        if (over) return
        bytes.append(more)
        while (!over) {
            val frame = try { bytes.frame(MIB) } catch (_: LinkException) { return say(HeardThere.Failed("")) } ?: return
            say(try { read(Reply.decode(frame)) } catch (_: LinkException) { HeardThere.Failed("") } ?: continue)
        }
    }

    fun ended() = say(HeardThere.Failed(""))

    private fun say(heard: HeardThere) {
        if (over) return
        over = heard is HeardThere.Done || heard is HeardThere.Failed
        tell(heard)
    }

    private fun read(reply: Reply): HeardThere? {
        if (reply is Reply.Failed) return HeardThere.Failed(reply.reason)
        val said = try { JSONObject((reply as? Reply.Text)?.text ?: return HeardThere.Failed("")) } catch (_: JSONException) { return HeardThere.Failed("") }
        val words = said.optJSONObject("heard")
        return when {
            said.has("listening") -> HeardThere.Listens
            words != null -> HeardThere.Words(words.optString("settled"), words.optString("tentative"))
            said.has("slow") -> HeardThere.Slow
            said.has("done") -> HeardThere.Done
            said.has("error") -> HeardThere.Failed(said.optString("error"))
            // Of a later program: nothing this one knows.
            else -> null
        }
    }
}

/** Sound as it goes: float32, the low byte first. */
internal fun soundBytes(samples: FloatArray): ByteArray = ByteBuffer.allocate(samples.size * 4).order(ByteOrder.LITTLE_ENDIAN).apply { samples.forEach { putFloat(if (it.isFinite()) it.coerceIn(-1f, 1f) else 0f) } }.array()
