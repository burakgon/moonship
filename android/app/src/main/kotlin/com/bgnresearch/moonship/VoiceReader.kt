package com.bgnresearch.moonship

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.Locale

/** Avoid remote language detection. Use the local keyboard/app preference
 * for ambiguous text, and common words for English and Turkish replies. */
internal fun spokenLanguage(input: String, fallback: Locale): Locale {
    val sample = input.take(2048)
    if (sample.any { it in "ğĞıİşŞ" }) return Locale.forLanguageTag("tr-TR")
    val tokens = sample.lowercase(Locale.ROOT).split(Regex("[^\\p{L}]+"))
    val en = setOf("the", "is", "in", "a", "and", "to", "you", "of", "for", "it", "your", "this", "with", "are")
    val tr = setOf("ve", "bu", "bir", "ile", "o", "olarak", "da", "de", "var", "ama", "yok", "ne", "daha")
    val score = tokens.count { it in en } - tokens.count { it in tr }
    return when {
        score > 0 -> Locale.US
        score < 0 -> Locale.forLanguageTag("tr-TR")
        else -> fallback
    }
}

internal fun utterances(value: String, max: Int): List<String> {
    require(max >= 2)
    val result = ArrayList<String>()
    var offset = 0
    while (offset < value.length) {
        var end = offset + minOf(max, value.length - offset)
        if (end < value.length) {
            val pause = (end - 1 downTo offset + max / 2).firstOrNull { value[it].isWhitespace() }
            if (pause != null) end = pause + 1
            else if (value[end - 1].isHighSurrogate() && value[end].isLowSurrogate()) end--
        }
        result.add(value.substring(offset, end))
        offset = end
    }
    return result
}

private class Reader(private val app: Context) {
    private val main = Handler(Looper.getMainLooper())
    private var engine: TextToSpeech? = null
    private var revision = 0
    private val timer = Runnable { if (engine != null) failed() }
    var reading by mutableStateOf<String?>(null)
        private set
    var unavailable by mutableStateOf<String?>(null)
        private set

    fun stop() {
        revision++
        val current = engine
        engine = null
        reading = null
        main.removeCallbacksAndMessages(null)
        try { current?.stop() } catch (_: Exception) { }
        try { current?.shutdown() } catch (_: Exception) { }
    }

    private fun failed() {
        unavailable = reading
        stop()
    }

    fun speak(id: String, text: String, locale: Locale) {
        val same = reading == id
        stop()
        unavailable = null
        if (same || text.isBlank()) return
        reading = id
        val mark = revision
        try {
            engine = TextToSpeech(app) { result ->
                main.post {
                    if (mark == revision) {
                        if (result != TextToSpeech.SUCCESS) failed()
                        else try { begin(mark, text, locale) } catch (_: Exception) { failed() }
                    }
                }
            }
            main.postDelayed(timer, 12_000L)
        } catch (_: Exception) { failed() }
    }

    private fun begin(mark: Int, text: String, locale: Locale) {
        val speech = engine ?: return
        val lang = spokenLanguage(text, locale)
        val voice = speech.voices.orEmpty().filter {
            it.locale.language == lang.language && !it.isNetworkConnectionRequired &&
                TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty()
        }.maxWithOrNull(compareBy({ it.locale == lang }, { it.quality }, { -it.latency })) ?: return failed()
        if (speech.setVoice(voice) != TextToSpeech.SUCCESS || speech.voice?.name != voice.name ||
            speech.voice?.isNetworkConnectionRequired != false) return failed()
        val pieces = utterances(text, TextToSpeech.getMaxSpeechInputLength()).filter(String::isNotBlank)
        var index = 0
        fun next() {
            if (mark != revision) return
            if (index == pieces.size) return stop()
            val status = speech.speak(pieces[index], TextToSpeech.QUEUE_FLUSH, null, "$mark/$index")
            if (status != TextToSpeech.SUCCESS) failed()
        }
        val events = object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) {
                main.post { if (mark == revision && index == 0) main.removeCallbacks(timer) }
            }
            override fun onDone(utteranceId: String?) {
                main.post {
                    if (mark == revision && utteranceId == "$mark/$index") {
                        index++
                        next()
                    }
                }
            }
            @Deprecated("Android still requires this callback")
            override fun onError(utteranceId: String?) {
                main.post { if (mark == revision) failed() }
            }
        }
        if (speech.setOnUtteranceProgressListener(events) != TextToSpeech.SUCCESS) return failed()
        next()
    }
}

private val LocalReader = staticCompositionLocalOf<Reader?> { null }

@Composable
internal fun ReadAloud(key: Any?, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val reader = remember(key) { Reader(context.applicationContext) }
    DisposableEffect(reader, owner) {
        val listener = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_PAUSE) reader.stop()
        }
        owner.lifecycle.addObserver(listener)
        onDispose {
            reader.stop()
            owner.lifecycle.removeObserver(listener)
        }
    }
    CompositionLocalProvider(LocalReader provides reader, content = content)
}

@Composable
internal fun Speak(id: String, value: String, number: Int) {
    val reader = LocalReader.current ?: return
    val current = reader.reading == id
    val preferred = prefs.file.getString("voice-language", null)?.let(Locale::forLanguageTag)
        ?: LocalConfiguration.current.locales[0]
    Tool(if (current) G.VolumeX else G.Volume2, t(if (current) R.string.reader_stop else R.string.reader_start),
        Modifier.testTag("read-aloud-$number"), active = current) { reader.speak(id, value, preferred) }
}

@Composable
internal fun VoiceProblem(id: String) {
    if (LocalReader.current?.unavailable == id) ErrorNote(t(R.string.reader_error))
}
