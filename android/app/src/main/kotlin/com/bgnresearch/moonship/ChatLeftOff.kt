package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Type

/** Words a person reads in the chat itself: said by the agent, to it, or a note. No step is, no message that still waits, and nothing that a sub-agent says. */
internal val ChatItem.says: Boolean get() = within == null && when (kind) {
    "text", "note" -> text.isNotBlank()
    "user" -> state != "waiting"
    else -> false
}

/** A message of the person's own, wherever they wrote it. */
internal val ChatItem.own: Boolean get() = theirs && says

/** The same, also while it waits. */
private val ChatItem.theirs: Boolean
    get() = kind == "user" && within == null && json.optJSONObject("task") == null && (json.opt("by") as? String).let { it.isNullOrEmpty() || it == "Terminal" }

/** One of these that waits to go or to be read: it goes on by itself, to after what is said until then. */
private val ChatItem.stillWaits: Boolean get() = theirs && (state == "waiting" || json.opt("unread") == true)

/** The last words of a chat as it was looked at, how [long] they were then, and what the last few messages and answers up to there [said]: by these the place is
 * found again once the chat's program counts its items anew. The person's messages that [waited] then are no words that came later. */
internal data class LeftPlace(val id: String, val long: Int, val said: List<String>, val waited: Set<String>) {
    /** Where it is among [items] now; nowhere where it is older than those. */
    fun find(items: List<ChatItem>): Int? {
        items.indexOfLast { it.id == id }.let { if (it >= 0) return it }
        val all = items.mapIndexedNotNull { at, item -> words(item)?.let { at to it } }
        return (all.size downTo 1).firstOrNull { n ->
            val alike = (1..minOf(n, said.size)).takeWhile { all[n - it].second == said[said.size - it] }.size
            alike > 0 && alike == said.size || alike > 1 && alike == n
        }?.let { all[it - 1].first }
    }

    /** Whether its words went on since. */
    private fun grew(item: ChatItem) = item.id == id && item.text.length > long

    /** Whether the person wrote [item] since. */
    fun wrote(item: ChatItem) = item.own && item.id !in waited

    /** The words the line stands after, for one who saw all up to here: these, or those they wrote elsewhere since. None where nobody said more. */
    fun seen(items: List<ChatItem>): LeftPlace? {
        val here = find(items) ?: -1
        val at = maxOf(here, items.indexOfLast(::wrote))
        val now = copy(waited = waited + waiting(items))
        return when {
            // Older than all that is held: a page may bring it yet.
            at < 0 -> now.takeIf { items.any { it.says } }
            here == at && grew(items[at]) -> now
            else -> at(items, at, waited).takeIf { items.subList(at + 1, items.size).any { it.says && !it.own } }
        }
    }

    /** Before which of these [rows], in the order of the conversation, the line stands: the first after its words and what is under them, the line of their turn
     * where they folded into that, or they themselves where they went on. No message of the person's own is new to them. */
    fun over(rows: List<ChatRow>, items: List<ChatItem>): Int? {
        val item = items[find(items) ?: return null]
        val own = rows.indexOfLast { it is ChatRow.Said && it.item.id == item.id || it is ChatRow.Words && it.item.id == item.id || it is ChatRow.Note && it.item.id == item.id }
        if (own >= 0 && grew(item)) return own
        var from = if (own >= 0) own + 1 else rows.indexOfFirst { it.key == "f" + item.turn }
        if (from < 0) from = rows.indexOfFirst { it.at > item.at }
        if (from < 0) return null
        // What it left running in the background is over the buttons of its answer.
        if (own >= 0) (from until rows.size).firstOrNull { rows[it] !is ChatRow.Step }?.let { if (rows[it] is ChatRow.Foot) from = it }
        return (from until rows.size).firstOrNull { val row = rows[it]; !(row is ChatRow.Foot || row is ChatRow.Lost || row is ChatRow.Said && row.item.own) }
    }

    companion object {
        /** By how many of the last messages and answers a place is found. */
        private const val KNOWN_BY = 3

        /** How a message or an answer is known again: by how it begins. None of anything else. */
        private fun words(item: ChatItem) = if (item.kind == "note" || !item.says) null else item.kind + " " + item.text.trimStart().take(200)

        fun at(items: List<ChatItem>, at: Int, waited: Set<String> = emptySet()) =
            LeftPlace(items[at].id, items[at].text.length, (at downTo 0).asSequence().mapNotNull { words(items[it]) }.take(KNOWN_BY).toList().asReversed(), waited + waiting(items))

        private fun waiting(items: List<ChatItem>) = items.filter { it.stillWaits }.map { it.id }

        /** Where the last words of a chat are. One that is not read yet stands after answers that come before it is. */
        fun last(items: List<ChatItem>) = items.indexOfLast { it.says && !it.stillWaits }.takeIf { it >= 0 }?.let { at(items, it) }
    }
}

/** Where a person left off in a chat: a line, "New", over what was said while the app was away, or the chat not in sight. It stays as they look away again, and goes
 * as they write or answer. */
internal class ChatLeftOff(private val now: () -> Long = SystemClock::elapsedRealtime) {
    /** The words that the line stands after. */
    var after by mutableStateOf<LeftPlace?>(null)
        private set
    private var looks = false
    /** The last words there were as somebody looked away. */
    private var left: LeftPlace? = null
    /** Somebody looks again, and what came meanwhile is not known yet. */
    private var back = false
    /** The app was away: the connection may have ended with it, which is known a moment after both are back. Until then it is not said that nothing came. */
    private var slept = false
    private var until: Long? = null

    /** Nobody looks at the chat any more; [sleeps]: the app is away. */
    fun leaves(items: List<ChatItem>, sleeps: Boolean) {
        if (looks && !back) {
            left = LeftPlace.last(items)
            slept = false
        }
        // Gone again before it was known what came: that is new still.
        looks = false
        back = false
        slept = slept || sleeps
    }

    fun comes(items: List<ChatItem>, ready: Boolean) {
        if (looks) return
        looks = true
        back = true
        until = null
        told(items, ready)
    }

    /** These [items] are what this phone kept of the chat as the app ended: what came since then is new to them. */
    fun kept(items: List<ChatItem>) {
        if (looks && !back || left != null) return
        left = LeftPlace.last(items)
        // That its computer tells all that came is known at once: no connection stood that could have ended meanwhile.
        slept = false
    }

    /** The chat has these [items], and all that came is among them once it is [ready]. */
    fun told(items: List<ChatItem>, ready: Boolean) {
        if (!looks) return
        after?.let { place ->
            val at = place.find(items) ?: return@let
            // Written meanwhile in its Terminal, or on another device.
            if (items.subList(at + 1, items.size).any(place::wrote)) after = null else if (items[at].id != place.id) after = LeftPlace.at(items, at, place.waited)
        }
        if (!back) return
        if (!ready) {
            until = null
            return
        }
        // Past the moment that was waited for, the person saw it come.
        if (until.let { it == null || now() < it }) {
            val seen = left?.seen(items)
            if (seen != null) after = seen else if (left != null && slept) {
                // Where nothing came, a line from before stays.
                until = until ?: (now() + LATE)
                return
            }
        }
        left = null
        back = false
        slept = false
    }

    /** Whether it matters here that one of these has more words now. */
    fun waits(ids: Set<String>) = back || after?.id in ids

    /** The person wrote or answered here: they have read what is there. */
    fun reads() { after = null }

    /** Another conversation stands in this one's place. */
    fun forget() {
        after = null
        left = null
        back = false
    }

    companion object { const val LATE = 3_000L }
}

/** Over the first thing that was said while the person was away. */
@Composable
internal fun NewLine() = Row(Modifier.fillMaxWidth().padding(vertical = 10.dp).heightIn(min = 20.dp).testTag("chat-new"),
    horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
    val line = @Composable { Box(Modifier.weight(1f).height(1.dp).background(ink.tint.copy(alpha = .5f))) }
    line()
    Text(t(R.string.chat_new), color = ink.tint, style = Type.small, fontWeight = FontWeight.SemiBold)
    line()
}
