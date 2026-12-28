package com.bgnresearch.moonship

import java.util.Locale

// What becomes of what a person said before it stands in a field: sounds made while thinking are left out, a space comes where a word would touch a word, and a sentence begins with
// a capital. The same rules as in a window (`app/voice/words.rs`), with the same cases.

/** A sound made while thinking, as the runs of letters it is made of: each letter, and how few of it there may be (0: none at all). */
private class Filler(vararg val runs: Pair<Char, Int>)

/** Of every language: uh, uhm, umm, erm, hm, mmm. */
private val ANY = listOf(Filler('u' to 1, 'h' to 1, 'm' to 0), Filler('u' to 1, 'm' to 2), Filler('e' to 1, 'r' to 1, 'm' to 1), Filler('h' to 1, 'm' to 1), Filler('m' to 3))
private val OF = mapOf(
    // um, er
    "en" to listOf(Filler('u' to 1, 'm' to 1), Filler('e' to 1, 'r' to 1)),
    // ıı, ııı, eee, ım, hım
    "tr" to listOf(Filler('ı' to 2), Filler('e' to 3), Filler('ı' to 1, 'm' to 1), Filler('h' to 1, 'ı' to 1, 'm' to 1)),
    // äh, ähm
    "de" to listOf(Filler('ä' to 1, 'h' to 1, 'm' to 0)),
    // euh
    "fr" to listOf(Filler('e' to 1, 'u' to 1, 'h' to 1)),
)

/** The language of a tag, without its country. */
internal fun languageOf(tag: String): String = tag.substringBefore('-').substringBefore('_').lowercase(Locale.ROOT)

/** Whether a word without its punctuation is only a sound made while thinking, in the language of [tag] (`tr-TR`). */
internal fun filler(word: String, tag: String): Boolean {
    if (word.isEmpty() || !word.all(Char::isLetter)) return false
    val runs = ArrayList<Pair<Char, Int>>()
    for (c in word.lowercase(if (languageOf(tag) == "tr") TURKISH else Locale.ROOT)) {
        val last = runs.lastOrNull()
        if (last?.first == c) runs[runs.lastIndex] = c to last.second + 1 else runs += c to 1
    }
    fun matches(filler: Filler): Boolean {
        var at = 0
        for ((letter, least) in filler.runs) {
            val run = runs.getOrNull(at)
            if (run != null && run.first == letter && run.second >= maxOf(least, 1)) at++ else if (least > 0) return false
        }
        return at == runs.size
    }
    return (ANY + OF[languageOf(tag)].orEmpty()).any(::matches)
}

private val TURKISH = Locale.forLanguageTag("tr")

/** What was said on one line, without its fillers: each is left out with the comma after it, unless it asks or wonders ("hm?"); one in capitals was said on purpose. A sentence that
 * began with one begins with a capital still. */
internal fun withoutFillers(text: String, tag: String): String {
    val out = ArrayList<String>()
    var capital = false
    val pieces = text.map { if (it.isISOControl()) ' ' else it }.joinToString("").split(' ', '\u00a0').filter { it.isNotEmpty() }
    pieces.forEachIndexed { index, piece ->
        val start = piece.indexOfFirst(Char::isLetterOrDigit).let { if (it < 0) piece.length else it }
        val end = maxOf(start, piece.indexOfLast(Char::isLetterOrDigit) + 1)
        val word = piece.substring(start, end)
        val after = piece.substring(end)
        val shouted = word.length > 1 && word.none(Char::isLowerCase)
        if (start == 0 && '?' !in after && '!' !in after && !shouted && filler(word, tag)) {
            val first = index == 0 || out.lastOrNull()?.lastOrNull()?.let { it in ".!?" } == true
            capital = capital || first && word.first().isUpperCase()
            // What ends a sentence stays with the word before.
            val ends = after.filter { it == '.' || it == '…' }
            if (ends.isNotEmpty() && out.isNotEmpty()) out[out.lastIndex] += ends
            return@forEachIndexed
        }
        out += if (capital) capitalized(piece, tag) else piece
        capital = false
    }
    return out.joinToString(" ")
}

/** [words] with a capital at their beginning, as their language writes it. */
internal fun capitalized(words: String, tag: String): String = words.replaceFirstChar { if (it.isLowerCase()) it.titlecase(Locale.forLanguageTag(tag.ifEmpty { "en" })) else it.toString() }

/** Written without spaces between words: Chinese, Japanese and Korean. */
private fun spaceless(c: Char) = c in '\u3000'..'\u303f' || c in '\u3040'..'\u30ff' || c in '\u3400'..'\u4dbf' || c in '\u4e00'..'\u9fff' || c in '\uac00'..'\ud7af' || c in '\uf900'..'\ufaff' || c in '\uff00'..'\uffef'

private const val OPENS = "([{“‘«"
private const val CLOSES = ",.;:!?%)]}”’»…"

/** What goes before and after words said, where they land between [before] and [after]: a space where a word would touch a word, none by a space already there, before what closes or
 * follows, after what opens, or in writing without spaces. */
internal fun spacing(before: CharSequence, said: String, after: CharSequence): Pair<String, String> {
    if (said.isEmpty()) return "" to ""
    val lead = before.lastOrNull().let { c -> if (c == null || c.isWhitespace() || c in OPENS || c in "\"'/@#" || spaceless(c) || spaceless(said.first()) || said.first() in CLOSES) "" else " " }
    val trail = after.firstOrNull().let { c -> if (c == null || c.isWhitespace() || c in CLOSES || c in "\"'" || spaceless(c) || spaceless(said.last()) || said.last() in OPENS) "" else " " }
    return lead to trail
}

/** Whether a sentence begins behind [before]. */
internal fun beginsSentence(before: CharSequence): Boolean = before.trimEnd().lastOrNull().let { it == null || it in ".!?…" } || before.trimEnd(' ', '\t').endsWith('\n')
