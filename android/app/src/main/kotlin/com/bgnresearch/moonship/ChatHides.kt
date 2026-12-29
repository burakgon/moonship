package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type

/** A kind of row that no chat is to show (0.54), as the window's. Never hidden is what was said, what asks or failed, what runs, sub-agents and pull requests. [word]: how it is kept. */
internal enum class RowKind(val word: String, @param:StringRes val named: Int, @param:StringRes val hide: Int) {
    Thoughts("thoughts", R.string.kind_thoughts, R.string.hide_thoughts),
    Reads("reads", R.string.kind_reads, R.string.hide_reads),
    Searches("searches", R.string.kind_searches, R.string.hide_searches),
    Edits("edits", R.string.kind_edits, R.string.hide_edits),
    Commands("commands", R.string.kind_commands, R.string.hide_commands),
    Web("web", R.string.kind_web, R.string.hide_web),
    Tools("tools", R.string.kind_tools, R.string.hide_tools),
    /** The files a finished turn changed, and what ran in it, under its answer. */
    Files("files", R.string.kind_files, R.string.hide_files),
    Ran("ran", R.string.kind_ran, R.string.hide_ran);

    companion object {
        /** Of a step or a thought. */
        fun of(item: ChatItem): RowKind? = when (item.kind) {
            "thought" -> Thoughts
            "step" -> when (item.json.optString("verb")) {
                "read" -> Reads
                "search" -> Searches
                "edit" -> Edits
                "run" -> Commands
                "fetch" -> Web
                "tool" -> Tools
                else -> null
            }
            else -> null
        }

        private fun words(kept: String) = kept.split(' ', ',').filter { it.isNotEmpty() && it != "none" }

        /** Those that are [kept] as hidden. */
        fun all(kept: String): Set<RowKind> = words(kept).toSet().let { words -> entries.filterTo(LinkedHashSet()) { it.word in words } }

        /** What is kept once this [kind] is [hidden] or not: a word of a newer Moonship stays as it is. */
        fun kept(before: String, kind: RowKind, hidden: Boolean): String {
            val kinds = all(before).let { if (hidden) it + kind else it - kind }
            val others = words(before).filter { word -> entries.none { it.word == word } }
            return (entries.filter { it in kinds }.map { it.word } + others.distinct()).joinToString(" ").ifEmpty { "none" }
        }
    }
}

/** How much of the work a chat shows (0.29, as the window's "Chats show"): so much of its [steps], and none of the kinds that it [hides]. */
internal data class Shows(val steps: String, val hides: Set<RowKind> = emptySet()) {
    val everything: Boolean get() = steps == "everything"
    /** A run of steps that went well folds into one line; what failed, still runs or asks stays. */
    val wrong: Boolean get() = steps == "hide"
    /** Of a turn only what it said last (0.54); what somebody was led to shows all the same. */
    val last: Boolean get() = steps == "last-answers"
    /** What the person and the agent said, and nothing that was done; a step opened from the strip still shows. */
    val said: Boolean get() = steps == "messages" || last

    companion object {
        val EVERYTHING = Shows("everything")
        val HIDE = Shows("hide")
        val MESSAGES = Shows("messages")
        val ANSWERS = Shows("last-answers")
    }
}

/** The kind of a step or a thought that can go from sight: it ended well, and is of the turn itself. */
internal fun hideable(item: ChatItem): RowKind? = if (item.within != null || item.turn == null || item.open || item.state == "doing" || wentWrong(item)) null else RowKind.of(item)

/** Whether nothing is said any more of what [ran] in a turn: never where something is wrong with it, or runs. */
internal fun Shows.hidesRan(ran: ChatItem): Boolean = RowKind.Ran in hides && ran.json.optJSONObject("ran")?.optString("line").orEmpty() in setOf("", "none", "passed")

/** What stands for what is hidden in a part of a conversation, which begins with the turn or the message [id], among what is open. */
internal fun hiddenKey(id: String) = "hidden:$id"

/** At the end of a turn's steps: how many of them are of a kind that no chat shows. A press shows them in it. */
@Composable
internal fun HiddenRow(room: ChatRoom, row: ChatRow.Hidden) =
    FoldLine(pluralStringResource(R.plurals.steps_hidden, row.items.size, row.items.size), row.open, Modifier.testTag("hidden-${row.id}"), among = true) {
        room.opens(hiddenKey(row.id), !row.open, row.key)
    }

/** In the menu of a row: none of its [kind] any more, in any chat. */
internal fun MenuGroup.hides(kind: RowKind, words: String, settings: Preferences) = item(words, G.EyeOff, "chat-hide-${kind.word}") { settings.hides(kind, true) }

/** The menu of a row that has nothing else to offer. */
@Composable
internal fun HideMenu(kind: RowKind, open: Boolean, dismiss: () -> Unit) {
    if (!open) return
    val settings = prefs
    MenuPopup(true, dismiss) { group { hides(kind, t(kind.hide), settings) } }
}

/** What no chat on this phone shows, and the way back. */
@Composable
internal fun HiddenKinds() {
    val settings = prefs
    Column {
        AboutTitle(t(R.string.hidden_in_chats), "chat-hides")
        for (kind in RowKind.entries) if (kind in settings.shows.hides) RuledRow {
            val name = t(kind.named)
            NameText(name, Modifier.weight(1f).padding(end = com.bgnresearch.moonship.kit.Measure.gap), style = Type.body)
            WordAction(t(R.string.show_again), "chat-shows-${kind.word}", of = name) { settings.hides(kind, false) }
        }
    }
}
