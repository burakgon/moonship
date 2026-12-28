package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChatGivenTest {
    @Test fun theLinesAStepReadHaveTheNumbersOfTheirFile() {
        val read = ReadLines.of(JSONObject("""{"lines":{"from":120,"count":2},"read":"let a = 1\n\nlet b = 2\n"}"""))!!
        assertEquals(120, read.first)
        assertEquals(listOf("let a = 1", "", "let b = 2"), read.lines)
        assertNull(ReadLines.of(JSONObject("""{"lines":{"from":120,"count":2}}""")))
        assertNull(ReadLines.of(JSONObject("""{"read":"let a = 1"}""")))
    }

    @Test fun whatAToolWasGivenIsNamedOneByOne() {
        val given = givenRows(JSONObject("""{"input":{"city":"Ankara","days":3,"at":{"hour":9}}}""")).toMap()
        assertEquals("Ankara", given["city"])
        assertEquals("3", given["days"])
        assertEquals(9, JSONObject(given["at"]!!).getInt("hour"))
        // That there is something is not yet what it is.
        assertEquals(0, givenRows(JSONObject("""{"input":true}""")).size)
    }

    @Test fun onlyPagesOfTheWebAreLinks() {
        val links = FoundLink.all(JSONObject("""{"links":[{"title":"Tides","url":"https://orbit.example/tides"},{"url":"https://orbit.example/"},{"title":"No","url":"javascript:alert(1)"}]}"""))
        assertEquals(listOf("Tides", "https://orbit.example/"), links.map { it.title })
    }

    @Test fun theIconNamesTheLastThreeThatOneWroteIn() {
        fun talk(terminal: Int, title: String, wrote: Long) = IconTalk(IconLead.Talk("pc", terminal, "c$terminal"), title, wrote)
        assertEquals(listOf(4, 1, 5), iconTalks(listOf(talk(1, "Tides", 30), talk(2, "Moons", 5), talk(3, " ", 90), talk(4, "Winds", 40), talk(5, "Rain", 20))).map { it.lead.terminal })
    }
}
