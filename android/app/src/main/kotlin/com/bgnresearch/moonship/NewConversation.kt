package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

// A new conversation with the agent of a chat (0.52): it begins with its first message, and not before. Until that is sent nothing is asked of anybody, what was said stays in sight, and one can
// think better of it. Both go as one request, so the message never goes on in the conversation it was not written for.

/** A message of this chat can begin one. An older chat begins it at once, and is asked to only after a question. */
internal val ChatRoom.beginsAnew: Boolean get() = "anew" in state?.can.orEmpty()

/** Why none can begin now, said before any words leave the field; null where one can. What waits was written for the conversation above, and would come into the new one; and one that this
 * phone has only as it was may have gone on since. */
internal fun ChatRoom.notAnew(): String? {
    val waits = waiting.size + outbox.size
    return when {
        !there -> app(R.string.chat_not_yet)
        sleeps -> app(R.string.anew_asleep)
        state?.working == true || asking != null -> app(R.string.anew_works)
        waits > 0 -> host.app.resources.getQuantityString(R.plurals.anew_waits, waits, waits)
        else -> null
    }
}

/** Nothing was said yet in the one that goes on: it is as new as one can be. */
internal val ChatRoom.saysNothing: Boolean get() = items.lastOrNull { it.kind in SPOKEN || it.begins }.let { if (it == null) !more else it.begins }
private val SPOKEN = setOf("user", "turn", "text", "step")
/** Whether another conversation with the agent begins at this note, or one that was there before goes on: an older chat says so in words alone. */
internal val ChatItem.begins: Boolean get() = kind == "note" &&
    (json.optString("of").let { it == "new" || it == "other" } || text.startsWith("A new conversation begins here: ") || text == "A new conversation began in the Terminal.")

/** What stands over the field while the next message is to begin one, with the way back. */
@Composable
internal fun AnewLine(room: ChatRoom, modifier: Modifier) {
    val writing = room.writing
    if (!writing.anew) return
    val words = t(R.string.anew_line, room.agentName())
    WordsAndEnd(Type.second, modifier.testTag("chat-anew"), end = { WaitAction(t(R.string.anew_back), "anew-back") { writing.beginsAnew(false) } }) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.MessageSquarePlus, tint = ink.muted, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.muted, style = Type.second, overflow = TextOverflow.Ellipsis, maxLines = if (largeText) 4 else 2)
        }
    }
}
