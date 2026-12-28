package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import org.json.JSONArray
import org.json.JSONObject

/** A part of a workflow (0.53): how many sub-agents it has, how many of them are done and how many failed, and the first of them. */
internal data class FlowPart(val name: String, val had: Int, val done: Int, val failed: Int, val members: List<Member>) {
    data class Member(val id: String, val what: String, val state: String, val began: Long?, val ms: Long?)

    companion object {
        /** The parts of the workflow that a step ran, in the order they began; none where it ran none. */
        fun of(step: JSONObject): List<FlowPart> = step.optJSONObject("agent")?.optJSONArray("flow").all().map { part ->
            FlowPart(part.optString("name"), part.optInt("had").coerceAtLeast(0), part.optInt("done").coerceAtLeast(0), part.optInt("failed").coerceAtLeast(0), part.optJSONArray("members").all().map {
                Member(it.optString("id"), it.optString("what"), it.optString("state"), it.optLong("began").takeIf { at -> at > 0 }, it.optLong("ms").takeIf { ms -> ms > 0 })
            })
        }

        private fun JSONArray?.all(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull(::optJSONObject)
    }
}

/** The parts of a workflow under its step, each with how far it is, and its [members] where they do not stand there themselves. */
@Composable
internal fun FlowBody(room: ChatRoom, id: String, parts: List<FlowPart>, members: Boolean, open: (String) -> Unit = {}) =
    Column(Modifier.fillMaxWidth().padding(start = Work.words, bottom = 10.dp).testTag("flow-$id"), Arrangement.spacedBy(6.dp)) {
        for (part in parts) {
            Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(8.dp)) {
                Text(visible(part.name, breaks = false), Modifier.weight(1f).alignByBaseline(), color = ink.text, style = Type.second.copy(fontWeight = FontWeight.Medium), maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (part.failed > 0) Count(t(R.string.ran_end_failed_some, part.failed), ink.danger, Modifier.alignByBaseline())
                Count(t(R.string.flow_done, part.done, part.had), ink.muted, Modifier.alignByBaseline())
            }
            if (members) for (one in part.members) Row(Modifier.fillMaxWidth().clickable(enabled = one.id.isNotEmpty(), role = Role.Button) { open(one.id) }
                .testTag("flow-member-${one.id}").semantics(mergeDescendants = true) {}.padding(vertical = 5.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                val size = 14.dp.grown()
                when (one.state) {
                    "doing" -> TurningRing(size = size, still = prefs.reduceMotion || !room.knows)
                    "failed" -> Glyph(G.CircleX, tint = ink.danger, size = size)
                    "stopped" -> Glyph(G.CircleStop, tint = ink.muted, size = size)
                    else -> StatusGlyph(Status.Done, size = size, silent = true)
                }
                Text(visible(one.what, breaks = false), Modifier.weight(1f), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (one.state == "failed") Count(t(R.string.chat_failed), ink.danger)
                else if (one.state == "stopped") Count(t(R.string.chat_stopped), ink.muted)
                else if (one.state == "doing") Since(room, one.began)
                else if (one.ms != null) Count(duration(one.ms), ink.muted)
            }
        }
    }
