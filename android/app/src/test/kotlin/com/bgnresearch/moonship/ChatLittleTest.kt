package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The page an agent works with, small over its chat. */
class ChatLittleTest {
    private fun step(id: String, what: String, verb: String = "run", more: String = "", turn: String = "t") =
        toldItem(JSONObject("""{"id":"$id","kind":"step","turn":"$turn","at":2,"verb":"$verb","state":"done","title":"Ran"$more}""").put("what", what))
    private fun turn(id: String = "t", more: String = "") = toldItem(JSONObject("""{"id":"$id","kind":"turn","at":1,"began":1$more}"""))
    private fun picture(name: String, bytes: Int = 9) = ""","pictures":[{"name":"$name","w":800,"h":500,"bytes":$bytes}]"""

    @Test fun aCommandIsReadAsTheShellReadsIt() {
        val open = BrowserCommand.of(step("a", "cd web && PORT=1 moonship browser open 'http://localhost:5173/a b'", more = ""","out":"4\n""""))!!
        assertEquals("open" to 4, open.what to open.page)
        assertTrue(open.address!!.startsWith("http://localhost:5173/"))
        assertEquals("shot.png", BrowserCommand.of(step("a", "/usr/bin/moonship browser screenshot 4 /tmp/shot.png"))!!.picture)
        for (none in listOf("echo moonship browser", "moonship browser list", "git browser open x", "moonship open x")) assertNull(none, BrowserCommand.of(step("a", none)))
    }

    @Test fun itIsThePageOfTheTurnUnderWayAlone() {
        val open = step("a", "moonship browser open localhost:5173", more = ""","out":"4"""")
        assertEquals("localhost:5173", LittlePage.of(listOf(turn(), open))!!.host)
        assertNull("the turn is over", LittlePage.of(listOf(turn(more = ""","end":"done""""), open)))
        assertNull("nothing was done in the browser", LittlePage.of(listOf(turn(), step("a", "make"))))
        val later = LittlePage.of(listOf(turn(), open, turn("u"), step("b", "moonship browser click 4 3", turn = "u")))!!
        assertEquals("opened a turn before", "u" to "localhost:5173", later.turn to later.host)
    }

    @Test fun theNewestPictureOfThatPageStandsThere() {
        val open = step("a", "moonship browser open localhost:5173", more = ""","out":"4"""")
        val shot = step("b", "moonship browser screenshot 4 /tmp/one.png")
        val seen = step("c", "/tmp/one.png", "read", picture("one"))
        assertEquals("c", LittlePage.of(listOf(turn(), open, shot, seen))!!.picture?.let { "c" })
        assertNull("a file of its own is no page", LittlePage.of(listOf(turn(), open, step("c", "logo.png", "read", picture("logo"))))!!.picture)
        assertNull("too heavy", LittlePage.of(listOf(turn(), open, shot, step("c", "/tmp/one.png", "read", picture("one", 4 shl 20))))!!.picture)
        assertNull("another page", LittlePage.of(listOf(turn(), open, shot, seen, step("d", "moonship browser open example.com", more = ""","out":"5"""")))!!.picture)
    }

    @Test fun itStandsInTheCornerItWasTakenTo() {
        assertEquals(LittleCorner.LowerStart, LittleCorner.near(.2f, .9f))
        assertEquals(listOf(LittleCorner.LowerEnd, LittleCorner.LowerStart, LittleCorner.UpperStart, LittleCorner.UpperEnd), generateSequence(LittleCorner.UpperEnd.next) { it.next }.take(4).toList())
        assertEquals(LittleCorner.UpperEnd, LittleCorner.of("elsewhere"))
        assertTrue(Little.fits(280f))
        assertFalse(Little.fits(279f))
    }
}
