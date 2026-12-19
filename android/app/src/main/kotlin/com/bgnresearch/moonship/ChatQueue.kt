package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem

/** The messages that wait (0.29, as the window's cards): each changed, sent now, taken away or moved; Send All Now where
 * several wait; paused after a stop with Clear All and Resume. Three show, the rest behind "N more wait". While the keyboard
 * is up they fold to one line, "3 waiting", so that the conversation keeps its room. A computer of before 0.29 (no "move" in
 * `can`) has what it had: change, take away, and send what was held. */
@Composable
internal fun Queue(room: ChatRoom) {
    val chat = room.state ?: return
    val waiting = room.waiting
    if (waiting.isEmpty() && chat.held == null) return
    if (crowdedWhileWriting()) return
    val cards = "move" in chat.can
    val typing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    var unfolded by remember(room) { mutableStateOf(false) }
    var all by remember(room) { mutableStateOf(false) }
    var clearing by remember(room) { mutableStateOf(false) }
    LaunchedEffect(typing) { if (!typing) unfolded = false }
    Column(Modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth().testTag("chat-queue-list"),
        verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (typing && !unfolded && waiting.isNotEmpty() && room.editing == null) {
            Row(Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .06f))
                .clickable(role = Role.Button) { unfolded = true }.padding(horizontal = 14.dp).testTag("queue-folded"),
                verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.Clock3, tint = ink.quiet, size = 15.dp)
                Spacer(Modifier.width(10.dp))
                Text(pluralStringResource(R.plurals.queue_waiting, waiting.size, waiting.size) +
                    if (chat.held != null) " · " + t(R.string.queue_paused) else "", Modifier.weight(1f), color = ink.text, fontSize = 14.5.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                Glyph(G.ChevronUp, tint = ink.quiet, size = 14.dp)
            }
            return@Column
        }
        chat.held?.let { held ->
            Row(Modifier.fillMaxWidth().padding(start = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(said(held), Modifier.weight(1f), color = ink.warning, fontSize = 14.sp, lineHeight = 19.sp)
                if (cards && waiting.size > 1) QueueButton(t(R.string.queue_clear_all), "queue-clear-all") { clearing = true }
                QueueButton(t(if (cards) R.string.queue_resume else R.string.chat_send_waiting), "chat-go", strong = true) { room.go() }
            }
        }
        // Three stand; on a phone held sideways one, so that the conversation keeps a few lines over them.
        val most = if (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 480) 1 else 3
        val shown = if (all || waiting.size <= most) waiting else waiting.take(most)
        for ((place, item) in shown.withIndex()) Card(room, item, place, waiting.size, cards)
        if (waiting.size > most || cards && waiting.size > 1 && chat.held == null) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            if (waiting.size > most) QueueButton(if (all) t(R.string.queue_fewer)
                else pluralStringResource(R.plurals.queue_more, waiting.size - most, waiting.size - most), "queue-all") { all = !all }
            Spacer(Modifier.weight(1f))
            if (cards && waiting.size > 1 && chat.held == null) QueueButton(t(R.string.queue_send_all), "queue-send-all") {
                for (item in waiting) room.now(item.id)
            }
        }
        room.problem?.let { Text(said(it), Modifier.padding(start = 4.dp), color = ink.muted, fontSize = 13.5.sp) }
    }
    if (clearing) Confirm(t(R.string.queue_clear_title), pluralStringResource(R.plurals.queue_clear_body, waiting.size, waiting.size),
        t(R.string.queue_clear_all), { clearing = false }, danger = true) {
        clearing = false
        for (item in waiting) room.drop(item.id)
    }
}

@Composable
private fun QueueButton(words: String, tag: String, strong: Boolean = false, press: () -> Unit) {
    Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = press)
        .padding(horizontal = 10.dp).testTag(tag), contentAlignment = Alignment.Center) {
        Text(words, color = if (strong) ink.text else ink.muted, fontSize = 14.sp, fontWeight = if (strong) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1)
    }
}

/** One waiting message (0.31): what it is, "Waits for the turn's end", its words and the marks of its files, then Send now,
 * Edit and Remove in words; a long press moves it up or down among the others. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun Card(room: ChatRoom, item: ChatItem, place: Int, count: Int, cards: Boolean) {
    var menu by remember(item.id) { mutableStateOf(false) }
    val editing = room.editing == item.id
    val files = item.json.optJSONArray("files")?.length() ?: 0
    val unsent = item.state == "failed"
    fun change() {
        room.editing = item.id
        room.write(item.text)
    }
    Box {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
            .background(if (editing) ink.tint.copy(alpha = .12f) else ink.text.copy(alpha = .06f))
            .combinedClickable(role = Role.Button, onLongClick = { if (cards && count > 1) menu = true }, onClick = ::change)
            .padding(start = 14.dp, end = 6.dp, top = 8.dp, bottom = 4.dp).testTag("waiting-${item.id}")) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.Clock3, tint = if (unsent) ink.danger else ink.quiet, size = 13.dp)
                Spacer(Modifier.width(6.dp))
                Text(when {
                    editing -> t(R.string.queue_changing)
                    unsent -> said(item.json.optString("why")).ifEmpty { t(R.string.chat_not_sent) }
                    else -> t(R.string.queue_waits_end)
                }, color = when { editing -> ink.tint; unsent -> ink.danger; else -> ink.quiet }, fontSize = 13.sp, lineHeight = 17.sp)
            }
            // One the person did not write says who sent it before its words, as the window's queue does (0.29).
            val who = sender(item)?.let { saidSender(it) }
            Text(if (who != null) "$who: ${item.text}" else item.text.ifEmpty { " " }, Modifier.padding(top = 4.dp, end = 8.dp), color = ink.text,
                fontSize = 14.5.sp, lineHeight = 20.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
            if (files > 0) Text(pluralStringResource(R.plurals.queue_files, files, files), color = ink.quiet, fontSize = 13.sp)
            Row(Modifier.fillMaxWidth().offset(x = (-10).dp), verticalAlignment = Alignment.CenterVertically) {
                if (cards && !unsent) QueueButton(t(R.string.chat_send_now), "waiting-now-${item.id}", strong = true) { room.now(item.id) }
                if (!unsent) QueueButton(t(R.string.queue_edit), "waiting-change-${item.id}") { change() }
                QueueButton(t(R.string.queue_remove), "waiting-remove-${item.id}") { room.drop(item.id) }
            }
        }
        Menu(menu, { menu = false }) {
            if (place > 0) Choice(G.MoveUp, R.string.queue_up, "waiting-up") { menu = false; room.move(item.id, place - 1) }
            if (place < count - 1) Choice(G.MoveDown, R.string.queue_down, "waiting-down") { menu = false; room.move(item.id, place + 1) }
        }
    }
}
