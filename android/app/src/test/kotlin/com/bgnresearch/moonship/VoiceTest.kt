package com.bgnresearch.moonship

import java.util.Locale
import org.junit.Assert.*
import org.junit.Test

class VoiceTest {
    @Test fun transcriptAppendsOnlyFinalWordsAndKeepsAnExistingDraftIntact() {
        assertEquals("One two", transcript("One", "  two  "))
        assertEquals("One\ntwo", transcript("One\n", "two"))
        assertEquals("Test", transcript("", "\u0000Test"))
        assertEquals("Device", transcript("Device", "  "))
        val huge = "a".repeat(TRANSCRIPT_LIMIT)
        assertEquals(huge, transcript(huge, "no"))
    }

    @Test fun installedLanguagesAndLocaleTagsRemainAvailableWithoutDuplicates() {
        val additional = listOf("tr_TR", "zh-TW", "fr-FR", "en-US", "")
        val values = voiceLanguages(listOf(Locale.US, Locale.ENGLISH), additional)
        assertEquals(listOf("en-US", "en", "tr-TR", "zh-TW", "fr-FR"), values.map { it.toLanguageTag() })
    }

    @Test fun voiceChoiceDoesNotConsultAClassifierOrSendTextForDetection() {
        assertEquals("tr", spokenLanguage("Açıklamayı yukarıda bulabilirsiniz.", Locale.US).language)
        assertEquals("tr", spokenLanguage("Bu bir test.", Locale.US).language)
        assertEquals("en", spokenLanguage("This is a result of the configuration.", Locale.FRANCE).language)
        assertEquals("fr", spokenLanguage("Très bien", Locale.FRANCE).language)
    }

    @Test fun speechPiecesPreserveEmojiAndNeverExceedAnEngineLimit() {
        val input = ("abc🌙abc🌙12345     😀\n" + "🪐".repeat(234)).repeat(22)
        for (max in listOf(2, 3, 5, 15, 99, 200, 4_000)) {
            val parts = utterances(input, max)
            assertEquals(input, parts.joinToString(""))
            assertTrue(parts.all { it.isNotEmpty() && it.length <= max && !it.last().isHighSurrogate() })
        }
    }
}
