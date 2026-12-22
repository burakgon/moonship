package com.bgnresearch.moonship.kit

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.delay

/** What was heard last of a place that speaks up by itself. */
@Stable
internal class Voice {
    /** The words that speak up now. */
    var loud by mutableStateOf<String?>(null)
        private set
    private var heard: String? = null

    /** The person asked for something: what comes of it is told, also where it was heard before. */
    fun asked() {
        heard = null
    }

    /** Tells [words] once they have stood for a moment, unless they are the ones that were heard last. [another] try at the same
     * thing is no news: it is told only if nothing was heard before it. */
    suspend fun tell(words: String, another: Boolean) {
        if (words == heard || another && heard != null) return
        delay(SETTLED)
        heard = words
        loud = words
        try {
            delay(LOUD)
        } finally {
            loud = null
        }
    }

    companion object {
        /** What is gone again before this is over is not told. */
        const val SETTLED = 300L
        /** TalkBack asks for the words once it was told of them, and has them long before this is over. */
        const val LOUD = 1_000L
    }
}

/** TalkBack says by itself what carries this: once when it comes, and once for each change of its [words]. Android has a place that
 * speaks up read again, whole, each time it is laid out anew: at another width, pushed by a line that comes, folded for the keyboard.
 * So this one speaks up only for the moment in which it is told. [another] try at reaching the computer is not told, nor are the
 * words that come back after it. */
@Composable
internal fun Modifier.tells(words: String, urgent: Boolean = false, another: Boolean = false, voice: Voice = remember { Voice() }): Modifier {
    LaunchedEffect(voice, words) { voice.tell(words, another) }
    val loud = voice.loud == words
    return semantics { if (loud) liveRegion = if (urgent) LiveRegionMode.Assertive else LiveRegionMode.Polite }
}
