package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.lowWindow
import org.json.JSONObject

/** The sub-agent that asks, where it is not the agent itself. */
internal class AskedFor(
    /** What it was given to do; none where nobody tells. */
    val name: String?,
    /** Its step in the conversation. */
    val step: String?) {
    companion object {
        /** How the computer begins the reason of what one asks. */
        private const val WHOSE = "For a sub-agent"

        fun of(card: JSONObject): AskedFor? {
            val first = first(card)
            val step = (card.opt("in") as? String)?.ifEmpty { null }
            return if (first == null && step == null) null else AskedFor(first?.removePrefix(WHOSE)?.removePrefix(":")?.trim()?.ifEmpty { null }, step)
        }

        /** The reason a card gives, without that: it stands over what is asked. */
        fun why(card: JSONObject): String? = why((card.opt("why") as? String).orEmpty()).ifEmpty { null }

        /** The same of the [words] of one. */
        fun why(words: String): String = if (first(words) == null) words else words.substringAfter('\n', "")

        /** The same of a card that was answered: it stays under the line that leaves, as the command alone says nothing of what it was for. None of one whose
         * words are not its agent's: of a sign-in, or of the question whether a folder is trusted. */
        fun stays(card: JSONObject): String? =
            if (card.optString("state") != "answered" || card.optString("of") != "allow" || card.optBoolean("trust") || card.has("signs")) null else why(card)?.trim()?.ifEmpty { null }

        private fun first(card: JSONObject): String? = (card.opt("why") as? String)?.let(::first)
        private fun first(words: String): String? = words.substringBefore('\n').takeIf { it == WHOSE || it.startsWith("$WHOSE: ") }
    }
}

/** Whose question it is: a line under the title with the sign of a sub-agent and what it does. A press leads to its step. */
@Composable
internal fun AskedForLine(room: ChatRoom, whose: AskedFor) {
    val step = whose.step?.let { id -> room.items.firstOrNull { it.id == id } }
    val name = (whose.name ?: step?.title?.ifEmpty { null })?.let { visible(it, breaks = false) }
    val says = said(if (name == null) "For a sub-agent" else "For a sub-agent: $name")
    val shows = prefs.shows
    Row(Modifier.fillMaxWidth().then(if (step == null) Modifier else Modifier.clickable(role = Role.Button) { room.show(step, shows) }).testTag("asked-for")
        .semantics(mergeDescendants = true) { contentDescription = says }.heightIn(min = 24.dp), Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
        // In one column with the sign over it, and the words with the title's.
        AtFirstLine(Type.second) { Glyph(G.Bot, tint = ink.muted, size = 16.dp.grown()) }
        NameText(name ?: t(R.string.helpers_one), Modifier.weight(1f, fill = false), ink.muted, Type.second, maxLines = if (lowWindow) 1 else 2)
        if (step != null) Glyph(G.ChevronRight, tint = ink.quiet, size = 14.dp.grown())
    }
}
