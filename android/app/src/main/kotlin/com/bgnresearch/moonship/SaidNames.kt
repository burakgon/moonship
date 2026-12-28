package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withLink
import com.bgnresearch.moonship.kit.Brand

// What a message that was sent calls by its name with the way to reach it, as a field writes it: whoever reads the message sees the name, and a press on that of a conversation leads there. The way
// to reach it is for the agent, and goes along where the whole message is copied.

/** [words] with a name alone where they say how what is called so is reached. */
internal fun namesAlone(text: String): String {
    val words = keysNamed(text)
    val all = Reached.all(words)
    if (all.isEmpty()) return words
    return buildString(words.length) {
        var from = 0
        for ((place, one) in all) {
            append(words, from, place.first).append(one.shown)
            from = place.last + 1
        }
        append(words, from, words.length)
    }
}

/** The place of a key says its name: as code, but where a conversation is named, whose message is drawn as it is written. */
private fun keysNamed(text: String) = KeyPlace.named(text, marked = "” (moonship " !in text)

/** The same for the bubble of a message to [host]: a conversation that it names is a press away. */
@Composable
internal fun byNames(text: String, host: Computer): AnnotatedString {
    val words = remember(text) { keysNamed(text) }
    // Hardly any names one, and those need nothing of this.
    if (remember(words) { Reached.all(words).isEmpty() }) return remember(words) { AnnotatedString(words) }
    val fleet = LocalFleet.current
    val ink = Brand.word
    return remember(words, ink, fleet, host) { namesToPress(words, ink) { one -> if (one.session == null) null else ({ fleet.goTo(one, host) }) } }
}

/** The same with a press on each that [opens] something. */
internal fun namesToPress(words: String, ink: Color, opens: (Reached) -> (() -> Unit)?): AnnotatedString {
    val all = Reached.all(words)
    if (all.isEmpty()) return AnnotatedString(words)
    return buildAnnotatedString {
        var from = 0
        for ((place, one) in all) {
            append(words, from, place.first)
            from = place.last + 1
            val open = opens(one)
            if (open == null) append(one.shown)
            else withLink(LinkAnnotation.Clickable("talk", TextLinkStyles(SpanStyle(color = ink))) { open() }) { append(one.shown) }
        }
        append(words, from, words.length)
    }
}

/** Its name as words show it, in the quotes that stand around it there. */
private val Reached.shown get() = "“$name”"
