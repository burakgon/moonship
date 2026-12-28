package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.More

/** [content] sends what is written while the agent works; held down it opens all ways there are, each with what becomes of the words by it: into the turn, after it, or in its place. */
@Composable
internal fun SendingWays(says: Saying, does: ChatDoes, modifier: Modifier = Modifier, content: @Composable (More?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    // What a turn that is over by then had is no way any more.
    val there = says.restarts
    val name = t(R.string.send_ways)
    Box(modifier) {
        content(if (there) More(name) { open = true } else null)
        MenuPopup(open && there, { open = false }) {
            group {
                if (says.both) item(t(R.string.foot_send_now), G.ArrowUp, "way-now", t(R.string.send_now_note)) { does.send(now = true) }
                if (says.queues) item(t(R.string.foot_queue), G.Clock3, "way-queue", t(R.string.send_queue_note)) { does.send(now = false, after = true) }
                item(t(R.string.send_stop), G.CircleStop, "way-stop", t(R.string.send_stop_note), onClick = does::stopAndSend)
            }
        }
    }
}
