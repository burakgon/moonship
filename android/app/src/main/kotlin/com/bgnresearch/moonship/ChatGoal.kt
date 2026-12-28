package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatServer
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/** What Claude Code works on until it holds, over the field: why it does not yet, and the way to end that; once it holds, that it does. */
@Composable
internal fun GoalLine(room: ChatRoom, modifier: Modifier) {
    val goal = room.state?.goal ?: return
    val text = visible(goal.text, breaks = false)
    val words = when {
        goal.met -> t(R.string.goal_met, text)
        goal.why.isNotEmpty() -> t(R.string.goal_not_yet, text, visible(goal.why, breaks = false))
        else -> t(R.string.goal_is, text)
    }
    val ends = !goal.met && "goal" in room.state?.can.orEmpty()
    WordsAndEnd(Type.second, modifier.testTag("chat-goal"), end = if (!ends) null else ({ WaitAction(t(R.string.goal_end), "chat-goal-end", enabled = room.there) { room.endGoal() } })) {
        Row(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(if (goal.met) G.CircleCheck else G.Target, tint = if (goal.met) ink.good else ink.muted, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.text, style = Type.second, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Over a field with words in it, of a long conversation that would be read again as a whole: what goes with them, and what a press changes. */
@Composable
internal fun ColdLine(room: ChatRoom, modifier: Modifier) {
    val chat = room.state ?: return
    val cold = chat.cold ?: return
    if (room.writing.empty || "shorten" !in chat.can) return
    val size = shortCount(cold.tokens, LocalConfiguration.current.locales[0])
    WordsAndEnd(Type.second, modifier.testTag("chat-cold"), end = { WaitAction(t(if (cold.first) R.string.cold_keep else R.string.cold_compact, size), "chat-cold-turn", enabled = room.there) { room.shorten(!cold.first) } }) {
        Text(t(if (cold.first) R.string.cold_first else R.string.cold_whole), Modifier.padding(vertical = 4.dp), color = ink.muted, style = Type.second)
    }
}

/** One of the servers the conversation started, in About: its page here, and its end. */
@Composable
internal fun ServerRow(fleet: Fleet, room: ChatRoom, server: ChatServer) = RuledRow {
    val address = server.url.substringAfter("://").trimEnd('/')
    Column(Modifier.weight(1f).padding(vertical = 4.dp)) {
        Text(server.name.ifEmpty { null }?.let(::visibleText) ?: address, color = ink.text, style = Type.body)
        val under = listOfNotNull(address.takeIf { server.name.isNotEmpty() }?.let(::visibleText), if (server.left) t(R.string.server_left) else null).joinToString(" · ")
        if (under.isNotEmpty()) Text(under, color = ink.muted, style = Type.small)
    }
    WaitAction(t(R.string.open), "server-open-${server.port}", enabled = room.there) { fleet.browse(room.host, server.url) }
    if ("end-server" in room.state?.can.orEmpty() || room.writes) WaitAction(t(R.string.chat_stop), "server-stop-${server.port}", enabled = room.there) { room.endServer(server.port) }
}
