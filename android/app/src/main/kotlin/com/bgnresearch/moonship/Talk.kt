package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// Talking instead of typing: what a person says stands in a field as words while they say it, for them to read and to send. Who hears it is one of [Ear]'s.

/** What an ear tells while it hears. */
internal sealed interface Heard {
    /** The microphone is on. */
    data object Began : Heard
    /** All that was heard since then: [settled] stays as it is, [open] may still change. */
    data class Words(val settled: String, val open: String) : Heard
    /** How loud it is, from 0 to 1. */
    data class Level(val level: Float) : Heard
    /** It listens, and has to get ready before it writes anything out: the words come later. */
    data object Later : Heard
    /** It listens no more by itself, and what it heard is still written out. */
    data object Ends : Heard
    /** Nothing more comes: it was stopped, or nobody said a word for a while. */
    data object Ended : Heard
    /** It hears no more, because of this; with what a computer that hears [said] of it, or its name. */
    data class Failed(val why: TalkTrouble, val said: String = "") : Heard
}

/** What kept an ear from hearing. */
internal enum class TalkTrouble {
    /** The app may not use the microphone. */
    Refused,
    /** Another app has it, or there is none. */
    Microphone,
    /** Who hears cannot hear this language, or has yet to fetch it. */
    Language,
    /** Who hears was not reached. */
    Away,
    /** The computer that hears was not reached, or is there no more: its name comes with it. */
    Gone,
    /** That computer has no model to hear with. */
    Deaf,
    /** It broke off for a reason of its own. */
    Other,
}

/** One who hears what a person says: the phone itself, its maker's service, or one of the person's computers. Called on the main thread, and tells there. */
internal interface Ear {
    /** Listens in the language of the tag [language]; [names] are written as they are here, where they are heard. */
    fun listen(language: String, names: List<String>, tell: (Heard) -> Unit): Hearing
}

/** What is being heard. */
internal interface Hearing {
    /** Nothing more is said: the last words come, and then that it ended. */
    fun finish()
    /** Nothing of it is wanted any more. */
    fun cancel()
    /** Once it is stopped it says itself when the last words are there, or that they do not come, however long that takes. */
    val patient: Boolean get() = false
}

/** What is said over the field about talking. */
internal sealed interface TalkNote {
    data object Nothing : TalkNote
    data class Trouble(val why: TalkTrouble, /** In the words of the computer that hears, or its name. */ val said: String = "",
        /** Something of what was said stands in the field. */ val wrote: Boolean = true) : TalkNote
    /** What was said was taken back, and can be brought again. */
    data class Dropped(val words: String) : TalkNote
}

/** Talking into one [field]. The words come while the person speaks, and they may write there meanwhile. Only one field of the app listens at a time. */
@Stable
internal class Talk(private val field: TextFieldState, private val scope: CoroutineScope, private val clock: () -> Long = SystemClock::elapsedRealtime,
    /** Asked as somebody begins to talk: what it gives is told what the field holds with all that comes there of it, by the person's own voice. */
    private val takes: () -> (String) -> Unit = { {} }) {
    enum class Phase {
        Idle,
        /** The microphone is not on yet. */
        Begins,
        Listens,
        /** It was stopped, and the last words are on their way. */
        Ends,
    }

    var phase by mutableStateOf(Phase.Idle)
        private set
    val busy get() = phase != Phase.Idle
    /** The language it listens in, as a tag. */
    var language by mutableStateOf("")
        private set
    /** Since when, by [clock]. */
    var since by mutableLongStateOf(0)
        private set
    /** Whoever hears has to get ready first: the words come later. */
    var later by mutableStateOf(false)
        private set
    /** For how long it listens. */
    val seconds get() = ((clock() - since) / 1_000).coerceAtLeast(0)
    val bars = TalkBars()
    var note by mutableStateOf<TalkNote?>(null)
    private var ear: Ear? = null
    private var names: List<String> = emptyList()
    private var hearing: Hearing? = null
    private var landing: TalkLanding? = null
    private var said: (String) -> Unit = {}
    private var then by mutableStateOf<(() -> Unit)?>(null)
    /** What stands there goes as soon as its last words are there. */
    val sends get() = then != null
    /** The app itself has the microphone, and somebody else writes out what it brings. */
    val records get() = hearing?.patient == true
    private var turn = 0
    private var waiting: Job? = null

    /** Listens by [ear] in [language]. What listened elsewhere ends, and has its words. */
    fun start(ear: Ear, language: String, names: List<String> = emptyList()) {
        if (busy) return
        now?.takeIf { it !== this }?.finish()
        // It would hear that too.
        AloudReading.ends()
        now = this
        note = null
        landing = TalkLanding(field)
        said = takes()
        since = clock()
        bars.clear()
        listen(ear, language, names)
    }

    private fun listen(ear: Ear, language: String, names: List<String>) {
        this.ear = ear
        this.language = language
        this.names = names
        phase = Phase.Begins
        val mine = ++turn
        hearing = ear.listen(language, names) { heard -> if (mine == turn) hear(heard) }
    }

    /** From here on it is another language: what was said until now stays. */
    fun speak(language: String) {
        val ear = ear ?: return
        if (!busy || phase == Phase.Ends || language == this.language) return
        turn++
        hearing?.cancel()
        landing?.settle()
        listen(ear, language, names)
    }

    private fun hear(heard: Heard) {
        when (heard) {
            Heard.Began -> if (phase == Phase.Begins) phase = Phase.Listens
            is Heard.Words -> put(listOf(withoutFillers(heard.settled, language), withoutFillers(heard.open, language)).filter { it.isNotEmpty() }.joinToString(" "))
            is Heard.Level -> bars.hear(heard.level, clock())
            Heard.Later -> later = true
            Heard.Ends -> phase = Phase.Ends
            Heard.Ended -> end(if (landing?.any == true) null else TalkNote.Nothing)
            is Heard.Failed -> end(TalkNote.Trouble(heard.why, heard.said, wrote = landing?.any == true))
        }
    }

    private fun put(words: String) {
        if (phase == Phase.Begins) phase = Phase.Listens
        later = false
        if (landing?.put(words, language) == true) said(field.text.toString())
    }

    /** It is stopped: the words that are still on their way come, and [then] is done, unless something keeps them from coming. */
    fun finish(then: (() -> Unit)? = null) {
        if (!busy) return
        if (then != null) this.then = then
        if (phase == Phase.Ends) return
        phase = Phase.Ends
        val mine = turn
        hearing?.finish()
        if (!busy || turn != mine || hearing?.patient == true) return
        // Whoever hears may never answer: what stands there by then is what was said.
        waiting = scope.launch {
            delay(LATE)
            hearing?.cancel()
            end(if (landing?.any == true) null else TalkNote.Nothing)
        }
    }

    private fun end(note: TalkNote?) {
        val last = then.takeIf { note == null }
        over()
        this.note = note
        last?.invoke()
    }

    private fun over() {
        turn++
        waiting?.cancel()
        waiting = null
        then = null
        hearing = null
        landing = null
        later = false
        phase = Phase.Idle
        if (now === this) now = null
    }

    /** What was said since it began is taken back; it can be brought again. */
    fun drop() {
        if (!busy) return
        hearing?.cancel()
        val words = landing?.back().orEmpty()
        over()
        if (words.isNotEmpty()) {
            said(field.text.toString())
            note = TalkNote.Dropped(words)
        } else note = null
    }

    /** The words of [note] stand there again. */
    fun again(note: TalkNote.Dropped) {
        this.note = null
        if (busy) return
        if (TalkLanding(field).put(note.words, "")) said(field.text.toString())
    }

    companion object {
        /** The field that listens now. */
        private var now: Talk? = null
        /** Somebody is to be heard no longer: what they said stands in their field. */
        fun ends() { now?.finish() }
        /** So long the last words may take after it was stopped. */
        const val LATE = 6_000L
        /** After so long without a word it stops by itself. */
        const val SILENCE = 30_000L
    }
}

/** Where what is heard lands in a field while its person goes on writing there: at the caret as it began, and from then on wherever those words are. What the person changed of them is
 * theirs, and only what comes after it is put there. */
internal class TalkLanding(private val field: TextFieldState) {
    private var at = field.selection.max
    /** What stands there of it, with the spaces around it. */
    private var put = ""
    private var trail = ""
    /** The whole field as this left it. */
    private var left = field.text.toString()
    /** So many of the words that are heard are the person's already. */
    private var taken = 0
    private var heard = 0
    /** Something of what was said stands in the field. */
    var any = false
        private set

    /** All [words] that were heard so far, in the language of [tag]. Says whether the field changed. */
    fun put(words: String, tag: String): Boolean {
        follow()
        val all = words.split(' ').filter { it.isNotEmpty() }
        heard = all.size
        var said = all.drop(taken).joinToString(" ")
        val text = field.text
        val before = text.subSequence(0, at)
        val after = text.subSequence(at + put.length, text.length)
        if (tag.isNotEmpty() && beginsSentence(before)) said = capitalized(said, tag)
        val (lead, behind) = spacing(before, said, after)
        val next = lead + said + behind
        if (next == put) return false
        val (from, to) = at to at + put.length
        val caret = from + next.length - behind.length
        fun moved(one: Int) = when {
            one < from -> one
            // The caret stands behind the words, unless the person took it elsewhere.
            one >= to - trail.length && one <= to -> caret
            one > to -> one + next.length - put.length
            else -> minOf(one, caret)
        }
        field.edit {
            val (start, end) = moved(selection.min) to moved(selection.max)
            replace(from, to, next)
            // What was marked as it began stays as it is: the words come after it.
            selection = if (end == caret) TextRange(caret) else TextRange(start, end)
        }
        put = next
        trail = behind
        left = field.text.toString()
        any = any || said.isNotEmpty()
        return true
    }

    /** What stands there is the person's: what is heard from here on comes after it. */
    fun settle() {
        follow()
        at += put.length - trail.length
        left = field.text.toString()
        put = ""
        trail = ""
        taken = 0
        heard = 0
    }

    /** Takes back what was put there, and says what it was. */
    fun back(): String {
        follow()
        if (put.isEmpty()) return ""
        val words = put.trim()
        field.edit {
            replace(at, at + put.length, "")
        }
        put = ""
        left = field.text.toString()
        return words
    }

    /** Finds the words again after the person changed the field. */
    private fun follow() {
        val now = field.text.toString()
        if (now == left) return
        val most = minOf(now.length, left.length)
        var head = 0
        while (head < most && now[head] == left[head]) head++
        var tail = 0
        while (tail < most - head && now[now.length - 1 - tail] == left[left.length - 1 - tail]) tail++
        val to = left.length - tail
        val grown = now.length - left.length
        when {
            to <= at -> at += grown
            head >= at + put.length -> Unit
            else -> {
                at = (maxOf(at + put.length, to) + grown).coerceIn(0, now.length)
                put = ""
                trail = ""
                taken = heard
            }
        }
        left = now
    }
}

/** How loud it is, as bars, the newest at the end: one for each twentieth of a second. */
@Stable
internal class TalkBars {
    private val all = FloatArray(MOST)
    private var stamp by mutableIntStateOf(0)
    private var at = 0L
    private var level = 0f

    fun clear() {
        all.fill(0f)
        level = 0f
        stamp++
    }

    fun hear(loud: Float, now: Long) {
        val raw = if (loud.isFinite()) loud.coerceIn(0f, 1f) else 0f
        level += (raw - level) * if (raw > level) .58f else .2f
        if (now - at < EACH) return
        at = now
        all.copyInto(all, 0, 1)
        all[MOST - 1] = level
        stamp++
    }

    /** The last [count] of them; whoever reads them is drawn again as another comes. */
    fun last(count: Int): FloatArray {
        stamp
        return all.copyOfRange(MOST - count.coerceIn(0, MOST), MOST)
    }

    companion object {
        const val MOST = 60
        private const val EACH = 50L
    }
}
