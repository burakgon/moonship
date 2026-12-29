package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a step opens to beside its output: the places of a search, the parts of a workflow, a page that stands as code. */
class ChatHitsTest {
    @Test fun placesStandUnderTheirFilesAsTheyWereFound() {
        val hits = SearchHits.of(JSONObject("""{"hits":[{"path":"a.kt","line":7,"text":"    val sun = 1\n","marks":[[8,11]]},{"path":"b.kt"},
            {"path":"a.kt","line":9,"text":"sun","marks":[[0,3],[2,99],[5,4],[-1,2]]},{"line":3}],"more":45}"""))!!
        assertEquals(listOf("a.kt", "b.kt"), hits.files.map { it.first })
        assertEquals(SearchHit(7, "val sun = 1", listOf(4 until 7)), hits.files[0].second[0])
        assertEquals("a mark ends with its line", listOf(0 until 3, 2 until 3), hits.files[0].second[1].marks)
        assertEquals(SearchHit(null, "", emptyList()), hits.files[1].second.single())
        assertEquals(45, hits.more)
        assertNull(SearchHits.of(JSONObject("""{"found":{"hits":3}}""")))
    }

    @Test fun placesAreAskedForWhereThereAreSome() {
        fun step(more: String) = toldItem(JSONObject("""{"id":"a","kind":"step","at":1,"verb":"search","state":"done"$more}"""))
        assertTrue(findsPlaces(step(""","found":{"files":2,"hits":3}""")))
        assertFalse(findsPlaces(step(""","found":{"files":0,"hits":0}""")))
        assertFalse(findsPlaces(step(""","found":{"files":2},"hits":[{"path":"a"}]""")))
        assertFalse(findsPlaces(step("")))
    }

    @Test fun aWorkflowIsToldByItsParts() {
        val parts = FlowPart.of(JSONObject("""{"agent":{"flow":[{"name":"Review","had":5,"done":2,"failed":1,"members":[{"id":"x","what":"Read the parser","state":"doing","began":9},{"id":"y","what":"Tests","state":"done","ms":4000}]}]}}"""))
        assertEquals(FlowPart("Review", 5, 2, 1, listOf(FlowPart.Member("x", "Read the parser", "doing", 9, null), FlowPart.Member("y", "Tests", "done", null, 4000))), parts.single())
        assertEquals(emptyList<FlowPart>(), FlowPart.of(JSONObject("""{"agent":{"name":"x"}}""")))
    }

    @Test fun onlyAWholePageIsSeenAsOne() {
        assertTrue(isPage(MdBlock.Code("html", "\n<!DOCTYPE html>\n<p>Hi")))
        assertTrue(isPage(MdBlock.Code("", "<html lang=en>")))
        assertFalse("a part of one", isPage(MdBlock.Code("html", "<div>Hi</div>")))
        assertFalse("it is still written", isPage(MdBlock.Code("html", "<!doctype html>", open = true)))
        val page = sealedPage("<html>")
        assertTrue(page.sealed && !page.runs && page.stamp == sealedPage("<html>").stamp && page.stamp != sealedPage("<html >").stamp)
    }

    @Test fun aBadgeInALinkIsItsWords() {
        fun spans(text: String) = (ChatMarkdown.read(text).single() as MdBlock.Paragraph).spans.map { it.text to it.link }
        assertEquals(listOf("Build passing" to "https://ci.example.com/x"), spans("[![Build passing](https://img.example.com/b.svg)](https://ci.example.com/x)"))
        assertEquals("one without words is called by where it leads", listOf("ci.example.com" to "https://ci.example.com/x"), spans("[![](b.svg)](https://ci.example.com/x)"))
        assertEquals(listOf("See ", "ci", " now").map { it to "https://ci.example.com" }, spans("[See ![ci](b.svg) now](https://ci.example.com)"))
        assertEquals("logo", (ChatMarkdown.read("![logo](a.png)").single() as MdBlock.Paragraph).spans.single().text)
    }
}
