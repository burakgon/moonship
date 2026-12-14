package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.*
import androidx.annotation.RequiresApi
import androidx.compose.runtime.*
import java.util.Locale
import kotlinx.coroutines.*

internal const val TRANSCRIPT_LIMIT = 64 shl 10

internal fun transcript(base: String, result: String): String {
    val speech = result.replace("\u0000", "").trim()
    if (speech.isBlank()) return base
    val value = base + (if (base.lastOrNull()?.isWhitespace() == false) " " else "") + speech
    return if (value.length > TRANSCRIPT_LIMIT) base else value
}

internal fun voiceLanguages(defaults: List<Locale>, additional: List<String>): List<Locale> =
    (defaults + Locale.forLanguageTag("tr-TR") + Locale.US + additional.map { Locale.forLanguageTag(it.replace('_', '-')) })
        .filter { it.language.isNotBlank() && it.toLanguageTag().length <= 48 }
        .distinctBy { it.toLanguageTag() }.take(250)

internal enum class VoiceState { Ready, Listening, Finishing, Missing, Downloading, Queued, Unavailable }

/** Never hand the microphone to the default (potentially network-backed)
 * recognizer. Even a local model download requires a separate gesture. */
internal class VoiceSession(
    private val context: Context, private val scope: CoroutineScope, initial: Locale, defaults: List<Locale>,
) {
    private var recognizer: SpeechRecognizer? = null
    private val supported = if (Build.VERSION.SDK_INT >= 31) {
        runCatching { SpeechRecognizer.isOnDeviceRecognitionAvailable(context) }.getOrDefault(false)
    } else false
    private var timeout: Job? = null
    private var revision = 0
    private var before = ""
    var state by mutableStateOf(if (supported) VoiceState.Ready else VoiceState.Unavailable)
        private set
    var draft by mutableStateOf("")
    var problem by mutableStateOf<Int?>(null)
    var language by mutableStateOf(initial)
        private set
    var choices by mutableStateOf(voiceLanguages(listOf(initial) + defaults, emptyList()))
        private set
    var progress by mutableIntStateOf(0)
        private set
    val listening get() = state == VoiceState.Listening || state == VoiceState.Finishing
    val busy get() = listening || state == VoiceState.Downloading

    private fun intent() = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language.toLanguageTag())
        .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)

    fun release() {
        ++revision
        timeout?.cancel()
        timeout = null
        val current = recognizer
        recognizer = null
        if (busy) state = VoiceState.Ready
        try { current?.cancel() } catch (_: Exception) { }
        try { current?.destroy() } catch (_: Exception) { }
    }

    private fun open(): SpeechRecognizer? {
        release()
        problem = null
        if (!supported || Build.VERSION.SDK_INT < 31) return null
        return try {
            SpeechRecognizer.createOnDeviceSpeechRecognizer(context).also { recognizer = it }
        } catch (_: Exception) {
            state = VoiceState.Unavailable
            null
        }
    }

    fun select(value: Locale) {
        if (busy) return
        language = value
        if (supported) state = VoiceState.Ready
        problem = null
        refresh()
    }

    fun refresh() {
        if (Build.VERSION.SDK_INT < 33 || busy) return
        val current = open() ?: return
        val mark = revision
        try {
            current.checkRecognitionSupport(intent(), context.mainExecutor, object : RecognitionSupportCallback {
                override fun onSupportResult(info: RecognitionSupport) {
                    if (mark != revision) return
                    release()
                    val pending = info.pendingOnDeviceLanguages
                    val available = info.supportedOnDeviceLanguages
                    val installed = info.installedOnDeviceLanguages
                    choices = voiceLanguages(choices, installed + pending + available)
                    fun List<String>.includesSelected() = any {
                        Locale.forLanguageTag(it.replace('_', '-')) == language
                    }
                    state = when {
                        installed.includesSelected() -> VoiceState.Ready
                        pending.includesSelected() -> VoiceState.Queued
                        available.includesSelected() -> VoiceState.Missing
                        else -> VoiceState.Ready
                    }
                }
                override fun onError(error: Int) {
                    // Some services support recognition but not the capability query.
                    if (mark == revision) release()
                }
            })
            timeout = scope.launch { delay(4_000); if (revision == mark) release() }
        } catch (_: Exception) { release() }
    }

    fun download() {
        if (Build.VERSION.SDK_INT < 33 || state != VoiceState.Missing) return
        val current = open() ?: return
        val mark = revision
        progress = 0
        state = VoiceState.Downloading
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                watchDownload(current, mark)
                timeout = scope.launch { delay(60_000); if (revision == mark) queued() }
            } else {
                current.triggerModelDownload(intent())
                queued()
            }
        } catch (_: Exception) { downloadFailed() }
    }

    @RequiresApi(34)
    private fun watchDownload(current: SpeechRecognizer, mark: Int) {
        current.triggerModelDownload(intent(), context.mainExecutor, object : ModelDownloadListener {
            override fun onProgress(percent: Int) { if (mark == revision) progress = percent.coerceIn(0, 100) }
            override fun onSuccess() { if (mark == revision) release() }
            override fun onScheduled() { if (mark == revision) queued() }
            override fun onError(error: Int) { if (mark == revision) downloadFailed() }
        })
    }

    private fun queued() { release(); state = VoiceState.Queued }
    private fun downloadFailed() {
        release()
        state = VoiceState.Missing
        problem = R.string.voice_download_error
    }

    fun start() {
        if (state != VoiceState.Ready) return
        val current = open() ?: return
        val mark = revision
        before = draft
        state = VoiceState.Listening
        try {
            current.setRecognitionListener(object : RecognitionListener {
                override fun onReadyForSpeech(params: Bundle?) = Unit
                override fun onBeginningOfSpeech() = Unit
                override fun onRmsChanged(rmsdB: Float) = Unit
                override fun onBufferReceived(buffer: ByteArray?) = Unit
                override fun onEvent(eventType: Int, params: Bundle?) = Unit
                override fun onEndOfSpeech() { if (revision == mark) finishing() }
                override fun onError(error: Int) {
                    if (revision != mark) return
                    release()
                    when (error) {
                        SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> problem = R.string.voice_denied
                        SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> if (Build.VERSION.SDK_INT >= 33) {
                            state = VoiceState.Missing
                        } else problem = R.string.voice_language_missing
                        SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED -> problem = R.string.voice_language_missing
                        SpeechRecognizer.ERROR_SPEECH_TIMEOUT, SpeechRecognizer.ERROR_NO_MATCH -> problem = R.string.voice_empty
                        else -> problem = R.string.voice_error
                    }
                }
                override fun onPartialResults(partialResults: Bundle?) {
                    if (revision == mark) update(partialResults)
                }
                override fun onResults(results: Bundle?) {
                    if (revision != mark) return
                    update(results)
                    release()
                    if (draft == before && problem == null) problem = R.string.voice_empty
                }
            })
            current.startListening(intent())
            timeout = scope.launch { delay(60_000); if (mark == revision) finish() }
        } catch (_: SecurityException) {
            release()
            problem = R.string.voice_denied
        } catch (_: Exception) {
            release()
            problem = R.string.voice_error
        }
    }

    private fun update(data: Bundle?) {
        val value = data?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull() ?: return
        if (value.isBlank()) return
        val result = transcript(before, value)
        if (result == before) problem = R.string.attach_long else draft = result
    }

    private fun finishing() {
        if (state != VoiceState.Listening) return
        state = VoiceState.Finishing
        val mark = revision
        timeout?.cancel()
        timeout = scope.launch { delay(8_000); if (mark == revision) release() }
    }

    fun finish() {
        if (state != VoiceState.Listening) return
        finishing()
        try { recognizer?.stopListening() } catch (_: Exception) { release() }
    }
}
