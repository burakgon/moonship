package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/** What stands in the prompt of the agent's own program, on one line, and of much its beginning. */
internal fun oneLine(words: String): String {
    val one = visibleText(words.trim().replace(SPACES, " "))
    return if (one.codePointCount(0, one.length) <= MOST) one else one.substring(0, one.offsetByCodePoints(0, MOST)).trimEnd() + "…"
}

private val SPACES = Regex("\\s+")
/** As many letters of it are told. */
private const val MOST = 200

/** Words that somebody began in that prompt and did not send (0.49): a press goes on with them here, or shows them there where they cannot be taken out of it. */
@Composable
internal fun UnsentLine(room: ChatRoom, modifier: Modifier) {
    val there = room.unsent ?: return
    val words = t(R.string.foot_unsent, remember(there.text) { oneLine(there.text) })
    WordsAndEnd(Type.second, modifier.testTag("prompt-unsent"), end = {
        if (there.takes) WaitAction(t(R.string.foot_unsent_move), "prompt-move", enabled = room.there) { room.moveHere() }
        else WaitAction(t(R.string.chat_show_terminal), "prompt-show") { room.showTerminal() }
    }) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.SquareTerminal, tint = ink.muted, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.muted, style = Type.second, overflow = TextOverflow.Ellipsis, maxLines = if (largeText) 3 else 1)
        }
    }
}
