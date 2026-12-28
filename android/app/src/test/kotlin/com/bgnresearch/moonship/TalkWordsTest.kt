package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What becomes of what was said before it stands in a field: the cases of a window's (`app/voice/words.rs`), and a phone's own. */
class TalkWordsTest {
    @Test fun soundsMadeWhileThinkingAreLeftOut() {
        assertEquals("So we ship it.", withoutFillers("Um, so we ship it.", "en-US"))
        assertEquals("we, ship it", withoutFillers("we, uh, ship it", "en-US"))
        assertEquals("Hmm? Really", withoutFillers("Hmm? Really", "en-US"))
        assertEquals("UM is a word here", withoutFillers("UM is a word here", "en-US"))
        assertEquals("Bunu yarın yapalım", withoutFillers("Bunu ııı yarın yapalım", "tr-TR"))
        assertEquals("Tamam.", withoutFillers("Eee, tamam.", "tr-TR"))
        assertEquals("İyi.", withoutFillers("Eee, iyi.", "tr-TR"))
        assertEquals("an English one is a word in Turkish", "um", withoutFillers("um", "tr-TR"))
        assertEquals("hum along", withoutFillers("hum along hmmm", "en-US"))
        assertEquals("", withoutFillers("", "en-US"))
        assertEquals("", withoutFillers("uh.", "en-US"))
        assertEquals("two lines are one", withoutFillers("two lines\nare one", "en"))
    }

    @Test fun wordsLandWithASpaceOnlyWhereTheyWouldTouchAWord() {
        assertEquals("" to "", spacing("", "Hello", ""))
        assertEquals(" " to "", spacing("fix the", "build", ""))
        assertEquals("" to "", spacing("fix the ", "build", " now"))
        assertEquals(" " to " ", spacing("fix the", "build", "now"))
        assertEquals("" to "", spacing("(", "see", ")"))
        assertEquals("" to "", spacing("word", ", then", ""))
        assertEquals("" to "", spacing("日本", "語", "です"))
        assertEquals("" to "", spacing("x", "", "y"))
        // The scripts of other people are written with spaces, but for some.
        for ((before, said) in listOf("Привет" to "мир", "Γεια" to "σου", "שלום" to "עולם", "मैं ठीक हूँ।" to "आप कैसे हैं", "كيف حالك؟" to "أنا بخير", "He said “hi”" to "then", "Wait…" to "then"))
            assertEquals("$before $said", " " to "", spacing(before, said, ""))
        assertEquals("" to "", spacing("He said “hi”", ".", ""))
    }

    @Test fun aSentenceBeginsWithACapitalOfItsLanguage() {
        assertEquals("İyi olur", capitalized("iyi olur", "tr-TR"))
        assertEquals("It works", capitalized("it works", "en-US"))
        for (before in listOf("", "Done. ", "Really?", "one line\n", "Wait…")) assertTrue(before, beginsSentence(before))
        for (before in listOf("fix the", "first, ", "(")) assertFalse(before, beginsSentence(before))
    }
}
