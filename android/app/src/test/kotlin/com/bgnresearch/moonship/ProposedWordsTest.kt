package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the agent proposes, taken by a space in the empty field and by a swipe over it. */
class ProposedWordsTest {
    /** What stands in a field, and where its caret is, once a keyboard wrote [typed] over all of it. */
    private fun field(was: String, typed: String, proposed: String?): Pair<String, Int> {
        val state = TextFieldState(was)
        state.edit {
            replace(0, length, typed)
            selection = TextRange(length)
            with(InputTransformation { spaceTakes(proposed) }) { transformInput() }
        }
        return state.text.toString() to state.selection.start
    }

    @Test fun aSpaceInTheEmptyFieldTakesIt() {
        val words = "run the tests"
        for (space in listOf(" ", "\u3000")) assertEquals(words to words.length, field("", space, words))
        assertEquals("nothing is proposed", " " to 1, field("", " ", null))
        assertEquals("a letter is one", "r" to 1, field("", "r", words))
        assertEquals("a line begins", "\n" to 1, field("", "\n", words))
        assertEquals("two are two", "  " to 2, field("", "  ", words))
        assertEquals("what is left of words is none", " " to 1, field("a ", " ", words))
    }

    @Test fun aSwipeTakesItFromFortyOnOrByAFlick() {
        for ((way, speed) in listOf(40f to 0f, 60f to -900f, 16f to 450f, 39f to 2000f)) assertTrue("$way at $speed", TakingSwipe.takes(way, speed))
        for ((way, speed) in listOf(39.9f to 0f, 39f to 449f, 15f to 5000f, 0f to 9000f, -60f to -900f)) assertFalse("$way at $speed", TakingSwipe.takes(way, speed))
    }

    @Test fun theWordsGoALittleWithTheFinger() {
        for ((way, beside) in listOf(-30f to 0f, 0f to 0f, 20f to 9f, 40f to 18f, 48.9f to 22f, 300f to 22f)) assertEquals("$way", beside, TakingSwipe.follows(way), .01f)
    }
}
