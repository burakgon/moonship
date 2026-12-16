package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The composer at the chat's foot: what to say, the model and the mode. */
@Composable
internal fun ChatComposer(state: WorkspaceState, session: Session, room: ChatRoom) {
    val chat = room.state
    Column(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp))
        .background(ink.card).padding(start = 17.dp, end = 8.dp, top = 13.dp, bottom = 8.dp).testTag("chat-composer")) {
        Text(if (chat?.working == true) "Say something to add" else "Ask for a change", color = ink.quiet, fontSize = 17.sp, lineHeight = 23.sp)
        Row(Modifier.padding(top = 8.dp).offset(x = (-9).dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(36.dp), contentAlignment = Alignment.Center) { Sign(S.Plus, tint = ink.muted, size = 19.dp) }
            chat?.option("model")?.let { model ->
                Text(model.shown, Modifier.padding(horizontal = 9.dp), color = ink.muted, fontSize = 14.5.sp, fontWeight = FontWeight.Medium)
                chat.option("effort")?.let { Text(it.shown, Modifier.offset(x = (-6).dp), color = ink.quiet, fontSize = 14.5.sp) }
            }
            chat?.option("mode")?.let { Text(it.shown, Modifier.padding(horizontal = 9.dp), color = ink.muted, fontSize = 14.5.sp, fontWeight = FontWeight.Medium) }
            Spacer(Modifier.weight(1f))
            Box(Modifier.size(38.dp).clip(CircleShape).background(ink.text.copy(alpha = if (chat?.working == true) 1f else .28f)),
                contentAlignment = Alignment.Center) {
                if (chat?.working == true) Box(Modifier.size(13.dp).clip(RoundedCornerShape(3.5.dp)).background(ink.base))
                else Glyph(G.ArrowUp, tint = ink.base, size = 18.dp)
            }
        }
    }
}
