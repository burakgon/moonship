package com.bgnresearch.moonship.kit

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t
import kotlinx.coroutines.delay

/** What a page that reads from a computer has to show. */
internal enum class PlaceState {
    /** It was asked and has not answered yet. */
    Reading,
    /** The computer is being reached. */
    Dialing,
    /** The computer cannot be reached. */
    Offline,
    /** It was reached and the answer did not come. */
    Failed,
    /** The Moonship there is too old for this page. */
    Old,
    /** It answered, and there is nothing. */
    Empty,
    /** There is something to show. */
    Full;

    companion object {
        /** The state of a page, from what is known and never from "the list is empty".
         *
         * What was read once stays in sight, also while the computer is away or a later question fails; the page says that beside it.
         * [able] is whether the computer's Moonship can do this at all: null until it has said so, which is not the same as no.
         *
         * @param interactive the computer is there and answers
         * @param dialing it is being reached now
         * @param read an answer ever came
         * @param failed the last question got none
         * @param empty the last answer held nothing */
        fun of(interactive: Boolean, dialing: Boolean, able: Boolean?, read: Boolean, failed: Boolean, empty: Boolean): PlaceState = when {
            read && !empty -> Full
            !interactive -> if (dialing) Dialing else Offline
            able == false -> Old
            failed -> Failed
            able == null || !read -> Reading
            else -> Empty
        }

        /** The same for a page that shows several computers' rows as one list: what one of them has is shown, and one that still
         * reads is waited for before another's failure is told. */
        fun of(places: List<PlaceState>): PlaceState = listOf(Full, Reading, Dialing, Failed, Offline, Empty, Old).firstOrNull { it in places } ?: Empty
    }
}

/** What a page says where it has nothing else to show: a sentence, a line under it and [more] of those, and what can be done about it. Where
 * that is a choice, [menu] has it, and stands at the button once [run] has been done. A [tint] is of how it stands: its sign and the line under
 * the sentence have it, which says that then. */
internal class PlaceWords(val title: String, val line: String? = null, val action: String? = null, val icon: G? = null, val second: String? = null,
    val onSecond: () -> Unit = {}, val menu: (MenuRows.() -> Unit)? = null, val more: List<String> = emptyList(), val tint: Color? = null, val run: () -> Unit = {})

/** The whole of a page that has nothing to show yet, each reason in its own words. A page that just came says nothing for the first
 * 400 ms, so a quick answer brings no flicker, and then shows a ring; one that has said something before has it at once, for there the
 * wait is what the person asked for. [computer] is the name of the one the page reads from; [failed] says what could not be read, and
 * why where that is known. */
@Composable
internal fun PlaceState(place: PlaceState, computer: String, modifier: Modifier = Modifier, tag: String = "place", connect: (() -> Unit)? = null,
    retry: (() -> Unit)? = null, failed: String, old: PlaceWords? = null, empty: PlaceWords) {
    val waits = place == PlaceState.Reading || place == PlaceState.Dialing
    var spoke by remember { mutableStateOf(false) }
    LaunchedEffect(waits) {
        if (waits && !spoke) delay(QUIET)
        spoke = true
    }
    val voice = remember { Voice() }
    Box(modifier.fillMaxSize().tagged(tag), contentAlignment = Alignment.Center) {
        if (waits) {
            if (!spoke) return@Box
            val words = if (place == PlaceState.Dialing) t(R.string.kit_dialing, computer) else t(R.string.kit_reading)
            Column(Modifier.padding(32.dp).semantics(mergeDescendants = true) {
                if (place == PlaceState.Reading) contentDescription = words
            }.tells(words, another = true, voice = voice), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TurningRing(size = 28.dp, tint = ink.muted)
                if (place == PlaceState.Dialing) NameText(words, color = ink.muted, style = Type.second, align = TextAlign.Center)
            }
            return@Box
        }
        val said = when (place) {
            PlaceState.Offline -> PlaceWords(t(R.string.kit_offline, computer), action = if (connect == null) null else t(R.string.connect), icon = G.WifiOff) { connect?.invoke() }
            PlaceState.Failed -> PlaceWords(failed, action = if (retry == null) null else t(R.string.kit_try_again)) { retry?.invoke() }
            PlaceState.Old -> old ?: empty
            else -> empty
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 32.dp, vertical = 24.dp).widthIn(max = 420.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            if (place == PlaceState.Failed) StatusGlyph(Status.Failed, Modifier.padding(bottom = 12.dp), size = 32.dp, silent = true)
            else if (said.icon != null) Glyph(said.icon, Modifier.padding(bottom = 12.dp), tint = said.tint ?: ink.muted, size = 32.dp)
            Column(Modifier.semantics(mergeDescendants = true) {
                heading()
            }.tells((listOfNotNull(said.title, said.line) + said.more).joinToString(" "), voice = voice), horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp)) {
                // Lines of like length, no word left alone in the last.
                NameText(said.title, style = Type.title.copy(lineBreak = LineBreak.Heading), align = TextAlign.Center)
                if (said.line != null) NameText(said.line, color = said.tint ?: ink.muted, style = Type.row.copy(lineBreak = LineBreak.Heading), align = TextAlign.Center)
                for (line in said.more) NameText(line, color = ink.muted, style = Type.row.copy(lineBreak = LineBreak.Heading), align = TextAlign.Center)
            }
            if (said.action != null) Box(Modifier.padding(top = 18.dp)) {
                var open by remember(said.menu == null) { mutableStateOf(false) }
                MainAnswer(said.action, tag = "$tag-action", wide = false) {
                    voice.asked()
                    said.run()
                    open = said.menu != null
                }
                if (said.menu != null) MenuPopup(open, { open = false }, rows = said.menu)
            }
            if (said.second != null) PlainAnswer(said.second, Modifier.padding(top = 10.dp), tag = "$tag-second", wide = false, onClick = said.onSecond)
        }
    }
}

/** How long a page may read before it shows that it does. */
internal const val QUIET = 400L
