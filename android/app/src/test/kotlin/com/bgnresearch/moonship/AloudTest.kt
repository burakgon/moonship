package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The cases of reading aloud that every client has. */
class AloudTest {
    private val cases = JSONObject(File("../../crates/moonship/tests/aloud/cases.json").readText())
    private fun JSONArray.all() = (0 until length()).map(::get)
    private fun list(name: String) = cases.getJSONArray(name).all()
    private fun speech(answer: String) = AloudSpeech.of(answerBlocks(answer, false) { words, open -> ChatMarkdown.read(words, open) })
    private fun text(value: Any?) = value as? String

    /** What this phone's Markdown does not read, and so shows, and says, as it was written. */
    private val unread = setOf("breaks that were meant, and a quote", "the kind of a note is not said", "a note with a list in it", "an Insight without its rules and its name",
        "a part that is folded away by its title alone", "a part that its person opened", "parts that begin open, one of which was shut", "one without a title says nothing while it is shut",
        "small HTML, a picture in it and in a link", "a note is said where it stands, and what only looks like the name of one as it is", "footnotes without their marks")

    @Test fun anAnswerIsSaidAsItIsShown() {
        val seen = HashSet<String>()
        val wrong = ArrayList<String>()
        for (case in list("cases")) {
            val name = (case as JSONObject).getString("name").also(seen::add)
            if (name in unread) continue
            val speech = speech(case.getString("md"))
            if (speech.text != case.getString("said")) wrong += "$name: ${speech.text}"
            assertEquals(name, speech.text.isEmpty(), speech.empty)
        }
        assertEquals(emptyList<String>(), wrong)
        assertEquals("they are among the cases", emptySet<String>(), unread - seen)
    }

    /** Whatever is said, each word that was written is found again from its place, and stands in a text of its block. */
    @Test fun eachWordIsLitWhereItStandsAndGoneOnWithFromThere() {
        for (case in list("cases")) {
            val answer = (case as JSONObject).getString("md")
            val texts = ChatPiece.of(answerBlocks(answer, false) { words, open -> ChatMarkdown.read(words, open) }).associate { it.path to it.words.length }
            val speech = speech(answer)
            for (word in Regex("\\S+").findAll(speech.text)) {
                val block = checkNotNull(speech.blockAt(word.range.first)) { "$answer: ${word.value}" }
                val place = speech.written(word.range.first, word.range.last + 1).firstOrNull() ?: continue
                assertTrue("$answer: ${word.value} at $place", place.path in block.paths && place.from < place.to && place.to <= texts.getValue(place.path))
                val from = checkNotNull(speech.saidFrom(place.path, place.from))
                assertTrue("$answer: ${word.value} from $from", from <= word.range.first && from >= block.from)
            }
        }
    }

    @Test fun aPressOnAWordGoesOnFromThere() {
        val speech = speech("Einstein wrote ${'$'}E = mc^2 + \\pi${'$'} in `src/a.rs:7`.\n\n- First item\n- Second item\n\n```ts\ncode();\nmore();\n```\n\nYes.")
        fun from(path: List<Int>, offset: Int) = speech.saidFrom(path, offset)?.let { speech.text.substring(it).lines().first() }
        assertEquals("wrote formula in a.rs line 7.", from(listOf(0), 10))
        assertEquals("formula in a.rs line 7.", from(listOf(0), 20))
        assertEquals("Second item.", from(listOf(1, 1, 0), 0))
        assertEquals("Code, 2 lines.", from(listOf(2), 9))
        assertEquals("Yes.", from(listOf(3), 2))
        assertNull(speech.saidFrom(listOf(7), 0))
    }

    @Test fun eachSentenceIsForAVoiceOfItsLanguage() {
        for (case in list("parts")) {
            val speech = speech((case as JSONObject).getString("md"))
            assertEquals(case.getJSONArray("parts").all().map { (it as JSONArray).getString(0) to text(it.get(1)) }, speech.parts().map { speech.text.substring(it.from, it.to) to it.language })
        }
        for (case in list("languages")) (case as JSONArray).let { assertEquals(it.getString(0), text(it.get(1)), AloudLanguages.of(it.getString(0))) }
        val long = speech("the word is said again and ".repeat(400)).parts()
        assertTrue(long.size == 4 && long.all { it.to - it.from <= 3_500 } && long.zipWithNext().all { (one, next) -> one.to < next.from })
    }

    @Test fun sentencesAndWordsEndInEveryScript() {
        for (case in list("ends")) (case as JSONArray).let { assertEquals(it.getString(0), it.getBoolean(1), AloudSentences.ended(it.getString(0))) }
        for (case in list("sentences")) (case as JSONArray).let {
            val whole = it.getString(0)
            var last = 0
            assertEquals(it.getJSONArray(1).all(), AloudSentences.ends(whole).map { end -> whole.substring(last, end).also { last = end } })
        }
        for (case in list("split")) (case as JSONArray).let { assertEquals(it.getJSONArray(2).all(), AloudSentences.split(it.getString(0), it.getInt(1)).map(it.getString(0)::substring)) }
        for (case in list("word")) (case as JSONArray).let {
            val whole = it.getString(0)
            assertEquals(it.getString(2), whole.substring(AloudSentences.wordAt(whole, whole.indexOf(it.getString(1)))))
        }
    }
}
