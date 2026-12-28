package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import org.json.JSONObject

/** What a search came upon, as its computer counted it (0.52): places in files, or files alone; [more] where it stopped before the end. */
internal data class SearchFound(val count: Int, val files: Boolean, val more: Boolean) {
    @Composable
    fun said(): String = if (more) t(if (files) R.string.found_files_more else R.string.found_results_more, count)
        else pluralStringResource(if (files) R.plurals.chat_files else R.plurals.chat_results, count, count)

    companion object {
        fun of(step: JSONObject): SearchFound? {
            val found = step.optJSONObject("found") ?: return null
            fun count(name: String) = (found.opt(name) as? Number)?.toLong()?.takeIf { it >= 0 }?.coerceAtMost(999_999)?.toInt()
            val hits = count("hits")
            return SearchFound(hits ?: count("files") ?: return null, hits == null, found.opt("more") == true)
        }
    }
}

/** What an agent changed in its list of what is to be done (0.52), and how much of that is done. */
internal data class ListStep(val done: Int, val of: Int, val changed: List<Pair<String, String>>, val more: Int) {
    companion object {
        fun of(step: JSONObject): ListStep? {
            val list = step.optJSONObject("list") ?: return null
            fun count(name: String) = (list.opt(name) as? Number)?.toLong()?.coerceIn(0, 9_999)?.toInt() ?: 0
            val changed = list.optJSONArray("changed")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()
                .mapNotNull { one -> one.optString("text").trim().ifEmpty { null }?.let { one.optString("how") to it } }
            return ListStep(count("done"), count("of"), changed, count("more"))
        }

        /** What became of one: the word before it; none for a word of a later computer. */
        fun word(how: String): Int? = when (how) {
            "done" -> R.string.todo_done
            "doing" -> R.string.todo_doing
            "added" -> R.string.todo_added
            "next" -> R.string.todo_next
            "renamed" -> R.string.todo_renamed
            "removed" -> R.string.todo_removed
            else -> null
        }
    }
}

/** Under an opened step that changed the list: each that changed, in a line. */
@Composable
internal fun ListChanges(item: ChatItem) {
    val list = remember(item) { ListStep.of(item.json) } ?: return
    if (list.changed.isEmpty()) return
    Column(Modifier.padding(start = Work.words, bottom = 10.dp).testTag("step-list-${item.id}")) {
        for ((how, text) in list.changed) {
            val word = ListStep.word(how)
            val words = visible(text, breaks = false)
            NameText(if (word == null) words else t(word, words), Modifier.padding(vertical = 3.dp), color = ink.muted, style = Type.second)
        }
        if (list.more > 0) NameText(t(R.string.todo_more, list.more), Modifier.padding(vertical = 3.dp), color = ink.muted, style = Type.second)
    }
}

/** Under the step that changed what an agent keeps in mind: the line it wrote, where it is one. */
@Composable
internal fun MemoryNote(item: ChatItem, memory: JSONObject) {
    if (item.state != "done") return
    val line = memory.optString("line").trim()
    WorkNote(if (line.isEmpty()) t(R.string.memory_changed) else t(R.string.memory_line, visible(line, breaks = false)), ink.muted, Modifier.testTag("step-memory-${item.id}"))
}
