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

/** This computer as one who hears the person. */
internal fun Computer.ear(): Ear = ComputerEar(visibleText(profile.name), scope) { language, tell ->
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
        private val waits = ArrayDeque<FloatArray>()
        private var kept = 0
        /** When a word came last. */
        private var last = clock()
        private var patience: Job? = null
        private var pipe: HearPipe? = null
        private var sound: Closeable? = null

        init {
            sound = mouth.begin(::said) { fail(TalkTrouble.Microphone) }
            scope.launch {
                val there = try { opens(languageOf(language), ::heard) ?: return@launch fail(TalkTrouble.Deaf, name) } catch (_: LinkException) { return@launch away() }
                if (over) there.close() else pipe = there
            }
        }

        private fun away() = fail(TalkTrouble.Gone, name)

        private fun said(piece: FloatArray) {
            if (over || ending) return
            if (!began) tell(Heard.Began)
            began = true
            tell(Heard.Level(loudness(piece)))
            if (over) return
            if (!ready) {
                waits += piece
                kept += piece.size
                if (kept > MOST) away()
            } else if (pipe?.sound(piece) == false) away()
            else if (clock() - last > Talk.SILENCE) finish()
        }

        private fun heard(there: HeardThere) {
            if (over) return
            when (there) {
                HeardThere.Listens -> {
                    ready = true
                    last = clock()
                    while (waits.isNotEmpty()) if (pipe?.sound(waits.removeFirst()) == false) return away()
                    if (ending) pipe?.finish()
                }
                is HeardThere.Words -> {
                    if (there.settled.isNotEmpty() || there.open.isNotEmpty()) last = clock()
                    settled += there.settled
                    tell(Heard.Words(settled.trim(), there.open.trim()))
                }
                HeardThere.Slow -> Unit
                HeardThere.Done -> end(Heard.Ended)
                is HeardThere.Failed -> if (there.why.isEmpty()) away() else fail(TalkTrouble.Other, there.why)
            }
        }

        override fun finish() {
            if (over || ending) return
            ending = true
            sound?.close()
            if (ready) pipe?.finish()
            // It has the rest of the sound to write out yet, and says itself when that is done; but not for ever.
            patience = scope.launch {
                delay(PATIENCE)
                away()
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
            patience?.cancel()
            sound?.close()
            pipe?.close()
            waits.clear()
        }
    }

    companion object {
        /** So much sound waits for the model at most: a minute. */
        const val MOST = Microphone.RATE * 60
        /** So long it may write out what was said once nobody says more. */
        const val PATIENCE = 60_000L
    }
}
