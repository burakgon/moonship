package com.bgnresearch.moonship

import androidx.compose.runtime.Immutable

/** A stretch of a text of an answer: the text by its [path], as [ChatPiece] has it. */
@Immutable
internal data class AloudPlace(val path: List<Int>, val from: Int, val to: Int)

/** What is said of an answer that is read aloud, and where each word of it was written: its words as they are shown, a file by its name and its line, an address by what it leads to, a table row by
 * row, and of code how long it is. A voice is given the sentences of [parts], each with its language; the word it says is lit where [written] finds it, and a press on a word reads on from where
 * [saidFrom] finds that.
 *
 * The rules, and the cases of the tests, are those of `crates/moonship/src/chat/aloud.rs`, most of them T3 Code's `readAloud.ts` under the MIT License: see LICENSE-T3CODE. */
@Immutable
internal class AloudSpeech private constructor(
    /** A line for each heading, paragraph, item and row, which ends as a sentence does: a voice reads the end of a line as a blank. */
    val text: String,
    /** Where its letters were written, stretch by stretch, but those of the words that are only said, as the "line" before a number is. */
    private val runs: List<Run>,
    val blocks: List<Said>,
    /** The language of most of it. */
    val language: String?,
) {
    /** A heading, a paragraph, a row or a block of code: [from] where [to] where it is said, and the texts it was written in. */
    class Said(val from: Int, val to: Int, val paths: List<List<Int>>)

    /** A stretch of what is said, [at] a place, [long]. [same]: letter for letter as it was written; else all of it stands for all of that, as a key's name does for its sign. */
    private class Run(val at: Int, var long: Int, val path: List<Int>, val from: Int, var to: Int, var same: Boolean)

    /** A sentence of what is said, for a voice of its language, as voices are asked for it, "tr"; none where nothing tells. */
    data class Part(val from: Int, val to: Int, val language: String?)

    val empty get() = blocks.isEmpty()

    /** Where what is said there was written: nowhere for words that are only said. */
    fun written(from: Int, to: Int): List<AloudPlace> {
        val all = ArrayList<AloudPlace>()
        for (at in first(from) until runs.size) {
            val run = runs[at]
            if (run.at >= to) break
            val place = if (!run.same) AloudPlace(run.path, run.from, run.to)
                else AloudPlace(run.path, run.from + maxOf(0, from - run.at), run.to - maxOf(0, run.at + run.long - to))
            val last = all.lastOrNull()
            if (last?.path == place.path) all[all.lastIndex] = AloudPlace(place.path, minOf(last.from, place.from), maxOf(last.to, place.to)) else all += place
        }
        return all
    }

    /** The first run that ends after [at]. */
    private fun first(at: Int): Int {
        var low = 0
        var high = runs.size
        while (low < high) {
            val middle = (low + high) / 2
            if (runs[middle].at + runs[middle].long <= at) low = middle + 1 else high = middle
        }
        return low
    }

    fun blockAt(at: Int): Said? = blocks.firstOrNull { it.to > at }?.takeIf { it.from <= at }

    /** Where what was written at a place of a text is said, or what comes next in its block: the word there, or all that is said of the block where none of its words was written there or after. */
    fun saidFrom(path: List<Int>, offset: Int): Int? {
        val block = blocks.firstOrNull { path in it.paths } ?: return null
        val order = block.paths.indexOf(path)
        val of = runs.filter { it.at >= block.from && it.at < block.to }
        val run = of.filter { it.path == path && it.to > offset }.minByOrNull { maxOf(it.from, offset) } ?: of.firstOrNull { block.paths.indexOf(it.path) > order }
        if (run == null) return block.from
        val said = if (run.same && run.path == path) run.at + maxOf(0, offset - run.from) else run.at
        return maxOf(AloudSentences.wordAt(text, said).first, block.from)
    }

    /** The sentences that are left to say [from] a place on, which may be within the first of them: each of one line and in one language, and in pieces where it is longer than a voice takes. */
    fun parts(from: Int = 0): List<Part> = buildList {
        var began = 0
        for (line in text.split('\n')) {
            var last = began
            for (end in AloudSentences.ends(line)) {
                // After "e.g." the sentence goes on.
                if (end < line.length && line[end].isLowerCase()) continue
                val sentence = text.substring(last, began + end).trimEnd()
                val begins = maxOf(last, from)
                val ends = last + sentence.length
                last = began + end
                if (begins >= ends) continue
                val own = AloudLanguages.ofSentence(sentence, language)
                for (piece in AloudSentences.split(text.substring(begins, ends), PART)) add(Part(begins + piece.first, begins + piece.last + 1, own))
            }
            began += line.length + 1
        }
    }

    companion object {
        /** The most letters a voice is given at once. */
        private const val PART = 3_500
        /** A line of an answer this long was broken only because it was full. */
        private const val FULL = 60
        /** The marks a voice rests at, before which no blank stands that was put in. */
        private const val RESTS = ",.;:!?…"
        /** A letter that is only said is in none of the texts. */
        private val NOWHERE = emptyList<Int>()

        /** What is said of an answer that reads as these [blocks], and is whole. */
        fun of(blocks: List<MdBlock>): AloudSpeech {
            val language = AloudLanguages.of(buildString { prose(blocks, this) })
            return Telling(AloudWords.of(language)).also { it.blocks(blocks, NOWHERE) }.told(language)
        }

        /** The words of an answer that tell its language: all but code. */
        private fun prose(blocks: List<MdBlock>, out: StringBuilder) {
            fun prose(spans: List<MdSpan>) {
                for (span in spans) if (!span.code && span.formula == null) out.append(span.text)
                out.append('\n')
            }
            for (block in blocks) when (block) {
                is MdBlock.Paragraph -> prose(block.spans)
                is MdBlock.Heading -> prose(block.spans)
                is MdBlock.Table -> { block.head.forEach(::prose); block.rows.forEach { it.forEach(::prose) } }
                is MdBlock.Quote, is MdBlock.Callout, is MdBlock.Notes -> prose(block.inside.map { it.second }, out)
                is MdBlock.Folded -> { prose(block.title); prose(block.blocks, out) }
                is MdBlock.Listing -> block.items.forEach { prose(it.blocks, out) }
                is MdBlock.Code, is MdBlock.Formula, MdBlock.Rule, is MdBlock.Page, is MdBlock.Pictures -> Unit
            }
        }
    }

    /** A letter that is said, and where it was written: [to] is [from] where that is nowhere. */
    private class Letter(val c: Char, val path: List<Int>, val from: Int, val to: Int) {
        val onlySaid get() = from == to
        fun like(c: Char) = Letter(c, path, from, to)
    }

    private class Telling(private val words: AloudWords) {
        private val text = StringBuilder()
        private val runs = ArrayList<Run>()
        private val blocks = ArrayList<Said>()

        fun told(language: String?) = AloudSpeech(text.toString(), runs, blocks, language)

        fun blocks(all: List<MdBlock>, path: List<Int>): Unit = all.forEachIndexed { at, block ->
            val here = path + at
            when (block) {
                is MdBlock.Paragraph -> paragraph(block.spans, here)
                is MdBlock.Heading -> paragraph(block.spans, here)
                is MdBlock.Quote -> blocks(block.blocks, here)
                is MdBlock.Callout -> blocks(block.blocks, here)
                is MdBlock.Folded -> { paragraph(block.title, here + 0); if (block.open) blocks(block.blocks, here + 1) }
                is MdBlock.Notes -> block.notes.forEachIndexed { number, note -> blocks(note.blocks, here + number) }
                is MdBlock.Listing -> block.items.forEachIndexed { number, item -> blocks(item.blocks, here + number) }
                is MdBlock.Table -> (listOf(block.head) + block.rows).forEachIndexed { number, cells -> row(cells.take(block.head.size), here + number) }
                is MdBlock.Code -> code(block, here)
                is MdBlock.Formula -> tell(ArrayList<Letter>().also { formula(block.text, here, 0, block.written.length, it) }, listOf(here))
                MdBlock.Rule, is MdBlock.Page, is MdBlock.Pictures -> Unit
            }
        }

        private fun paragraph(spans: List<MdSpan>, path: List<Int>) = tell(unwrapped(spans(spans, path)), listOf(path))

        /** The cells of a row, one after the other. */
        private fun row(cells: List<List<MdSpan>>, path: List<Int>) {
            val said = ArrayList<Letter>()
            cells.forEachIndexed { column, cell ->
                val letters = spans(cell, path + column).dropWhile { it.c.isWhitespace() }.dropLastWhile { it.c.isWhitespace() }
                if (letters.isEmpty()) return@forEachIndexed
                if (said.isNotEmpty()) add(", ", said)
                said += letters
            }
            tell(said, cells.indices.map { path + it })
        }

        /** Code is not read out, letter by letter: only how much there is of it. */
        private fun code(block: MdBlock.Code, path: List<Int>) {
            val count = block.text.trimEnd().let { if (it.isEmpty()) 0 else it.count { c -> c == '\n' } + 1 }
            if (count == 0) return
            val said = if (block.lang == "mermaid") words.diagram else if (count == 1) words.lineOfCode else words.code.replace("{a}", count.toString())
            tell(said.map { Letter(it, path, 0, tabbed(block.text).length) }, listOf(path))
        }

        private fun spans(spans: List<MdSpan>, path: List<Int>): MutableList<Letter> {
            val out = ArrayList<Letter>()
            var at = 0
            var from = 0
            while (at < spans.size) {
                val first = spans[at]
                val begins = from
                var end = at
                // Those of one link, and plain words beside each other, are read as one.
                while (end < spans.size && (end == at || first.link != null && !first.note && spans[end].link == first.link && spans[end].picture == first.picture && spans[end].badge == first.badge || first.plain && spans[end].plain)) from += spans[end++].text.length
                val written = spans.subList(at, end).joinToString("") { it.text }
                val letters = written.mapIndexed { n, c -> Letter(c, path, begins + n, begins + n + 1) }
                at = end
                val tex = first.formula
                when {
                    first.picture || first.badge || first.note -> Unit
                    tex != null -> formula(tex, path, begins, begins + written.length, out)
                    first.link != null -> link(first.link, letters, out)
                    first.plain -> prose(letters, out)
                    else -> {
                        val blank = written.length - written.trimStart().length
                        val file = AloudNames.file(written.trim(), code = true)
                        if (file != null) file(file, letters.drop(blank), out) else keys(letters, out)
                    }
                }
            }
            return out
        }

        private val MdSpan.plain get() = link == null && !code && formula == null && !picture

        /** A formula that is a few plain letters is read, any other named. */
        private fun formula(tex: String, path: List<Int>, from: Int, to: Int, out: MutableList<Letter>) =
            padded(if (tex.length <= 12 && tex.all { it.isLetterOrDigit() || it in " =+-*/<>().,'" }) tex else words.formula, path, from, to, out)

        private fun link(to: String, label: List<Letter>, out: MutableList<Letter>) {
            val said = withoutPictures(label)
            val first = said.firstOrNull() ?: return
            val last = said.last()
            val written = said.string()
            val named = AloudNames.linked(written, to)
            when {
                AloudNames.bare(written, to) -> padded(AloudNames.address(to, words), first.path, first.from, last.to, out)
                named != null -> {
                    fun whole(words: String) = words.map { Letter(it, first.path, first.from, last.to) }
                    fileSaid(whole(named.first), named.second.map(::whole), out)
                }
                else -> keys(said, out)
            }
        }

        /** The words of a link without the pictures among them, which are shown there as they were written: `[![](log.svg) The log](…)`. */
        private fun withoutPictures(label: List<Letter>): List<Letter> {
            val written = label.string()
            if ("![" !in written) return label
            val out = ArrayList<Letter>()
            var at = 0
            while (true) {
                val begins = written.indexOf("![", at).takeIf { it >= 0 } ?: break
                val middle = written.indexOf("](", begins).takeIf { it >= 0 } ?: break
                val ends = written.indexOf(')', middle).takeIf { it >= 0 } ?: break
                out += label.subList(at, begins)
                at = ends + 1
            }
            return out + label.subList(at, label.size)
        }

        /** A file by its name and its lines, where its path has them. */
        private fun file(file: AloudNames.Named, written: List<Letter>, out: MutableList<Letter>) = fileSaid(written.slice(file.name), file.lines.map { written.slice(it) }, out)

        private fun fileSaid(name: List<Letter>, lines: List<List<Letter>>, out: MutableList<Letter>) {
            out += name
            if (lines.isEmpty()) return
            add(" ", out)
            var rest = if (lines.size == 1) words.line else words.lines
            while (true) {
                val at = rest.indexOf('{').takeIf { it >= 0 } ?: break
                add(rest.substring(0, at), out)
                out += if (rest.startsWith("{a}", at)) lines.first() else lines.last()
                rest = rest.substring(at + 3)
            }
            add(rest, out)
        }

        /** Plain words, without what only marks: a file by its name, keys by theirs. */
        private fun prose(letters: List<Letter>, out: MutableList<Letter>) {
            val written = letters.string()
            val said = ArrayList<Letter>()
            var at = 0
            while (at < written.length) {
                val silent = AloudNames.silent(written, at)
                if (silent > 0) { at += silent; continue }
                val entity = AloudNames.entity(written, at)
                if (entity != null) {
                    said += Letter(entity.first, letters[at].path, letters[at].from, letters[at + entity.second - 1].to)
                    at += entity.second
                    continue
                }
                if ((at == 0 || AloudNames.beforeAPath(written[at - 1])) && !AloudNames.beforeAPath(written[at])) {
                    val word = AloudNames.pathIn(written, at)
                    val file = if (word.isEmpty()) null else AloudNames.file(word, code = false)
                    if (file != null) {
                        keys(said, out)
                        said.clear()
                        file(file, letters.subList(at, at + word.length), out)
                        at += word.length
                        continue
                    }
                }
                said += letters[at++]
            }
            keys(said, out)
        }

        /** The lines of a paragraph are lines of their own, as they are shown; but a sentence that only had no more room on one goes on in the next. */
        private fun unwrapped(letters: MutableList<Letter>): List<Letter> {
            var from = 0
            for (at in letters.indices) {
                if (letters[at].c != '\n') continue
                val line = letters.subList(from, at).string()
                val small = letters.getOrNull(at + 1)?.c?.isLowerCase() == true
                if (line.isNotBlank() && !AloudSentences.ended(line.trimEnd()) && (small || line.length >= FULL)) letters[at] = letters[at].like(' ')
                from = at + 1
            }
            return letters
        }

        /** Words that are only said. */
        private fun add(words: String, out: MutableList<Letter>) { for (c in words) out += Letter(c, NOWHERE, 0, 0) }

        /** Words that stand for all that was written there, apart from the others. */
        private fun padded(words: String, path: List<Int>, from: Int, to: Int, out: MutableList<Letter>) {
            add(" ", out)
            for (c in words) out += Letter(c, path, from, to)
            add(" ", out)
        }

        /** The [letters] with the signs of keys by their names. */
        private fun keys(letters: List<Letter>, out: MutableList<Letter>) {
            val written = letters.string()
            var at = 0
            while (at < letters.size) {
                val long = AloudNames.keys(written, at)
                if (long == 0) { out += letters[at++]; continue }
                repeat(long) { letters[at++].let { padded(AloudNames.key(it.c, words), it.path, it.from, it.to, out) } }
            }
        }

        /** Says the lines of a block that was written in the texts of these [paths]: one blank between two words, and an end where a line has none. */
        private fun tell(letters: List<Letter>, paths: List<List<Int>>) {
            var began = -1
            var from = 0
            while (from <= letters.size) {
                var to = from
                while (to < letters.size && letters[to].c != '\n') to++
                val said = line(letters.subList(from, to))
                from = to + 1
                if (said.isEmpty()) continue
                if (text.isNotEmpty()) text.append('\n')
                val start = text.length
                if (began < 0) began = start
                said.forEach(::push)
                if (!AloudSentences.ended(text.substring(start))) text.append('.')
            }
            if (began >= 0) blocks += Said(began, text.length, paths)
        }

        private fun line(line: List<Letter>): List<Letter> {
            val said = ArrayList<Letter>(line.size)
            line.forEachIndexed { n, one ->
                val letter = if (one.c.isWhitespace() || one.c == '\u00a0') one.like(' ') else one
                val blank = said.lastOrNull()?.takeIf { it.c == ' ' }
                if (blank != null && letter.c == ' ') {
                    // The one that was written there stays.
                    if (blank.onlySaid) said[said.lastIndex] = letter
                    return@forEachIndexed
                }
                if (blank != null && blank.onlySaid && letter.c in RESTS) {
                    val last = line.getOrNull(n + 1)?.c?.isWhitespace() != false
                    val rested = said.size > 1 && said[said.size - 2].c in RESTS
                    if (last && !rested) said.removeAt(said.lastIndex)
                }
                said += letter
            }
            return said.dropWhile { it.c == ' ' }.dropLastWhile { it.c == ' ' }
        }

        private fun push(letter: Letter) {
            val at = text.length
            text.append(letter.c)
            if (letter.onlySaid) return
            val same = letter.to - letter.from == 1
            val run = runs.lastOrNull()?.takeIf { it.at + it.long == at && it.path == letter.path }
            when {
                run != null && run.same && same && run.to == letter.from -> { run.long++; run.to = letter.to }
                run != null && run.from == letter.from && run.to == letter.to -> { run.long++; run.same = false }
                else -> runs += Run(at, 1, letter.path, letter.from, letter.to, same)
            }
        }

        private fun List<Letter>.string() = buildString(size) { for (letter in this@string) append(letter.c) }
    }
}
