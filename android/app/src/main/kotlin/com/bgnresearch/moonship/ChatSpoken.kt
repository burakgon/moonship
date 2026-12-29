package com.bgnresearch.moonship

import android.content.Context
import android.os.SystemClock
import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle

// What a chat that is in front tells without being looked at: TalkBack says how it stands, and a finger feels an answer being written.

/** How a chat stands, as it is said to who does not see it. */
internal data class SpokenStand(
    val works: Boolean = false,
    /** The card that asks, and what it asks. */
    val asks: String? = null, val asked: String = "",
    /** The last turn that is over, how, and the answer it ended with. */
    val turn: String? = null, val end: String? = null, val answer: String = "",
) {
    /** What is new since it stood as [before]; none where that is nothing to be said. */
    fun says(before: SpokenStand, say: Words): String? {
        if (asks != null && asks != before.asks) return say(R.string.spoken_asks, arrayOf(asked))
        if (works && !before.works && asks == null) return say(R.string.working, emptyArray())
        if (works || turn == null || turn == before.turn && end == before.end) return null
        return when (end) {
            "done" -> say(R.string.spoken_finished, emptyArray()) + if (answer.isEmpty()) "" else ". $answer"
            "failed" -> say(R.string.turn_failed, emptyArray())
            "stopped" -> say(R.string.turn_stopped, emptyArray())
            else -> null
        }
    }

    companion object {
        private const val LONG = 300
        private val SIGNS = Regex("[*_`#>|]+")

        /** The beginning of an answer, plain: all of it is read where it stands. */
        fun plain(answer: String): String {
            val words = answer.take(LONG * 8).replace(SIGNS, "").split(Regex("\\s+")).filter(String::isNotEmpty).joinToString(" ")
            return if (words.length <= LONG) words else words.take(LONG).trimEnd { it.isWhitespace() || it.isHighSurrogate() } + "…"
        }
    }
}

/** How [this] stands now, with what it asks in the phone's language. */
internal fun ChatRoom.standing(told: (String) -> String): SpokenStand {
    val asking = asking
    val title = asking?.let { ask -> ask.json.optJSONArray("questions").objects().firstOrNull()?.text("title")?.ifEmpty { null } ?: ask.title }.orEmpty()
    val over = items.lastOrNull { it.kind == "turn" && it.json.has("end") }
    val answer = over?.let { turn -> items.lastOrNull { it.kind == "text" && it.turn == turn.id && it.text.isNotBlank() } }
    return SpokenStand(state?.phase in setOf("working", "starting", "compacting"), asking?.id, visibleText(told(title)), over?.id, over?.json?.optString("end"), answer?.let { SpokenStand.plain(it.copied) }.orEmpty())
}

/** Says it where TalkBack is on, and moves nobody from what they read. */
@Composable
internal fun ChatSpoken(room: ChatRoom) {
    if (!touchExplored() || room.kept.shows || !room.ready) return
    val say = appWords()
    val told = saidThere()
    var words by remember(room) { mutableStateOf("") }
    LaunchedEffect(room, say, told) {
        var before: SpokenStand? = null
        snapshotFlow { room.standing { told?.say(it) ?: it } }.collect { now ->
            before?.let { now.says(it, say) }?.let { words = it }
            before = now
        }
    }
    Box(Modifier.size(1.dp).semantics { liveRegion = LiveRegionMode.Polite; contentDescription = words }.testTag("chat-spoken"))
}

/** Whether the phone reads aloud what a finger lies on. */
@Composable
private fun touchExplored(): Boolean {
    val context = LocalContext.current
    val manager = remember(context) { context.getSystemService(Context.ACCESSIBILITY_SERVICE) as? AccessibilityManager }
    var on by remember(manager) { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val hears = AccessibilityManager.TouchExplorationStateChangeListener { on = it }
        manager?.addTouchExplorationStateChangeListener(hears)
        onDispose { manager?.removeTouchExplorationStateChangeListener(hears) }
    }
    return on
}

/** When a finger feels that an answer is written: as it begins, and as it grows no more than three times in a second. The rule is T3 Code's. */
internal class WriteTicks(private val clock: () -> Long = SystemClock::elapsedRealtime) {
    private var of: String? = null
    private var at = 0L

    /** Whether it does as the answer [id] grew now. */
    fun grew(id: String): Boolean {
        val now = clock()
        if (of == id && now - at < GAP) return false
        of = id
        at = now
        return true
    }

    companion object {
        const val GAP = 320L
    }
}

/** A light tick while an answer is written, for who chose that. */
@Composable
internal fun ChatTicks(room: ChatRoom) {
    val settings = prefs
    if (!settings.writeTick || !settings.haptics) return
    val haptic = LocalHapticFeedback.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(room, haptic, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            val ticks = WriteTicks()
            snapshotFlow { room.items.lastOrNull { it.kind == "text" }?.let(room::live)?.takeIf { it.open && it.text.isNotBlank() }?.let { it.id to it.text.length } }.collect { now ->
                if (now != null && ticks.grew(now.first)) haptic.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
            }
        }
    }
}
