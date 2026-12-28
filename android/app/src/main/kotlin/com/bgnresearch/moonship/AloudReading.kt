package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.speech.tts.Voice
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Who says the words of an answer. What it tells is told on the main thread, with the number of the words it was given. */
internal interface AloudVoice {
    interface Hears {
        fun begins(id: Int)
        /** It says these of the letters it was given. */
        fun word(id: Int, from: Int, to: Int)
        fun done(id: Int)
        /** It cannot say them, or none at all, and [why] where it knows. */
        fun fails(id: Int?, why: String)
        /** Something else is to be heard now, as a call. */
        fun hushed()
    }

    /** Says [words] after those it was given before, [rate] times as fast as it does by itself. */
    fun say(id: Int, words: String, language: String?, rate: Float)
    /** Is silent at once, and forgets what it was given. */
    fun stop()
    fun close()
}

/** An answer that is read aloud: which one, how far it is, and what the person does with it. A voice of Android's cannot rest within what it says, so a pause is a stop, and going on, another speed
 * and a press on a word all say anew from a word on; where no voice tells its words, from the sentence. */
@Stable
internal class AloudReading(
    val item: String, val speech: AloudSpeech, rate: Float, private val scope: CoroutineScope,
    voice: (AloudVoice.Hears) -> AloudVoice,
    /** So long, in ms, a voice may take before that is said, and before it is given up. */
    private val slow: Long = 1_000, private val lost: Long = 12_000,
    /** It is over: with [why] where it could not be read. */
    private val over: (why: String?) -> Unit,
) : AloudVoice.Hears {
    enum class Stands { Reads, Paused }

    var stands by mutableStateOf(Stands.Reads)
        private set
    /** The voice takes its time to begin. */
    var prepares by mutableStateOf(false)
        private set
    var rate by mutableFloatStateOf(rate)
        private set
    /** What is lit of the answer: a block, in it the word, or the sentence of a voice that tells no words. */
    data class Light(val block: List<List<Int>>, val places: List<AloudPlace>, val word: Boolean)
    var light by mutableStateOf<Light?>(null)
        private set
    /** The person went to read elsewhere: what is read goes out of sight, until they come back to it or ask for it. */
    var apart by mutableStateOf(false)
    /** Until when the view is the person's, who moved it themselves. */
    var rests = 0L

    private val voice = voice(this)
    /** What the voice has, and the number of the first of it: what it still tells of what it had before counts for nothing. */
    private var parts = emptyList<AloudSpeech.Part>()
    private var first = 0
    private var next = 0
    private var at = 0
    private var late: Job? = null
    var ended = false
        private set
    /** The row of the chat that has the answer. */
    val row get() = "t" + item

    init { says(0) }

    private fun part(id: Int) = if (ended || stands != Stands.Reads) null else parts.getOrNull(id - first)

    private fun says(from: Int) {
        if (ended) return
        voice.stop()
        at = from
        stands = Stands.Reads
        parts = speech.parts(from)
        first = next
        next += parts.size
        if (parts.isEmpty()) return end()
        waits()
        parts.forEachIndexed { n, part ->
            // It may be over, or hushed, by the first of them.
            if (!ended && stands == Stands.Reads) voice.say(first + n, speech.text.substring(part.from, part.to), part.language, rate)
        }
    }

    /** One that says nothing for so long never will. */
    private fun waits() {
        late?.cancel()
        late = scope.launch {
            delay(slow)
            prepares = true
            delay(lost - slow)
            end("")
        }
    }

    private fun heard() {
        late?.cancel()
        prepares = false
    }

    override fun begins(id: Int) {
        val part = part(id) ?: return
        heard()
        at = part.from
        lights(part.from, part.to, word = false)
    }

    override fun word(id: Int, from: Int, to: Int) {
        val part = part(id) ?: return
        val begins = part.from + from
        // Some tell a place that is none of theirs.
        if (from < 0 || to <= from || begins >= part.to) return
        at = begins
        lights(begins, minOf(part.from + to, part.to), word = true)
    }

    private fun lights(from: Int, to: Int, word: Boolean) {
        val places = speech.written(from, to)
        val block = speech.blockAt(from)?.paths.orEmpty()
        // What is only said, as "line" before a number, leaves the light where it was.
        if (places.isNotEmpty()) light = Light(block, places, word)
    }

    override fun done(id: Int) {
        part(id) ?: return
        if (id == next - 1) end() else waits()
    }

    override fun fails(id: Int?, why: String) { if (stands == Stands.Reads && (id == null || part(id) != null)) end(why) }
    override fun hushed() = pause()

    fun pause() {
        if (ended || stands == Stands.Paused) return
        stands = Stands.Paused
        heard()
        voice.stop()
    }

    fun goOn() { if (stands == Stands.Paused) says(at) }

    /** A press on what was written there: it is read from that word on. False where nothing of it is said. */
    fun press(path: List<Int>, offset: Int): Boolean {
        val from = speech.saidFrom(path, offset) ?: return false
        apart = false
        rests = 0
        says(from)
        return true
    }

    /** What is paused stays paused. */
    fun rate(value: Float) {
        rate = value
        if (stands == Stands.Reads) says(at)
    }

    fun end(why: String? = null) {
        if (ended) return
        ended = true
        late?.cancel()
        voice.stop()
        voice.close()
        if (now === this) now = null
        over(why)
    }

    companion object {
        /** As fast as it can be read. */
        val RATES = listOf(.75f, 1f, 1.25f, 1.5f)
        /** The one that is read now: there is never a second one. */
        private var now: AloudReading? = null

        /** Ends what is read, as somebody begins to talk, or another one is to be read. */
        fun ends() { now?.end() }

        fun begins(make: () -> AloudReading): AloudReading {
            ends()
            Talk.ends()
            return make().also { if (!it.ended) now = it }
        }
    }
}

/** The phone's own voices, those that are on it: nothing of an answer goes to anybody else. */
internal class PhoneVoice(private val app: Context, private val hears: AloudVoice.Hears) : AloudVoice {
    private class Words(val id: Int, val words: String, val language: String?, val rate: Float)

    private val main = Handler(Looper.getMainLooper())
    private val waiting = ArrayList<Words>()
    private var ready = false
    private var closed = false
    /** Bumps as it is stopped: what was still to be said is not. */
    private var turn = 0
    private val voices = HashMap<String?, Voice?>()
    private var known: Set<Voice> = emptySet()
    private val sounds = app.getSystemService(AudioManager::class.java)
    private val spoken = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT).setAudioAttributes(spoken)
        .setOnAudioFocusChangeListener({ if (it == AudioManager.AUDIOFOCUS_LOSS || it == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) hears.hushed() }, main).build()
    private var focused = false
    private val speaker: TextToSpeech = TextToSpeech(app) { status -> main.post { begins(status) } }

    private fun tells(id: String?, what: (Int) -> Unit) {
        val number = id?.toIntOrNull() ?: return
        main.post { if (!closed) what(number) }
    }

    private fun begins(status: Int) {
        if (closed) return
        if (status != TextToSpeech.SUCCESS) return hears.fails(null, "")
        speaker.setAudioAttributes(spoken)
        speaker.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String?) = tells(id, hears::begins)
            override fun onRangeStart(id: String?, start: Int, end: Int, frame: Int) = tells(id) { hears.word(it, start, end) }
            override fun onDone(id: String?) = tells(id, hears::done)
            @Deprecated("Called by engines of before Android 5") override fun onError(id: String?) = tells(id) { hears.fails(it, "") }
            override fun onError(id: String?, code: Int) = tells(id) { hears.fails(it, "") }
        })
        known = try { speaker.voices.orEmpty().toSet() } catch (_: Exception) { emptySet() }
        ready = true
        val said = waiting.toList()
        waiting.clear()
        val mine = turn
        for (one in said) if (mine == turn) says(one)
    }

    /** The best voice of that language that is on this phone; of a language that has none here, the one that reads this phone's own, or any. */
    private fun voice(language: String?): Voice? = voices.getOrPut(language) {
        val here = Locale.getDefault()
        val mine = known.filter { !it.isNetworkConnectionRequired && TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty() }
        fun best(language: String) = mine.filter { Locale.forLanguageTag(language).let { asked -> it.locale.language == asked.language || it.locale.language == iso3(asked) } }
            .maxWithOrNull(compareBy<Voice> { it.locale.country == here.country }.thenBy { it.quality }.thenBy { it.name })
        language?.let(::best) ?: best(here.language) ?: mine.maxByOrNull { it.quality }
    }

    private fun iso3(locale: Locale) = try { locale.isO3Language } catch (_: java.util.MissingResourceException) { "" }

    override fun say(id: Int, words: String, language: String?, rate: Float) = Words(id, words, language, rate).let { if (ready) says(it) else waiting += it }

    private fun says(one: Words) {
        val voice = voice(one.language) ?: return hears.fails(one.id, app.getString(R.string.aloud_no_voice))
        if (!focused) {
            focused = sounds?.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_FAILED
            // While somebody is on the phone nothing is read into their call.
            if (!focused) return hears.hushed()
        }
        speaker.voice = voice
        speaker.setSpeechRate(one.rate)
        if (speaker.speak(one.words, TextToSpeech.QUEUE_ADD, Bundle.EMPTY, one.id.toString()) != TextToSpeech.SUCCESS) hears.fails(one.id, "")
    }

    override fun stop() {
        turn++
        waiting.clear()
        if (ready) speaker.stop()
        if (focused) sounds?.abandonAudioFocusRequest(focus)
        focused = false
    }

    override fun close() {
        closed = true
        speaker.shutdown()
    }

    companion object {
        /** Whether anything on this phone reads aloud. */
        fun there(app: Context): Boolean = app.packageManager.queryIntentServices(Intent(TextToSpeech.Engine.INTENT_ACTION_TTS_SERVICE), 0).isNotEmpty()
    }
}
