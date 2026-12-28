package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the library that lays out diagrams and formulas answers, how it is asked, and how large what it gives is among the words of a chat. */
class DrawingTest {
    private val ink = 0xe8e8ed
    private fun read(said: String) = Drawing.read(JSONObject(said), ink)
    private fun drawing(wide: Float, high: Float) = Drawing("flowchart", wide, high, high, false, emptyList())

    @Test fun anAnswerIsReadAsItsShapesAndItsWords() {
        val said = read("""{"kind":"flowchart","w":120.5,"h":60,"items":[
            {"d":"M8 8L-93.25 8C1 2 3 4 5 6.5Z","f":"17191dff","s":"586eab80","w":1.5,"dash":[4,2.5],"round":true,"holes":[[10,20,30,5],[1,2,3]]},
            {"t":"App → Core","x":51,"y":37.5,"z":14,"f":"e8e8edff","a":1,"b":true,"turn":-90,"room":40},
            {"t":"from its start","x":1,"y":2,"z":12,"f":"e8e8edff","a":0,"i":true},
            {"t":"with no place","z":12,"f":"e8e8edff"},{"what":"a later kind"},7]}""") as Drawing
        assertEquals("flowchart", said.kind)
        assertEquals(listOf(120.5f, 60f, 60f), listOf(said.wide, said.high, said.base))
        assertEquals(3, said.weight)
        val shape = said.items[0] as Drawing.Shape
        assertEquals("MLCZ", String(shape.steps.kinds))
        assertArrayEquals(floatArrayOf(8f, 8f, -93.25f, 8f, 1f, 2f, 3f, 4f, 5f, 6.5f), shape.steps.numbers, 0f)
        assertEquals(0xff17191d.toInt(), shape.fill)
        assertEquals(0x80586eab.toInt(), shape.stroke)
        assertEquals(1.5f, shape.width)
        assertTrue(shape.round)
        assertArrayEquals(floatArrayOf(4f, 2.5f), shape.dash, 0f)
        assertArrayEquals(floatArrayOf(10f, 20f, 40f, 25f), shape.holes, 0f)
        val words = said.items[1] as Drawing.Words
        assertEquals("App → Core", words.text)
        assertEquals(listOf(51f, 37.5f, 14f, .5f, -90f, 40f), listOf(words.x, words.y, words.size, words.before, words.turn, words.room))
        assertEquals(0xffe8e8ed.toInt(), words.ink)
        assertTrue(words.bold && !words.italic)
        val next = said.items[2] as Drawing.Words
        assertEquals(listOf(0f, 0f, 0f), listOf(next.before, next.turn, next.room))
        assertTrue(!next.bold && next.italic)
        // The room of it, once what is in it was let go of.
        assertEquals(listOf(120.5f, 60f, 0), said.room().let { listOf(it.wide, it.high, it.weight) })
    }

    @Test fun aStepOfAPathThatIsNoneIsLeftOut() {
        fun kinds(text: String) = String(Drawing.steps(text).kinds)
        assertEquals("ML", kinds("M1 2L3 4"))
        assertEquals("ML", kinds("M1 2Q5 6 7 8L3 4"))
        assertEquals("M", kinds("ZM1 2L3C1 2 3 4 5"))
        assertEquals("MLZ", kinds("  M1 2 L 3  4 Z 9 x"))
        assertEquals("", kinds(""))
        assertEquals("", kinds("9 8 7"))
        assertArrayEquals(floatArrayOf(1f, 2f, 3f, 4f), Drawing.steps("M1 2L1 2 3L3 4").numbers, 0f)
        // Whatever stands for a number is one, and none is without end.
        val numbers = Drawing.steps("M-.5 007L1e3 x1L1e99 2L12345678901234567 1.2.3").numbers
        assertArrayEquals(floatArrayOf(-.5f, 7f, 1000f, 0f, 0f, 2f, 12345678901234567.0.toFloat(), 0f), numbers, 0f)
    }

    /** What has no colour but that of words is painted once, in whatever colour the words around it have. */
    @Test fun whatIsAllInTheColourOfWordsIsPlain() {
        fun plain(vararg items: String) = (read("""{"kind":"formula","w":10,"h":10,"base":8,"items":[${items.joinToString(",")}]}""") as Drawing).plain
        assertTrue(plain("""{"d":"M1 1Z","f":"e8e8edff"}""", """{"t":"x","x":1,"y":1,"z":14,"f":"e8e8edff"}""", """{"d":"M1 1Z","s":"e8e8edff"}"""))
        assertFalse(plain("""{"d":"M1 1Z","f":"e8e8edff"}""", """{"d":"M1 1Z","f":"ff0000ff"}"""))
        assertFalse(plain("""{"d":"M1 1Z","f":"e8e8edff","s":"4f7dffff"}"""))
        assertFalse(plain("""{"t":"x","x":1,"y":1,"z":14,"f":"e8e8ed80"}"""))
        assertEquals(8f, (read("""{"kind":"formula","w":10,"h":10,"base":8,"items":[]}""") as Drawing).base)
    }

    @Test fun whyNothingIsDrawnIsRead() {
        for ((said, why) in listOf(
            """{"no":"line","line":3}""" to NotDrawn.Line(3), """{"no":"line"}""" to NotDrawn.Line(null), """{"no":"slow"}""" to NotDrawn.Slow,
            """{"no":"line","line":3,"said":"unexpected `]`"}""" to NotDrawn.Line(3, "unexpected `]`"), """{"no":"kind"}""" to NotDrawn.Kind,
            """{"no":"large"}""" to NotDrawn.Large, """{"no":"formula"}""" to NotDrawn.Formula, """{"no":"broken"}""" to NotDrawn.Failed,
            """{}""" to NotDrawn.Failed, """{"kind":"pie","w":0,"h":3,"items":[]}""" to NotDrawn.Failed, """{"kind":"pie","w":3,"h":3}""" to NotDrawn.Failed,
        )) assertEquals(said, why, read(said))
    }

    @Test fun whatIsAskedHoldsTheTextItsColoursAndHowWideEachLetterIsSet() {
        val colors = ChatDrawing.Colors(dark = true, paper = 0x0b0b0c, ink = ink, accent = 0x4f7dff)
        val rocket = "\uD83D\uDE80"
        fun asked(what: ChatDrawing.What, text: String) = JSONObject(String(Drawing.asking(what, text, colors, 77L) { letter, bold ->
            (if (letter == rocket) 1000 else letter[0].code) + if (bold) 5000 else 0
        }))
        val one = asked(ChatDrawing.What.Diagram, "flowchart\n  a[\"ğ $rocket ğ \uD800\"]")
        assertEquals(listOf("diagram", "flowchart\n  a[\"ğ $rocket ğ ?\"]", true, "0b0b0c", "e8e8ed", "4f7dff"),
            listOf("what", "text", "dark", "paper", "ink", "accent").map { if (it == "text") one.getString(it).replace('\uD800', '?') else one.get(it) })
        assertEquals(77L, one.getLong("now"))
        val widths = one.getJSONObject("widths")
        assertEquals((0x20..0x7e).toList(), (0 until widths.getJSONArray("plain").length()).map { widths.getJSONArray("plain").getInt(it) })
        assertEquals((0x20..0x7e).map { it + 5000 }, (0 until widths.getJSONArray("bold").length()).map { widths.getJSONArray("bold").getInt(it) })
        // Each other letter once, one of two halves whole, and no half alone.
        val more = widths.getJSONObject("more")
        assertEquals(setOf("ğ", rocket), more.keys().asSequence().toSet())
        assertEquals("[1000,6000]", more.getJSONArray(rocket).toString())
        val formula = asked(ChatDrawing.What.Line, "x")
        assertEquals("line", formula.getString("what"))
        assertFalse(formula.has("now"))
        assertEquals("000102", Drawing.hex(0xff000102.toInt()))
    }

    @Test fun oneIsAsLargeAsItsWordsAndNoWiderThanItsRoomNorHigherThanAnyIs() {
        assertEquals(1f, drawing(100f, 100f).fit(14f))
        assertEquals(17f / 14, drawing(100f, 100f).fit(17f))
        assertEquals(.5f, drawing(600f, 100f).fit(17f, 300f))
        assertEquals(.1f, drawing(100f, 24_000f).fit(17f))
        // Its picture is one that memory bears, however large it says it is.
        for ((wide, high) in listOf(100 to 60, 5_000 to 5_000, 200_000 to 40, 40 to 200_000)) {
            val (across, down) = Drawing.pixels(wide, high)
            assertTrue("$wide × $high: $across × $down", across in 1..8_000 && down in 1..8_000 && across.toLong() * down <= 10_000_000)
            if (wide == 100) assertEquals(100 to 60, across to down)
        }
    }

    /** All of an answer's together have a bound too, however many it has: they are smaller then. A usual one's are as large as its words. */
    @Test fun theDrawingsOfAnAnswerShareTheRoomThatMemoryBears() {
        val points = 9f
        assertEquals(1f, Drawing.share(300f * 330 * 50 * points))
        for (count in listOf(2, 60, 2600)) {
            val room = count * 1700f * 1700 * points
            val share = Drawing.share(room)
            assertTrue("$count: $share", room * share * share <= 48_000_000 && room * share * share > 23_000_000)
        }
        // One more seldom has them all painted anew.
        assertTrue((1..2600).map { Drawing.share(it * 1700f * 1700 * points) }.toSet().size < 16)
    }

    /** Each counts as it stands in the answer: a diagram in the column, a formula by itself as it is, and one among words as in the largest heading and as its
     * line is, however narrow it is itself. */
    @Test fun eachPlaceCountsWithTheMostRoomItMayTake() {
        fun share(what: ChatDrawing.What, one: Drawing, count: Int) = drawingShare(List(count) { what to one }, 360f, 14f, 21f, 3f)
        // 360 wide in place of 3,600, so 36,000 dp² and nine times as many pixels.
        val wide = drawing(3_600f, 1_000f)
        assertEquals(1f, share(ChatDrawing.What.Diagram, wide, 140))
        assertTrue(share(ChatDrawing.What.Diagram, wide, 150) < 1f)
        assertTrue(share(ChatDrawing.What.Block, wide, 2) < 1f)
        // 20 wide and 400 high: with half more again in a heading 600, and 600 across for its line.
        val tall = drawing(20f, 400f)
        assertEquals(1f, share(ChatDrawing.What.Line, tall, 14))
        assertTrue(share(ChatDrawing.What.Line, tall, 15) < 1f)
        assertEquals(1f, share(ChatDrawing.What.Block, tall, 600))
        // Nothing is drawn yet.
        assertEquals(1f, drawingShare(emptyList(), 0f, 14f, 21f, 3f))
    }
}
