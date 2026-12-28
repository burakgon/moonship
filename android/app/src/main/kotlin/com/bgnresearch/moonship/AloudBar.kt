package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.LifecycleStartEffect
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.Type
import java.text.NumberFormat
import java.util.Locale
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** Over the field while an answer is read aloud: pause or go on, what it does, how fast, and stop. */
@Composable
internal fun AloudBar(reading: AloudReading, modifier: Modifier) {
    val paused = reading.stands == AloudReading.Stands.Paused
    Row(modifier.fillMaxWidth().testTag("aloud-bar"), verticalAlignment = Alignment.CenterVertically) {
        RoundTarget(if (paused) G.Play else G.Pause, t(if (paused) R.string.aloud_resume else R.string.aloud_pause), ink.text.copy(alpha = .1f), ink.text, Modifier, "aloud-pause", true, null) {
            if (paused) reading.goOn() else reading.pause()
        }
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (reading.apart) WordButton(t(R.string.aloud_line), "aloud-line", arrow = true) {
                reading.rests = 0
                reading.apart = false
            } else Text(t(if (paused) R.string.aloud_paused else if (reading.prepares) R.string.aloud_prepares else R.string.aloud_reads), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        AloudRates(reading)
        RoundTarget(G.X, t(R.string.aloud_stop), Color.Transparent, ink.muted, Modifier, "aloud-stop", true, null) { reading.end() }
    }
}

/** "0.75×", as the phone's language writes it. */
internal fun rateSaid(rate: Float, locale: Locale): String = NumberFormat.getNumberInstance(locale).format(rate.toDouble()) + "×"

@Composable
private fun AloudRates(reading: AloudReading) {
    val settings = prefs
    val locale = LocalConfiguration.current.locales[0]
    var open by remember { mutableStateOf(false) }
    val said = t(R.string.aloud_rate, rateSaid(reading.rate, locale))
    Box {
        WordButton(rateSaid(reading.rate, locale), "aloud-rate", Modifier.semantics { contentDescription = said }) { open = true }
        MenuPopup(open, { open = false }) {
            group {
                for (rate in AloudReading.RATES) item(rateSaid(rate, locale), tag = "aloud-rate-$rate", chosen = rate == reading.rate) {
                    settings.aloudRate(rate)
                    reading.rate(rate)
                }
            }
        }
    }
}

/** So long, in ms, the view is the person's after they moved it. */
private const val REST = 3_000L

/** The view goes along with what is read aloud: that stays between a fifth and four fifths of the height, and comes to two fifths from outside. Who scrolls is not pulled back: for a while, and
 * for as long as it is out of their sight. [leaves] tells that the end is not followed any more, and [brings] the answer's row where it is not there. */
@Composable
internal fun AloudFollows(room: ChatRoom, list: LazyListState, marking: ChatMarking, leaves: () -> Unit, brings: suspend (String) -> Unit) {
    val reading = room.aloud ?: return
    val still = prefs.reduceMotion
    val leaving by rememberUpdatedState(leaves)
    val bringing by rememberUpdatedState(brings)
    fun seen() = marking.aloud()?.let { it > 0 && it < marking.high } == true
    LaunchedEffect(reading, list) { list.interactionSource.interactions.collect { if (it is DragInteraction) reading.rests = SystemClock.uptimeMillis() + REST } }
    LaunchedEffect(reading, list) {
        snapshotFlow { list.isScrollInProgress }.collect { if (!it && reading.rests > SystemClock.uptimeMillis()) reading.apart = !seen() }
    }
    LaunchedEffect(reading, list, still) {
        snapshotFlow { reading.light to reading.apart }.collectLatest { (light, apart) ->
            if (light == null) return@collectLatest
            if (apart) {
                if (seen()) reading.apart = false
                return@collectLatest
            }
            delay((reading.rests - SystemClock.uptimeMillis()).coerceAtLeast(0))
            // Before the first word its row may be out of the list.
            if (marking.aloud() == null) bringing(reading.row)
            val at = marking.aloud() ?: return@collectLatest
            val high = marking.high
            if (at >= high * .2f && at <= high * .8f) return@collectLatest
            // The list is laid out from its end: what is further up comes down with it.
            val far = high * .4f - at
            if (if (far > 0) !list.canScrollForward else !list.canScrollBackward) return@collectLatest
            leaving()
            if (still) list.scrollBy(far) else list.animateScrollBy(far, tween(260))
        }
    }
    // The screen stays on. Without the chat in sight nothing is read: it waits there, paused, until one goes on.
    val view = LocalView.current
    val reads = reading.stands == AloudReading.Stands.Reads
    DisposableEffect(view, reads) {
        if (reads) view.keepScreenOn = true
        onDispose { if (reads) view.keepScreenOn = false }
    }
    val activity = LocalActivity.current
    LifecycleStartEffect(reading) { onStopOrDispose { if (activity?.isChangingConfigurations != true) reading.pause() } }
}
