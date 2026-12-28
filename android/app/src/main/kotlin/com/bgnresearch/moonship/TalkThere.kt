package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.HearModels
import com.bgnresearch.moonship.bridge.HearPipe
import com.bgnresearch.moonship.bridge.HeardThere
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import kotlin.math.sqrt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

// One of the person's computers as an ear: the phone records, and that computer writes out what is said with a model it has, over the connection there is.

/** Where sound comes from. What it brings, and that it [ends][begin] by itself, is told on the main thread. */
internal fun interface Mouth {
    fun begin(sound: (FloatArray) -> Unit, ends: () -> Unit): Closeable
}

/** The microphone of the phone, a tenth of a second at a time. */
internal object Microphone : Mouth {
    const val RATE = 16_000

    // Asked for before anybody listens ([Talker.press]); one that was taken away since then shows as one that does not begin.
    @SuppressLint("MissingPermission")
    override fun begin(sound: (FloatArray) -> Unit, ends: () -> Unit): Closeable {
        val main = Handler(Looper.getMainLooper())
        val going = AtomicBoolean(true)
        thread(name = "microphone") {
            val piece = ShortArray(RATE / 10)
            var from: AudioRecord? = null
            try {
                val least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
                from = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(least, RATE))
                if (from.state == AudioRecord.STATE_INITIALIZED) {
                    from.startRecording()
                    while (going.get()) {
                        val read = from.read(piece, 0, piece.size)
                        if (read <= 0) break
                        val heard = FloatArray(read) { piece[it] / 32_768f }
                        main.post { if (going.get()) sound(heard) }
                    }
                }
            } catch (_: SecurityException) {
                // The person took the permission away.
            } catch (_: IllegalStateException) {
                // Another app has the microphone.
            } catch (_: IllegalArgumentException) {
                // This phone does not record that way.
            } finally {
                from?.release()
                if (going.get()) main.post { if (going.get()) ends() }
            }
        }
        return Closeable { going.set(false) }
    }
}

/** How loud a piece of sound is, from 0 to 1: speech near a phone is about in the middle. */
internal fun loudness(sound: FloatArray): Float = if (sound.isEmpty()) 0f else (sqrt(sound.sumOf { (it * it).toDouble() } / sound.size) * 6).toFloat().coerceIn(0f, 1f)

/** What one of the person's computers hears with, as far as this phone knows. */
internal sealed interface HearsThere {
    data object Asked : HearsThere
    data object Away : HearsThere
    /** Its Moonship is one that does not hear for others yet. */
    data object Older : HearsThere
    /** Its Moonship has no program to hear with. */
    data object Never : HearsThere
    /** No model was downloaded there. */
    data object Deaf : HearsThere
    data class With(val model: String) : HearsThere
}

/** So long a computer may take to say what it hears with. */
private const val SAYS = 10_000L

private suspend fun Computer.models(): HearModels {
    val bridge = bridge?.takeIf { interactive } ?: throw LinkException(Failure.Offline)
    return withTimeoutOrNull(SAYS) { bridge.hearModels() } ?: throw LinkException(Failure.Timeout)
}

internal suspend fun Computer.hears(): HearsThere = try {
    val there = models()
    when {
        !there.can -> HearsThere.Never
        else -> there.usual?.let { HearsThere.With(it.name) } ?: HearsThere.Deaf
    }
} catch (e: LinkException) { if (e.refuses) HearsThere.Older else HearsThere.Away }

/** A Moonship that does not know the question. */
private val LinkException.refuses get() = failure == Failure.Unsupported || failure == Failure.Remote

/** The same for a page, asked again as the computer comes and goes. */
@Composable
internal fun Computer.hearsBy(): HearsThere {
    var there by remember(id) { mutableStateOf<HearsThere>(HearsThere.Asked) }
    LaunchedEffect(id, interactive) { there = hears() }
    return there
}

@Composable
internal fun HearsThere.words(name: String): String = when (this) {
    HearsThere.Asked -> t(R.string.talk_there_asked)
    HearsThere.Away -> t(R.string.talk_there_away)
    HearsThere.Older -> t(R.string.talk_there_older, name)
    HearsThere.Never -> t(R.string.talk_there_never)
    HearsThere.Deaf -> t(R.string.talk_there_deaf)
    is HearsThere.With -> t(R.string.talk_there_about, model)
}

/** This computer as one who hears the person. It may be coming back only now, as the app does: what is said meanwhile waits. */
internal fun Computer.ear(): Ear = ComputerEar(visibleText(profile.name), scope) { language, tell ->
    withTimeoutOrNull(SAYS) { while (bridge == null || !interactive) delay(100) }
    val model = try { models().takeIf { it.can }?.usual } catch (e: LinkException) { if (e.refuses) null else throw e }
    model?.let { (bridge ?: throw LinkException(Failure.Offline)).hear(it.id, language, tell) }
}

/** The computer called [name] hears. [opens] begins one hearing there in a language, or finds no model there that could; it may have to be loaded first, and what is said until then
 * waits here. */
internal class ComputerEar(private val name: String, private val scope: CoroutineScope, private val mouth: Mouth = Microphone, private val clock: () -> Long = SystemClock::elapsedRealtime,
    private val opens: suspend (language: String, tell: (HeardThere) -> Unit) -> HearPipe?) : Ear {
    override fun listen(language: String, names: List<String>, tell: (Heard) -> Unit): Hearing = Once(language, tell)

    private inner class Once(language: String, private val tell: (Heard) -> Unit) : Hearing {
        override val patient get() = true
        private var settled = ""
        private var began = false
        private var ready = false
        private var ending = false
        private var over = false
        /** What was said and has not gone yet: the model is being loaded, or the connection is slower than one speaks. */
        private val waits = ArrayDeque<FloatArray>()
        private var kept = 0
        /** It was told that this is all. */
        private var whole = false
        private var slow = false
        private val since = clock()
        /** When a word came last. */
        private var last = since
        /** When it last took something, or told anything. */
        private var sign = since
        private var pace: Job? = null
        private var patience: Job? = null
        private var pipe: HearPipe? = null
        private var sound: Closeable? = null

        init {
            sound = mouth.begin(::said) { fail(TalkTrouble.Microphone) }
            scope.launch {
                val there = try { opens(languageOf(language), ::heard) ?: return@launch fail(TalkTrouble.Deaf, name) } catch (_: LinkException) { return@launch away() }
                if (over) return@launch there.close()
                pipe = there
                goes()
            }
            scope.launch {
                delay(SOON)
                if (!ready && !over) tell(Heard.Later)
            }
        }

        private fun away() = fail(TalkTrouble.Gone, name)

        private fun said(piece: FloatArray) {
            if (over || ending) return
            if (!began) tell(Heard.Began)
            began = true
            val loud = loudness(piece)
            tell(Heard.Level(loud))
            if (over) return
            waits += piece
            kept += piece.size
            // A slow one may write out nothing for long while somebody goes on talking.
            if (slow && loud > SPEAKS) last = clock()
            goes()
            if (!over && (kept > MOST || ready && clock() - last > Talk.SILENCE)) {
                tell(Heard.Ends)
                finish()
            }
        }

        /** What waits goes, a second of it at a time, and never more at once than the connection brings away soon: all else of this computer goes by the same one. */
        private fun goes() {
            val pipe = pipe ?: return
            if (over || !ready) return
            while (waits.isNotEmpty()) {
                if (pipe.waits > AHEAD) {
                    if (pace == null) pace = scope.launch {
                        delay(100)
                        pace = null
                        goes()
                    }
                    return
                }
                if (!pipe.sound(next())) return away()
                sign = clock()
            }
            if (!ending || whole) return
            whole = true
            pipe.finish()
        }

        /** The next second of what waits, or less where that is all. */
        private fun next(): FloatArray {
            var one = waits.removeFirst()
            while (waits.isNotEmpty() && one.size + waits.first().size <= Microphone.RATE) one += waits.removeFirst()
            kept -= one.size
            return one
        }

        private fun heard(there: HeardThere) {
            if (over) return
            sign = clock()
            when (there) {
                HeardThere.Listens -> {
                    ready = true
                    last = clock()
                    goes()
                }
                is HeardThere.Words -> {
                    if (there.settled.isNotEmpty() || there.open.isNotEmpty()) last = clock()
                    settled += there.settled
                    tell(Heard.Words(settled.trim(), there.open.trim()))
                }
                HeardThere.Slow -> slow = true
                HeardThere.Done -> end(Heard.Ended)
                is HeardThere.Failed -> if (there.why.isEmpty()) away() else fail(TalkTrouble.Other, there.why)
            }
        }

        override fun finish() {
            if (over || ending) return
            ending = true
            sound?.close()
            goes()
            // It has the rest of the sound to write out yet, and says itself when that is done; but not for ever. Loading its model may take longer than all that was said.
            if (!over) patience = scope.launch {
                while (true) {
                    val left = (if (ready) sign + PATIENCE else since + LOADS) - clock()
                    if (left <= 0) return@launch away()
                    delay(left)
                }
            }
        }

        override fun cancel() {
            if (over) return
            stop()
        }

        private fun fail(why: TalkTrouble, said: String = "") = end(Heard.Failed(why, said))

        private fun end(with: Heard) {
            if (over) return
            stop()
            tell(with)
        }

        private fun stop() {
            over = true
            pace?.cancel()
            patience?.cancel()
            sound?.close()
            pipe?.close()
            waits.clear()
        }
    }

    companion object {
        /** So long a computer may load its model: it gives up a little sooner itself, and says so. */
        const val LOADS = 250_000L
        /** So much of what is said waits at most: about as much as is said while that lasts. */
        const val MOST = Microphone.RATE * 240
        /** So long it may say nothing at all while it writes out what was said, once nobody says more. */
        const val PATIENCE = 60_000L
        /** A model that is there already is ready sooner than this. */
        const val SOON = 2_500L
        /** No more than this waits on the connection at once, in bytes: eight seconds of sound. */
        const val AHEAD = 512 * 1024
        /** Somebody speaks near the phone. */
        const val SPEAKS = .2f
    }
}
