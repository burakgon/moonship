package com.bgnresearch.moonship

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.provider.Settings
import android.speech.ModelDownloadListener
import android.speech.RecognitionListener
import android.speech.RecognitionSupport
import android.speech.RecognitionSupportCallback
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

// The phone as an ear: what hears on the phone itself, and the service its maker or Google put there, which may send what it hears to its own servers.

/** What the phone itself can hear of a language. */
internal sealed interface OwnEar {
    data object Hears : OwnEar
    /** It can once it has fetched it, which nobody pays for but the network. */
    data object Fetches : OwnEar
    /** It is being fetched. */
    data object Fetching : OwnEar
    /** It does not know this language. */
    data object Never : OwnEar
    /** It does not say: whether it can shows as it is tried. */
    data object Unsaid : OwnEar
    /** Nothing on this phone hears by itself. */
    data object None : OwnEar
}

/** What the phone's own ear says of its languages: those it has, those on their way and all it can have. */
internal class OwnLanguages(val here: List<String>, val coming: List<String>, val all: List<String>) {
    fun of(tag: String): OwnEar = when {
        nearest(tag, here) != null -> OwnEar.Hears
        nearest(tag, coming) != null -> OwnEar.Fetching
        nearest(tag, all) != null -> OwnEar.Fetches
        else -> OwnEar.Never
    }

    companion object {
        /** Of [all] the one a person means by [tag]: with its country, else any of its language. */
        fun nearest(tag: String, all: List<String>): String? {
            val want = tag.replace('_', '-')
            return all.firstOrNull { it.replace('_', '-').equals(want, ignoreCase = true) } ?: all.firstOrNull { languageOf(it) == languageOf(want) }
        }
    }
}

internal object PhoneHearing {
    /** Something on this phone hears without the network. */
    fun own(app: Context) = Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(app)

    /** The service that hears for every app of this phone, by its name; none where there is none. */
    fun service(app: Context): String? {
        if (!SpeechRecognizer.isRecognitionAvailable(app)) return null
        val named = Settings.Secure.getString(app.contentResolver, "voice_recognition_service")?.let(ComponentName::unflattenFromString)
        val all = app.packageManager.queryIntentServices(Intent("android.speech.RecognitionService"), 0)
        val one = all.firstOrNull { it.serviceInfo.packageName == named?.packageName } ?: all.firstOrNull() ?: return null
        return one.serviceInfo.applicationInfo.loadLabel(app.packageManager).toString().ifBlank { one.serviceInfo.packageName }
    }

    /** What the phone's own ear says of its languages; none where it does not say. On the main thread. */
    suspend fun languages(app: Context): OwnLanguages? {
        if (Build.VERSION.SDK_INT < 33 || !own(app)) return null
        val ear = SpeechRecognizer.createOnDeviceSpeechRecognizer(app)
        return try {
            withTimeoutOrNull(3_000) {
                suspendCancellableCoroutine { waits ->
                    ear.checkRecognitionSupport(intent("en-US", emptyList(), own = true), app.mainExecutor, object : RecognitionSupportCallback {
                        override fun onSupportResult(support: RecognitionSupport) {
                            if (waits.isActive) waits.resume(OwnLanguages(support.installedOnDeviceLanguages, support.pendingOnDeviceLanguages, support.supportedOnDeviceLanguages))
                        }
                        override fun onError(error: Int) { if (waits.isActive) waits.resume(null) }
                    })
                }
            }
        } catch (_: RuntimeException) { null } finally { ear.destroy() }
    }

    /** Has the phone fetch the language of [tag] for its own ear. [told] says how far it is, in hundredths, and at its end whether it is there; a phone that does not tell says
     * nothing, and shows it by itself. */
    fun fetch(app: Context, tag: String, told: (Int?, Boolean?) -> Unit) {
        if (Build.VERSION.SDK_INT < 33) return
        val ear = SpeechRecognizer.createOnDeviceSpeechRecognizer(app)
        val asks = intent(tag, emptyList(), own = true)
        try {
            if (Build.VERSION.SDK_INT < 34) return ear.triggerModelDownload(asks)
            ear.triggerModelDownload(asks, app.mainExecutor, object : ModelDownloadListener {
                override fun onProgress(completedPercent: Int) = told(completedPercent, null)
                override fun onSuccess() { told(100, true); ear.destroy() }
                override fun onScheduled() = told(null, null)
                override fun onError(error: Int) { told(null, false); ear.destroy() }
            })
        } catch (_: RuntimeException) { told(null, false) }
    }

    /** What an ear of the phone is asked for: to hear the language of [tag]. The [names] help the phone's [own] ear to write them as they are. The service that hears for all apps is
     * told none of them: nobody said them, and who chose it agreed to its hearing what they say, not what their projects are called. */
    fun intent(tag: String, names: List<String>, own: Boolean): Intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        putExtra(RecognizerIntent.EXTRA_LANGUAGE, tag)
        putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        if (own) putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        if (Build.VERSION.SDK_INT < 33) return@apply
        putExtra(RecognizerIntent.EXTRA_ENABLE_FORMATTING, RecognizerIntent.FORMATTING_OPTIMIZE_QUALITY)
        if (own && names.isNotEmpty()) putStringArrayListExtra(RecognizerIntent.EXTRA_BIASING_STRINGS, ArrayList(names))
        // One who thinks between two sentences goes on: it ends after a long silence alone, and says each part as it is over.
        putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS)
        putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, Talk.SILENCE.toInt())
    }
}

/** The phone hears: by itself ([own]), or through the service that hears for all its apps. [source] stands in for the microphone where a test speaks. */
internal class PhoneEar(private val app: Context, private val own: Boolean, private val source: ParcelFileDescriptor? = null) : Ear {
    override fun listen(language: String, names: List<String>, tell: (Heard) -> Unit): Hearing = Once(language, names, tell)

    private inner class Once(private val language: String, private val names: List<String>, private val tell: (Heard) -> Unit) : RecognitionListener, Hearing {
        private val main = Handler(Looper.getMainLooper())
        private val ear = if (own && Build.VERSION.SDK_INT >= 31) SpeechRecognizer.createOnDeviceSpeechRecognizer(app) else SpeechRecognizer.createSpeechRecognizer(app)
        private var settled = ""
        private var open = ""
        private var began = false
        private var ending = false
        private var over = false
        /** When a word was heard last. */
        private var last = SystemClock.elapsedRealtime()
        private var busy = 0
        /** What is quiet and what is loud for this one: each service has a scale of its own. */
        private var low = 0f
        private var high = 8f

        init {
            ear.setRecognitionListener(this)
            listen()
        }

        private fun listen() {
            if (over) return
            // It was stopped between two parts.
            if (ending) return end(Heard.Ended)
            try {
                ear.startListening(PhoneHearing.intent(language, names, own).apply {
                    if (source != null && Build.VERSION.SDK_INT >= 33) {
                        putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, source)
                        putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE)
                    }
                })
            } catch (_: SecurityException) { fail(TalkTrouble.Refused) } catch (_: RuntimeException) { fail(TalkTrouble.Other) }
        }

        override fun finish() {
            ending = true
            if (!over) ear.stopListening()
        }

        override fun cancel() {
            if (over) return
            over = true
            ear.cancel()
            ear.destroy()
        }

        private fun end(with: Heard) {
            if (over) return
            over = true
            tell(with)
            // Not from within what it calls itself.
            main.post { ear.destroy() }
        }

        /** What was heard of the part that is over: what it settled on, else the words it had by then. */
        private fun part(words: String) {
            val said = words.ifEmpty { open }
            open = ""
            if (said.isNotEmpty()) {
                settled = if (settled.isEmpty()) said else "$settled $said"
                last = SystemClock.elapsedRealtime()
                tell(Heard.Words(settled, ""))
            }
        }

        /** The service stops at each pause: it is had to go on until the person stops it, or says nothing for a while. One that waits so long itself counts from the last sound, a little before
         * the last word was written out. */
        private fun next() {
            if (over) return
            if (ending || source != null || SystemClock.elapsedRealtime() - last > Talk.SILENCE - 3_000) end(Heard.Ended) else main.postDelayed(::listen, 60)
        }

        private fun fail(why: TalkTrouble) {
            part("")
            end(Heard.Failed(why))
        }

        override fun onReadyForSpeech(params: Bundle?) {
            busy = 0
            if (!began && !over) tell(Heard.Began)
            began = true
        }
        override fun onRmsChanged(rmsdB: Float) {
            if (over || !rmsdB.isFinite()) return
            low = minOf(low, rmsdB)
            high = maxOf(high, rmsdB)
            tell(Heard.Level((rmsdB - low) / (high - low)))
        }
        override fun onPartialResults(results: Bundle?) {
            if (over) return
            val words = results.words()
            if (words.isEmpty()) return
            open = words
            last = SystemClock.elapsedRealtime()
            tell(Heard.Words(settled, open))
        }
        override fun onSegmentResults(results: Bundle) = part(results.words())
        override fun onEndOfSegmentedSession() {
            part("")
            next()
        }
        override fun onResults(results: Bundle?) {
            part(results.words())
            next()
        }
        override fun onError(error: Int) {
            if (over) return
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> { part(""); next() }
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> fail(TalkTrouble.Refused)
                SpeechRecognizer.ERROR_AUDIO -> fail(TalkTrouble.Microphone)
                ERROR_LANGUAGE_NOT_SUPPORTED, ERROR_LANGUAGE_UNAVAILABLE -> fail(TalkTrouble.Language)
                SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT, SpeechRecognizer.ERROR_SERVER, ERROR_SERVER_DISCONNECTED, ERROR_TOO_MANY_REQUESTS -> fail(TalkTrouble.Away)
                // It has yet to let go of the part before.
                SpeechRecognizer.ERROR_RECOGNIZER_BUSY, SpeechRecognizer.ERROR_CLIENT -> if (ending) { part(""); end(Heard.Ended) } else if (busy++ < 4) main.postDelayed(::listen, 250) else fail(TalkTrouble.Other)
                else -> fail(TalkTrouble.Other)
            }
        }
        override fun onBeginningOfSpeech() {}
        override fun onBufferReceived(buffer: ByteArray?) {}
        override fun onEndOfSpeech() {}
        override fun onEvent(eventType: Int, params: Bundle?) {}

        /** The words of its best guess, with those it is not sure of yet, where the service tells them apart. */
        private fun Bundle?.words(): String {
            val sure = this?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()
            val guess = this?.getStringArrayList("android.speech.extra.UNSTABLE_TEXT")?.firstOrNull().orEmpty().trim()
            return listOf(sure, guess).filter { it.isNotEmpty() }.joinToString(" ")
        }
    }

    private companion object {
        // Told from Android 12 on, by the numbers that phones before it may send as well.
        const val ERROR_TOO_MANY_REQUESTS = 10
        const val ERROR_SERVER_DISCONNECTED = 11
        const val ERROR_LANGUAGE_NOT_SUPPORTED = 12
        const val ERROR_LANGUAGE_UNAVAILABLE = 13
    }
}
