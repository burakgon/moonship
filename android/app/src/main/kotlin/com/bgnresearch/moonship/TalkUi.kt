package com.bgnresearch.moonship

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Resources
import android.icu.util.ULocale
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.view.View
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.ChoiceRow
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells
import java.util.Locale
import java.util.concurrent.Executor
import kotlin.coroutines.resume
import kotlin.math.sqrt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine

// Talking as a person sees it, as in a window (`app/voice/paint.rs`): the microphone left of Send, and while it listens, in the field's line of controls, the way to take it back, how
// loud it is, the language, for how long, and the microphone in red, which stops it.

/** Who hears, by the person's choice in [Preferences.talkEar]. */
internal object Ears {
    const val PHONE = "phone"
    const val SERVICE = "service"
    /** One of the person's computers: this, then its id. */
    private const val COMPUTER = "computer "
    fun by(computer: Computer) = COMPUTER + computer.id

    /** Something hears on this phone. */
    fun any(app: Context) = PhoneHearing.own(app) || PhoneHearing.service(app) != null

    /** Who hears [language]: whom the person chose, one of their [computers] too, else the phone itself where it has that language, or does not say whether it has. With the language as
     * that one has it. Null where the person has to be asked: the phone would have to fetch the language first, or somebody else would hear them. */
    suspend fun of(app: Context, computers: List<Computer>, chosen: String, language: String): Pair<Ear, String>? {
        computers.firstOrNull { by(it) == chosen }?.let { return it.ear() to language }
        if (chosen == SERVICE && PhoneHearing.service(app) != null) return PhoneEar(app, own = false) to language
        if (!PhoneHearing.own(app)) return null
        val own = PhoneHearing.languages(app) ?: return PhoneEar(app, own = true) to language
        return OwnLanguages.nearest(language, own.here)?.let { PhoneEar(app, own = true) to it }
    }

    /** The languages of the phone and of the app, the first one a person would talk in, each with a country. English is among them: many who say everything else in their own language
     * tell an agent what to do in it. */
    fun languages(app: Context, chosen: String): List<String> {
        val own = app.resources.configuration.locales.let { all -> List(all.size(), all::get) }
        val system = Resources.getSystem().configuration.locales.let { all -> List(all.size(), all::get) }
        return ((own + system).map(::whole) + chosen + "en-US").filter { it.isNotEmpty() }.distinctBy(::languageOf).map { if (languageOf(it) == languageOf(chosen)) chosen else it }
    }

    /** The one a person talks in, unless they say another. */
    fun language(app: Context, settings: Preferences) = settings.talkLanguage.ifEmpty { languages(app, "").first() }

    /** Where nothing says which country's it is, the one where most speak it. */
    private fun whole(of: Locale): String = of.language + "-" + of.country.ifEmpty { ULocale.addLikelySubtags(ULocale.forLocale(of)).country }.ifEmpty { "US" }

    fun name(tag: String, say: Locale): String = Locale.forLanguageTag(tag).let { one -> one.getDisplayLanguage(say).ifEmpty { tag } }.replaceFirstChar { it.titlecase(say) }
}

/** The microphone of one field: what stands between a press on it and being heard. */
@Stable
internal class Talker(val talk: Talk, private val app: Context, private val settings: Preferences, private val computers: List<Computer>, private val scope: CoroutineScope,
    private val names: () -> List<String>) {
    var allow: () -> Unit = {}
    /** The app is in front. */
    var front: () -> Boolean = { true }
    /** Something hears on this phone, as it was when the app came to the front: a service can be put on it, or taken off, only elsewhere. */
    private var phone by mutableStateOf(Ears.any(app))
    fun looks() { phone = Ears.any(app) }
    /** Who hears is being chosen; [begins] once somebody was. */
    var choosing by mutableStateOf(false)
    private var begins = false
    val there get() = phone || computers.isNotEmpty()
    private var asking = false

    fun language() = Ears.language(app, settings)

    fun press() {
        if (talk.busy) return talk.finish()
        if (app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return allow()
        listen()
    }

    fun allowed(granted: Boolean) { if (granted) listen() else talk.note = TalkNote.Trouble(TalkTrouble.Refused) }

    private fun listen() {
        if (asking) return
        asking = true
        scope.launch {
            try {
                val (ear, language) = Ears.of(app, computers, settings.talkEar, language()) ?: run {
                    begins = true
                    choosing = true
                    return@launch
                }
                // It may have taken a while to say what it hears, and nobody is listened to who has left meanwhile.
                if (front()) talk.start(ear, language, names())
            } finally { asking = false }
        }
    }

    /** Who hears is to be chosen; what was said by then stays. */
    fun asks() {
        talk.finish()
        begins = false
        choosing = true
    }

    /** The choice is made, or put away. */
    fun chosen(goes: Boolean) {
        choosing = false
        if (goes && begins) press()
        begins = false
    }

    fun speak(language: String) {
        settings.talk(language = language)
        if (!talk.busy) return
        scope.launch {
            val now = Ears.of(app, computers, settings.talkEar, language)
            if (now != null) talk.speak(now.second) else asks()
        }
    }
}

/** The microphone for [talk]. It listens while its field is there and the app in front, and no longer: what was said by then stands in the field. */
@Composable
internal fun rememberTalker(talk: Talk, names: () -> List<String>): Talker {
    val app = LocalContext.current.applicationContext
    val settings = prefs
    val computers = LocalFleet.current.saved
    val scope = rememberCoroutineScope()
    val words by rememberUpdatedState(names)
    val talker = remember(talk, settings, computers) { Talker(talk, app, settings, computers, scope) { words() } }
    val asks = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission(), talker::allowed)
    talker.allow = { asks.launch(Manifest.permission.RECORD_AUDIO) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    talker.front = { lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { talker.looks() }
    val view: View = LocalView.current
    val busy = talk.busy
    // The screen stays on, and what plays rests meanwhile: it would be heard too.
    DisposableEffect(view, busy) {
        if (!busy) return@DisposableEffect onDispose {}
        val sounds = app.getSystemService(AudioManager::class.java)
        val quiet = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE)
            // Whoever takes it stops what this app records itself; a service that hears takes it for its own hearing.
            .setOnAudioFocusChangeListener { if ((it == AudioManager.AUDIOFOCUS_LOSS || it == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) && talk.records) talk.finish() }
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()).build()
        view.keepScreenOn = true
        sounds?.requestAudioFocus(quiet)
        onDispose {
            view.keepScreenOn = false
            sounds?.abandonAudioFocusRequest(quiet)
        }
    }
    LaunchedEffect(talk, busy) { if (busy) app.getSystemService(AudioManager::class.java)?.let { untilCalled(it, ContextCompat.getMainExecutor(app)); talk.finish() } }
    // A person who does not look at it feels when to begin.
    val haptic = LocalHapticFeedback.current
    val listens = talk.phase == Talk.Phase.Listens
    LaunchedEffect(talk, listens) { if (listens && settings.haptics) haptic.performHapticFeedback(HapticFeedbackType.ContextClick) }
    DisposableEffect(talk) { onDispose { talk.finish() } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { talk.finish() }
    if (talker.choosing) HeardBySheet(talker::chosen)
    return talker
}

/** Waits until a call rings, or somebody talks in one: it may ring over the app, or be taken elsewhere, and the app is in front all the while. What one says to somebody else is for nobody
 * here, and once a call is taken the phone gives other apps silence. */
internal suspend fun untilCalled(sounds: AudioManager, on: Executor) {
    val before = sounds.mode
    fun calls(mode: Int) = mode != before && mode != AudioManager.MODE_NORMAL
    if (Build.VERSION.SDK_INT < 31) {
        while (!calls(sounds.mode)) delay(500)
        return
    }
    suspendCancellableCoroutine { waits ->
        val hears = object : AudioManager.OnModeChangedListener {
            override fun onModeChanged(mode: Int) {
                if (!calls(mode)) return
                sounds.removeOnModeChangedListener(this)
                if (waits.isActive) waits.resume(Unit)
            }
        }
        sounds.addOnModeChangedListener(on, hears)
        waits.invokeOnCancellation { sounds.removeOnModeChangedListener(hears) }
    }
}

/** Names that are written here as they are on the computer: its projects and their branches, and its agents. */
internal fun Computer.spoken(): List<String> = (projects.listing.workspaces.flatMap { listOf(it.project, it.name, it.branch) } + AgentProgram.entries.map { it.label } + "Moonship")
    .map(::visibleText).filter { it.length in 3..40 }.distinct().take(100)

/** What the empty field says while somebody may talk into it: the first of these that has room. */
@Composable
internal fun listenHints(talk: Talk): List<String> = listOfNotNull(if (talk.later) t(R.string.talk_listens_later) else null, t(R.string.talk_listens))

/** The microphone at rest, left of Send; held it asks who hears, and in which language. */
@Composable
internal fun TalkButton(talker: Talker) {
    val source = remember { MutableInteractionSource() }
    val name = t(R.string.talk_start)
    val choose = t(R.string.talk_who)
    Box(Modifier.size(Measure.target).combinedClickable(source, null, role = Role.Button, onLongClickLabel = choose, onLongClick = talker::asks, onClick = talker::press)
        .semantics { contentDescription = name }.testTag("talk"), contentAlignment = Alignment.Center) {
        Box(Modifier.size(Measure.line).clip(CircleShape).indication(source, LocalIndication.current), contentAlignment = Alignment.Center) { Glyph(G.Mic, tint = ink.muted, size = 20.dp) }
    }
}

/** The way out of talking, in the place of "+": what was said since it began goes. */
@Composable
internal fun TalkCancel(talk: Talk) = RoundTarget(G.X, t(R.string.cancel), Color.Transparent, ink.text, Modifier, "talk-cancel", enabled = true, chosen = null, onClick = talk::drop)

/** While it listens: how loud it is, the language, for how long, and the microphone in red. What has no room beside the last two is left out: first the level, then the language. */
@Composable
internal fun TalkStrip(talker: Talker, modifier: Modifier = Modifier) {
    val talk = talker.talk
    val level = ink.muted
    Layout({
        Canvas(Modifier.height(Measure.target)) {
            val (bar, gap) = 3.dp.toPx() to 2.dp.toPx()
            val bars = talk.bars.last(((size.width + gap) / (bar + gap)).toInt())
            bars.forEachIndexed { at, loud ->
                val high = maxOf(3.dp.toPx(), 18.dp.toPx() * sqrt(loud))
                drawRoundRect(level, Offset(size.width - (bars.size - at) * (bar + gap) + gap, (size.height - high) / 2), Size(bar, high), CornerRadius(bar / 2))
            }
        }
        TalkLanguage(talker)
        TalkTime(talk)
        TalkStop(talk)
    }, modifier.testTag("talk-strip")) { (bars, language, time, stop), constraints ->
        val loose = Constraints()
        val end = stop.measure(loose)
        val clock = time.measure(loose)
        val word = language.measure(loose)
        val most = constraints.maxWidth
        val said = clock.width + end.width
        val tells = said + word.width <= most
        val left = most - said - if (tells) word.width else 0
        val gap = 8.dp.roundToPx()
        val wave = if (left - gap >= 24.dp.roundToPx()) bars.measure(Constraints.fixed(left - gap, end.height)) else null
        val wide = if (wave != null) most else minOf(most, said + if (tells) word.width else 0)
        layout(wide, end.height) {
            fun middle(high: Int) = (end.height - high) / 2
            wave?.placeRelative(0, 0)
            if (tells) word.placeRelative(wide - said - word.width, middle(word.height))
            clock.placeRelative(wide - said, middle(clock.height))
            end.placeRelative(wide - end.width, 0)
        }
    }
}

/** The language it listens in, by its two letters: a press has it listen in another one, and what was said stays. */
@Composable
private fun TalkLanguage(talker: Talker) {
    var open by remember { mutableStateOf(false) }
    val say = LocalConfiguration.current.locales[0]
    val now = talker.talk.language
    val name = Ears.name(now, say)
    val label = t(R.string.talk_language)
    val who = t(R.string.talk_who)
    val app = LocalContext.current.applicationContext
    Box {
        Box(Modifier.size(Measure.target).selectable(false, role = Role.DropdownList) { open = true }.semantics {
            contentDescription = label
            stateDescription = name
        }.testTag("talk-language"), contentAlignment = Alignment.Center) {
            Text(languageOf(now).uppercase(Locale.ROOT), color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Medium), maxLines = 1, softWrap = false)
        }
        MenuPopup(open, { open = false }) {
            group {
                for (tag in Ears.languages(app, now)) item(Ears.name(tag, say), tag = "talk-language-$tag", chosen = languageOf(tag) == languageOf(now)) { talker.speak(tag) }
            }
            group { item(who, tag = "talk-who") { talker.asks() } }
        }
    }
}

/** For how long: `m:ss`. */
@Composable
private fun TalkTime(talk: Talk) {
    var seconds by remember(talk.since) { mutableLongStateOf(0) }
    LaunchedEffect(talk.since) {
        while (true) {
            seconds = talk.seconds
            delay(250)
        }
    }
    Text("%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60), Modifier.padding(end = 4.dp).widthIn(min = 32.dp), color = ink.muted, style = Type.second.merge(FIGURES), maxLines = 1, softWrap = false)
}

/** The microphone while it listens, white in a red round, which a press stops: no square, which is an agent's Stop. A ring once the last words are on their way. */
@Composable
private fun TalkStop(talk: Talk) {
    val source = remember { MutableInteractionSource() }
    val ends = talk.phase == Talk.Phase.Ends
    val name = t(R.string.talk_stop)
    val waits = t(R.string.talk_ends)
    Box(Modifier.size(Measure.target).combinedClickable(source, null, enabled = !ends, role = Role.Button) { talk.finish() }.semantics {
        contentDescription = name
        if (ends) stateDescription = waits
    }.testTag("talk-stop"), contentAlignment = Alignment.Center) {
        // Where the words are to go the ring turns in the button that sends them.
        if (ends && talk.sends) Glyph(G.Mic, tint = ink.quiet, size = 20.dp)
        else if (ends) TurningRing(size = 20.dp)
        else Box(Modifier.size(36.dp).clip(CircleShape).background(ink.danger).indication(source, LocalIndication.current), contentAlignment = Alignment.Center) { Glyph(G.Mic, tint = Color.White, size = 20.dp) }
    }
}

/** What there is to say about talking, over the field: that nothing was heard, why it stopped, or that what was said was taken back. */
@Composable
internal fun TalkLine(talker: Talker, modifier: Modifier) {
    val talk = talker.talk
    val note = talk.note ?: return
    val app = LocalContext.current
    LaunchedEffect(note) {
        delay(when (note) { TalkNote.Nothing -> 2_500L; is TalkNote.Dropped -> 10_000L; is TalkNote.Trouble -> 20_000L })
        if (talk.note === note) talk.note = null
    }
    val say = LocalConfiguration.current.locales[0]
    val words = when (note) {
        TalkNote.Nothing -> t(R.string.talk_nothing)
        is TalkNote.Dropped -> t(R.string.talk_dropped)
        is TalkNote.Trouble -> when (note.why) {
            TalkTrouble.Refused -> t(R.string.talk_refused)
            TalkTrouble.Microphone -> t(R.string.talk_no_microphone)
            TalkTrouble.Language -> t(R.string.talk_no_language, Ears.name(talk.language.ifEmpty { talker.language() }, say))
            TalkTrouble.Away -> t(if (note.wrote) R.string.talk_away else R.string.talk_away_none)
            TalkTrouble.Gone -> t(if (note.wrote) R.string.talk_gone else R.string.talk_gone_none, note.said)
            TalkTrouble.Deaf -> t(R.string.talk_deaf, note.said)
            TalkTrouble.Other -> if (note.said.isEmpty()) t(R.string.talk_broke_off) else saidSentences(note.said)
        }
    }
    WordsAndEnd(Type.second, modifier.testTag("talk-note"), end = {
        when {
            note is TalkNote.Dropped -> WaitAction(t(R.string.undo), "talk-undo") { talk.again(note) }
            note is TalkNote.Trouble && note.why == TalkTrouble.Refused -> WaitAction(t(R.string.open_settings), "talk-settings") { app.permissionsPage() }
            note is TalkNote.Trouble && (note.why == TalkTrouble.Language || note.why == TalkTrouble.Gone || note.why == TalkTrouble.Deaf) -> WaitAction(t(R.string.talk_who), "talk-choose", press = talker::asks)
        }
    }) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.Mic, tint = if (note is TalkNote.Trouble) ink.warning else ink.muted, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = if (note is TalkNote.Trouble) ink.warning else ink.muted, style = Type.second)
        }
    }
}

/** Who hears, and in which language. Before anybody but the phone itself hears a person, this says who it is and where what they say may go. */
@Composable
internal fun HeardBySheet(done: (Boolean) -> Unit) {
    val app = LocalContext.current.applicationContext
    val settings = prefs
    val say = LocalConfiguration.current.locales[0]
    val language = Ears.language(app, settings)
    val name = Ears.name(language, say)
    val own = remember { PhoneHearing.own(app) }
    val service = remember { PhoneHearing.service(app) }
    val computers = LocalFleet.current.saved
    // How far a language is that the phone fetches.
    var part by remember(language) { mutableStateOf<Int?>(null) }
    var fetching by remember(language) { mutableStateOf(false) }
    var failed by remember(language) { mutableStateOf(false) }
    var known by remember { mutableStateOf<OwnLanguages?>(null) }
    val can = if (!own) OwnEar.None else known?.of(language) ?: OwnEar.Unsaid
    val hears = can == OwnEar.Hears || can == OwnEar.Unsaid
    val chosen = settings.talkEar.ifEmpty { if (hears) Ears.PHONE else "" }
    Sheet(t(R.string.talk_heard_by), { done(false) }) {
        // The phone asks in a window of its own before it fetches one. If the person says no there it tells nothing of it, nor does every phone tell that one has come: what it has shows both.
        val front = LocalWindowInfo.current.isWindowFocused
        LaunchedEffect(fetching, language, front) {
            var still = 0
            while (own) {
                known = PhoneHearing.languages(app) ?: known
                val now = known?.of(language)
                if (now == OwnEar.Hears || front && part == null && now == OwnEar.Fetches && still++ > 2) fetching = false
                if (!fetching && now != OwnEar.Fetching) break
                delay(3_000)
            }
        }
        Column(Modifier.fillMaxWidth().testTag("heard-by")) {
            SheetCard(apart = 0.dp, side = 0.dp) {
                row("language") {
                    val all = Ears.languages(app, language)
                    val more = known?.all.orEmpty().filter { tag -> all.none { languageOf(it) == languageOf(tag) } }.distinctBy(::languageOf).sortedBy { Ears.name(it, say) }
                    ChoiceRow(t(R.string.talk_language), name, "heard-language") { for (tag in all + more) item(Ears.name(tag, say), tag = "heard-language-$tag", chosen = tag == language) { settings.talk(language = tag) } }
                }
            }
            SheetCard(side = 0.dp, under = { CardNote(t(R.string.talk_who_about)) }) {
                if (own) row(Ears.PHONE) {
                    val about = when {
                        can == OwnEar.Never -> t(R.string.talk_phone_never, name)
                        failed -> t(R.string.talk_phone_failed, name)
                        can == OwnEar.Fetches && !fetching -> t(R.string.talk_phone_fetches, name)
                        can == OwnEar.Fetches || can == OwnEar.Fetching -> part?.let { t(R.string.talk_phone_part, name, percent(it / 100.0, say)) } ?: t(R.string.talk_phone_fetching, name)
                        else -> t(R.string.talk_phone_about)
                    }
                    EarRow(t(R.string.talk_phone), about, "ear-phone", chosen == Ears.PHONE && hears, hears, fetch = if (can == OwnEar.Fetches && !fetching) ({
                        fetching = true
                        failed = false
                        PhoneHearing.fetch(app, OwnLanguages.nearest(language, known?.all.orEmpty()) ?: language) { hundredths, ended ->
                            if (hundredths != null) part = hundredths
                            if (ended != null) {
                                fetching = false
                                failed = !ended
                            }
                        }
                    }) else null) {
                        settings.talk(ear = Ears.PHONE)
                        done(true)
                    }
                }
                if (service != null) row(Ears.SERVICE) {
                    EarRow(service, t(R.string.talk_service_about), "ear-service", chosen == Ears.SERVICE, true) {
                        settings.talk(ear = Ears.SERVICE)
                        done(true)
                    }
                }
                for (computer in computers) row(computer.id) {
                    val there = computer.hearsBy()
                    val called = visibleText(computer.profile.name)
                    EarRow(called, there.words(called), "ear-${computer.id}", chosen == Ears.by(computer), there is HearsThere.With) {
                        settings.talk(ear = Ears.by(computer))
                        done(true)
                    }
                }
            }
        }
    }
}

@Composable
private fun EarRow(name: String, about: String, tag: String, chosen: Boolean, can: Boolean, fetch: (() -> Unit)? = null, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().selectable(chosen, can, Role.RadioButton, onClick = choose).testTag(tag).heightIn(min = Measure.target).padding(horizontal = Measure.inset, vertical = 10.dp),
        Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            NameText(name, color = if (can) ink.text else ink.muted, style = Type.body)
            NameText(about, Modifier.tells(about), color = ink.muted, style = Type.second)
        }
        if (fetch != null) PlainAnswer(t(R.string.talk_fetch), tag = "$tag-fetch", wide = false, onClick = fetch)
        else if (chosen) Glyph(G.Check, tint = ink.text, size = 18.dp.grown())
    }
}

/** Talking in Settings: who hears, in which language, and the way to choose. */
@Composable
internal fun TalkSetting() {
    val app = LocalContext.current.applicationContext
    val settings = prefs
    val say = LocalConfiguration.current.locales[0]
    var open by remember { mutableStateOf(false) }
    val computer = LocalFleet.current.saved.firstOrNull { Ears.by(it) == settings.talkEar }
    val who = when {
        computer != null -> visibleText(computer.profile.name)
        settings.talkEar == Ears.SERVICE -> remember { PhoneHearing.service(app) }
        else -> t(R.string.talk_phone).takeIf { settings.talkEar == Ears.PHONE || PhoneHearing.own(app) }
    }
    val language = Ears.name(Ears.language(app, settings), say)
    Detail(t(R.string.talk_start), Modifier.testTag("settings-talk"), subtitle = listOfNotNull(who, language).joinToString(" · "), icon = G.Mic) { open = true }
    if (open) HeardBySheet { open = false }
}
