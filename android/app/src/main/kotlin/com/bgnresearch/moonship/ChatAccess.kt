package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatState

/** What the agent may do, in the same words for every agent (0.29, talk/access.rs): Ask First, Accept Edits, Auto and Full
 * Access, only those it has, each with its line; Plan First a switch beside them. None where its modes say no access. */
internal class Access(
    /** The mode's choices of an access kind, in Moonship's order: id, kind, its line. */
    val choices: List<Triple<String, String, String?>>,
    /** The kind held now, planning or not: what Plan First goes back to. */
    val current: String?,
    /** In the chip: the kind's words, else the mode's own. */
    val shown: String,
    /** Plan First: its choice's id, whether it is on, and the choice it goes back to. */
    val plan: Triple<String, Boolean, String>?,
    val locked: Boolean,
) {
    companion object {
        val KINDS = listOf("ask", "edits", "auto", "full")

        fun of(state: ChatState?): Access? {
            val mode = state?.option("mode") ?: return null
            val choices = mode.choices.mapNotNull { choice -> choice.access?.let { Triple(choice.id, it, choice.about) } }
                .sortedBy { KINDS.indexOf(it.second) }
            val plan = mode.choices.firstOrNull { it.plan }
            if (choices.isEmpty() && plan == null) return null
            val planning = plan != null && plan.id == mode.value
            val held = if (planning) mode.before?.takeIf { it.isNotEmpty() } ?: choices.firstOrNull()?.first.orEmpty() else mode.value
            val current = choices.firstOrNull { it.first == held }?.second
            val shown = when {
                current != null -> ""
                planning -> mode.choices.firstOrNull { it.id == held }?.name.orEmpty()
                else -> mode.shown
            }
            val back = if (held.isEmpty() || held == mode.value) choices.firstOrNull()?.first ?: "default" else held
            return Access(choices, current, shown, plan?.let { Triple(it.id, planning, back) }, mode.locked)
        }

        fun words(kind: String) = when (kind) {
            "ask" -> R.string.access_ask
            "edits" -> R.string.access_edits
            "auto" -> R.string.access_auto
            else -> R.string.access_full
        }
    }
}

/** The colour of what the agent may do: plain where it asks, amber where it edits or decides alone, red with full access. */
@Composable
internal fun accessInk(kind: String?): Color = when (kind) {
    "full" -> ink.danger
    "auto", "edits" -> ink.warning
    else -> ink.good
}

/** The chip's words: the kind in Moonship's words, else the mode's own. */
@Composable
internal fun Access.name(): String = current?.let { t(Access.words(it)) } ?: said(shown)

@Composable
internal fun AccessDot(kind: String?, modifier: Modifier = Modifier) {
    Box(modifier.size(9.dp).clip(CircleShape).background(accessInk(kind)))
}

/** The four in the options' sheet, each with its line, and Plan First as a switch. Full Access asks once before it holds. */
@Composable
internal fun AccessSection(room: ChatRoom, access: Access, close: () -> Unit) {
    var asking by remember { mutableStateOf<String?>(null) }
    Text(t(R.string.access_title), Modifier.padding(start = 20.dp, top = 14.dp, bottom = 4.dp), color = ink.muted, fontSize = 13.sp,
        fontWeight = FontWeight.SemiBold)
    for ((id, kind, about) in access.choices) {
        val chosen = kind == access.current
        Row(Modifier.fillMaxWidth().clickable(enabled = !access.locked && !chosen, role = Role.RadioButton) {
            if (kind == "full") asking = id else {
                // Planning goes on with what it goes back to changed.
                room.option("mode", id)
                close()
            }
        }.padding(horizontal = 20.dp, vertical = 10.dp).testTag("access-$kind"), verticalAlignment = Alignment.CenterVertically) {
            AccessDot(kind)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(t(Access.words(kind)), color = if (access.locked && !chosen) ink.quiet else ink.text, fontSize = 16.sp)
                Text(about?.let { said(it) } ?: t(accessLine(kind)), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
            }
            if (chosen) Glyph(G.Check, tint = ink.text, size = 18.dp)
        }
    }
    access.plan?.let { (plan, on, back) ->
        Row(Modifier.fillMaxWidth().clickable(enabled = !access.locked, role = Role.Switch) {
            room.option("mode", if (on) back else plan)
        }.padding(horizontal = 20.dp, vertical = 8.dp).testTag("access-plan"), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(t(R.string.access_plan), color = ink.text, fontSize = 16.sp)
                Text(t(R.string.access_plan_line), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
            }
            Switch(on, { room.option("mode", if (on) back else plan) }, enabled = !access.locked,
                colors = SwitchDefaults.colors(checkedTrackColor = ink.tint))
        }
    }
    if (access.locked) Text(t(R.string.chat_locked), Modifier.padding(horizontal = 20.dp), color = ink.quiet, fontSize = 13.sp)
    asking?.let { id ->
        val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
        Confirm(t(R.string.access_full_title), t(R.string.access_full_body, name), t(R.string.access_full_give), { asking = null }, danger = true) {
            asking = null
            room.option("mode", id)
            close()
        }
    }
}

/** A kind's line where the agent gives none. */
internal fun accessLine(kind: String) = when (kind) {
    "ask" -> R.string.access_ask_line
    "edits" -> R.string.access_edits_line
    "auto" -> R.string.access_auto_line
    else -> R.string.access_full_line
}
