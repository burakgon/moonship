package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatKin
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Where a conversation came from and what began from it, as its chat shows them: a side question that is open stands over the field, all of them in About, and what was said in one can
 * be brought back into the field here. */
@Stable
internal class ChatKinship(private val line: ChatLine, private val scope: CoroutineScope, private val unsent: () -> String, private val quotes: (String, String) -> Unit, private val problem: (String?) -> Unit) {
    var from by mutableStateOf<ChatKin?>(null)
        private set
    var came by mutableStateOf(emptyList<ChatKin>())
        private set
    /** The one whose words are on their way here. */
    var brings by mutableStateOf<String?>(null)
        private set
    private var read: Any? = null
    private var asking: Job? = null

    /** The side questions that are open, the oldest first. */
    val sides get() = came.filter { it.way == ChatKin.Way.Side && it.terminal != null && !it.ended }.asReversed()

    /** Asks for them once the chat told that something of them is another, on each connection once. */
    fun follows(can: Boolean, rev: Long?, connection: Any?) {
        if (!can) return
        val now = rev to connection
        if (read == now) return
        read = now
        ask {}
    }

    /** Asks where they are now, and then does what waits for that. */
    fun ask(then: () -> Unit) {
        asking?.cancel()
        asking = scope.launch {
            try {
                val told = line.kin()
                from = told.from
                came = told.came
            } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { read = null }
            then()
        }
    }

    /** What was said in [kin] stands as a quote in the field here, to be read and sent by the person. */
    fun bring(kin: ChatKin, name: String) {
        if (brings != null) return
        brings = kin.chat
        scope.launch {
            try {
                val told = line.brief(kin.chat)
                quotes(name, told.optString("text"))
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { problem(refused.words) }
            catch (_: Exception) { problem(unsent()) } finally { brings = null }
        }
    }
}

/** Leads to another conversation of this computer: to its tab, or it opens again where it is closed. */
internal fun Fleet.leadsTo(room: ChatRoom, kin: ChatKin) {
    val host = room.host
    val terminal = kin.terminal
    when {
        terminal != null && terminal in host.sessions -> show(host, terminal)
        kin.gone || kin.session.isEmpty() && kin.chat.isEmpty() -> host.notice = R.string.kin_gone
        // Of a chat that its agent keeps nothing of yet its own journal has it.
        else -> host.conversations.press(this, Conversation(kin.agent, kin.session.ifEmpty { kin.chat }, kin.name, "", 0, chat = true, journal = kin.session.isEmpty()), chat = true) { room.problem = app.getString(R.string.kin_no_open) }
    }
}

@Composable
private fun calledKin(kin: ChatKin): String = kin.name.ifEmpty { null }?.let(::visibleText) ?: t(when (kin.way) {
    ChatKin.Way.Side -> R.string.kin_side
    ChatKin.Way.Fork, ChatKin.Way.Own -> R.string.kin_fork
    ChatKin.Way.Continue -> R.string.kin_continue
})

/** The side questions that are open, over the field of the chat they were asked beside: a press leads to one, its cross closes it. */
@Composable
internal fun SidesLine(state: WorkspaceState, room: ChatRoom, modifier: Modifier) {
    val kin = room.kin
    val can = "kin" in room.state?.can.orEmpty()
    LaunchedEffect(room, can, room.state?.came, room.there) { if (room.there) kin.follows(can, room.state?.came, room.host.connectionId) }
    val sides = kin.sides.filter { it.terminal in room.host.sessions }
    if (sides.isEmpty()) return
    Row(modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).testTag("chat-sides"), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        for (one in sides) {
            val name = calledKin(one).removePrefix("Side: ")
            val session = room.host.sessions[one.terminal] ?: continue
            Row(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(18.dp)).background(Plane.raised), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.heightIn(min = 36.dp).clickable(role = Role.Button) { state.fleet.leadsTo(room, one) }.testTag("side-${one.terminal}").padding(start = 12.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    Glyph(G.MessagesSquare, tint = ink.muted, size = 14.dp.grown())
                    Text(name, Modifier.widthIn(max = 170.dp), color = ink.text, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                val close = t(R.string.kin_close, name)
                Box(Modifier.heightIn(min = 36.dp).clickable(role = Role.Button) { state.close(session) }.semantics { contentDescription = close }.testTag("side-close-${one.terminal}").padding(horizontal = 11.dp), Alignment.Center) {
                    Glyph(G.X, tint = ink.muted, size = 14.dp.grown())
                }
            }
        }
    }
}

/** One of them in About: what it is called, how it began and stands, and what was said there back into the field here. */
@Composable
internal fun KinRow(fleet: Fleet, room: ChatRoom, kin: ChatKin, bring: Boolean) {
    val name = calledKin(kin)
    val stands = t(when {
        kin.gone -> R.string.kin_is_gone
        kin.terminal != null && !kin.ended -> R.string.kin_open
        else -> R.string.kin_closed
    })
    RuledRow {
        Column(Modifier.weight(1f).clip(RoundedCornerShape(Measure.corner)).clickable(enabled = !kin.gone, role = Role.Button) { fleet.leadsTo(room, kin) }.testTag("kin-${kin.chat}").padding(vertical = 4.dp)) {
            Text(name, color = ink.text, style = Type.body)
            Text(listOfNotNull(t(when (kin.way) { ChatKin.Way.Side -> R.string.kin_side; ChatKin.Way.Fork, ChatKin.Way.Own -> R.string.kin_fork; ChatKin.Way.Continue -> R.string.kin_continue }).takeIf { it != name }, stands,
                kin.branch.ifEmpty { null }?.let(::visibleText)).joinToString(" · "), color = ink.muted, style = Type.small)
        }
        if (bring && room.writes) WaitAction(t(R.string.kin_bring), "kin-bring-${kin.chat}", enabled = room.there && room.kin.brings == null) { room.kin.bring(kin, name) }
    }
}
