package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateMapOf
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** A file that an answer names in plain words, as the program of the chat found it there (0.48): the [words] as they stand in it, the whole [path], and where a
 * press on them leads. */
internal data class LinkedFile(val words: String, val path: String, val target: String) {
    companion object {
        fun of(told: JSONObject): LinkedFile? {
            val words = told.optString("words").ifEmpty { return null }
            val path = told.optString("path").takeIf { it.startsWith('/') } ?: return null
            return LinkedFile(words, path, "$path#L${told.optInt("line", 1)}")
        }

        /** Whether words may begin or end [at] a place of a text, and are no part of a longer one. The rule is the program's, `begins_at` and `ends_at` in
         * chat/paths.rs. */
        private fun begins(text: String, at: Int) = at == 0 || text[at - 1].let { it.isWhitespace() || it in "([{<>'\"“‘«„,;=*|—–" }

        /** Before a full stop only where the sentence ends with that. */
        private fun ends(text: String, at: Int): Boolean {
            fun closes(at: Int) = at >= text.length || text[at].let { it.isWhitespace() || it in "()[]{}<>'\"’”»“,;:!?…*|—–。，、；：！？" }
            return closes(at) || text[at] == '.' && (closes(at + 1) || text[at + 1] == '.')
        }

        /** Where the words of [files] stand in a text, in its order; of two that fit at one place the longer. */
        private fun places(text: String, files: List<LinkedFile>): List<Pair<IntRange, String>> {
            val found = ArrayList<Pair<IntRange, String>>()
            for (file in files) {
                var at = text.indexOf(file.words)
                while (at >= 0) {
                    val end = at + file.words.length
                    val whole = begins(text, at) && ends(text, end)
                    if (whole) found += (at until end) to file.target
                    at = text.indexOf(file.words, if (whole) end else at + 1)
                }
            }
            found.sortWith(compareBy({ it.first.first }, { -it.first.last }))
            var from = 0
            return found.filter { (place, _) -> (place.first >= from).also { if (it) from = place.last + 1 } }
        }

        /** The parts of [span]: the words of a file each as one of its own, a link to that. Code and a link stay whole. */
        private fun parts(span: MdSpan, files: List<LinkedFile>): List<MdSpan> {
            if (span.code || span.link != null || span.formula != null || '/' !in span.text) return listOf(span)
            var from = 0
            return buildList {
                for ((place, target) in places(span.text, files)) {
                    if (from < place.first) add(span.copy(text = span.text.substring(from, place.first)))
                    add(span.copy(text = span.text.substring(place), link = target))
                    from = place.last + 1
                }
                if (from == 0) add(span) else if (from < span.text.length) add(span.copy(text = span.text.substring(from)))
            }
        }

        /** The same [blocks] with a link at each place where plain words name one of [files]. */
        fun linking(blocks: List<MdBlock>, files: List<LinkedFile>): List<MdBlock> {
            if (files.isEmpty()) return blocks
            fun all(spans: List<MdSpan>) = spans.flatMap { parts(it, files) }
            return blocks.map { block ->
                when (block) {
                    is MdBlock.Paragraph -> MdBlock.Paragraph(all(block.spans))
                    is MdBlock.Heading -> block.copy(spans = all(block.spans))
                    is MdBlock.Quote -> MdBlock.Quote(linking(block.blocks, files))
                    is MdBlock.Listing -> block.copy(items = block.items.map { it.copy(blocks = linking(it.blocks, files)) })
                    is MdBlock.Table -> block.copy(head = block.head.map(::all), rows = block.rows.map { row -> row.map(::all) })
                    is MdBlock.Code, is MdBlock.Formula, MdBlock.Rule, is MdBlock.Page -> block
                }
            }
        }
    }
}

/** The files that a conversation's answers name in plain words, which are links there as those that they name as code are. Its program is asked for them as an answer
 * comes near to what is in sight: once, again where it is told anew, and once more when its turn is over, as a file may have been made meanwhile. */
internal class ChatLinked(private val line: ChatLine, private val scope: CoroutineScope) {
    /** What an answer was as it was asked for. */
    private data class Asked(val text: String, val over: Boolean)

    private val files = mutableStateMapOf<String, List<LinkedFile>>()
    private val asked = HashMap<String, Asked>()
    private var near = emptyList<Pair<String, Asked>>()
    /** One question at a time. */
    private var asking: Job? = null

    /** Those of an answer that a press opens from [here]. */
    fun of(answer: String, here: CodeFiles?): List<LinkedFile> = if (here == null) emptyList() else files[answer].orEmpty().filter { here.holds(ChatLink(it.path, null)) }

    /** These [answers] are near to what is in sight; [running]: the turn at work. None are while the chat is not in front: then nothing is asked. */
    fun near(answers: List<ChatItem>, running: String?) {
        near = answers.filter { !it.open }.map { it.id to Asked(it.text, it.turn == null || it.turn != running) }
        ask()
    }

    private fun ask() {
        if (asking != null || line.hello?.paths != true || !line.ready) return
        val of = ArrayList<String>()
        for ((id, now) in near) {
            if (of.size == MOST) break
            if (asked.put(id, now) == now) continue
            if ('/' in now.text) of += id else files.remove(id)
        }
        if (of.isEmpty()) return
        asking = scope.launch {
            // What it does not know stays words.
            val told = try { line.ask(JSONObject().put("do", "paths").put("of", JSONArray(of))).optJSONObject("paths") } catch (_: ChatRefusal) { null }
            for (id in of) files[id] = told?.optJSONArray(id).objects().mapNotNull(LinkedFile::of)
            asking = null
            ask()
        }
    }

    /** Another numbering of its items began: the ids may be those of others. */
    fun forget() {
        asking?.cancel()
        asking = null
        asked.clear()
        near = emptyList()
        files.clear()
    }

    private companion object {
        /** How many answers one question may be for. */
        const val MOST = 40
    }
}
