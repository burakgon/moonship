package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The licences in Settings, the longest of which is far higher than one text of a page may be. */
class NoticesTest {
    @Test fun aNoticeIsWholeInPartsThatAreSoonLaidOut() {
        val text = File("../../draw/NOTICES.txt").readText()
        fun words(text: String) = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
        val parts = noticeParts(text)
        assertEquals(words(text), parts.flatMap(::words))
        assertTrue(parts.size > 100 && parts.all { it.isNotBlank() && it.lines().size <= 200 })
        assertEquals(listOf("One\n  two", "three"), noticeParts("One\n  two\n \n\nthree\n"))
        assertEquals(listOf(200, 200, 50), noticeParts((1..450).joinToString("\n")).map { it.lines().size })
    }
}
