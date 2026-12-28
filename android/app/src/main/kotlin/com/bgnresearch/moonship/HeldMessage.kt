package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/** A message that was told to go while files of it were still being read: it stays in the field, its words faded, and goes by itself once the last of them is here, whatever is in front by
 * then. A change of its words, its files or its quotes calls it off. [now] is how it was told to. */
internal class HeldBack(val now: Boolean)

/** How much is left of the words of one that waits so. */
internal const val HELD = .65f

/** What stands over the field meanwhile: for how many it waits, with the way to have it stay; or which could not be read, with the way to read them once more, for it waits still. */
@Composable
internal fun HeldLine(writing: ChatWriting, modifier: Modifier) {
    if (writing.held == null) return
    val coming = writing.coming
    val unread = coming.filter { it.failed }
    val more = unread.size - 1
    val name = unread.firstOrNull()?.let { it.name?.let(::visibleText) ?: t(R.string.foot_a_file) }.orEmpty()
    val words = when {
        more == 0 -> t(R.string.foot_held_unread, name)
        more > 0 -> pluralStringResource(R.plurals.foot_held_unread_more, more, more, name)
        else -> pluralStringResource(if (writing.files.isEmpty()) R.plurals.foot_held_all else R.plurals.foot_held_more, coming.size, coming.size)
    }
    WordsAndEnd(Type.second, modifier.testTag("chat-held"), end = {
        if (unread.isEmpty()) WaitAction(t(R.string.foot_held_not), "held-stay", press = writing::stay)
        else WaitAction(t(R.string.chat_try_again), "held-again") { unread.forEach(ChatReadingFile::again) }
    }) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(if (unread.isEmpty()) G.Clock3 else G.CircleExclamationPoint, tint = if (unread.isEmpty()) ink.muted else ink.danger, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = if (unread.isEmpty()) ink.muted else ink.danger, style = Type.second, overflow = TextOverflow.Ellipsis, maxLines = if (largeText) 4 else 2)
        }
    }
}
