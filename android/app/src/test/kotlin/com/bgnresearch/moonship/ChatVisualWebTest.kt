package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What holds a page of an answer in, how high it stands, and which of its parts a finger moves. What a page tries against all that is in `ChatVisualWallTest`, on a phone. */
class ChatVisualWebTest {
    private fun policy(page: VisualPage) = PageWalls.headers(page).getValue("Content-Security-Policy").split("; ").associate { it.substringBefore(' ') to it.substringAfter(' ', "") }

    @Test fun aPageIsAStrangerThatReachesThePlacesAlone() {
        val places = "data: blob: https://cdn.jsdelivr.net https://unpkg.com https://cdnjs.cloudflare.com https://esm.sh https://fonts.googleapis.com https://fonts.gstatic.com"
        val runs = policy(VisualPage("a1", "<p>one</p>", runs = true))
        assertEquals("allow-scripts", runs["sandbox"])
        assertEquals("'unsafe-inline' $places", runs["script-src"])
        for (name in listOf("font-src", "img-src")) assertEquals(places, runs[name])
        assertEquals("a page that would go elsewhere asks for that, and is given nothing", "https: http:", runs["frame-src"])
        for (name in listOf("default-src", "connect-src", "child-src", "worker-src", "object-src", "media-src", "manifest-src", "form-action", "base-uri")) assertEquals(name, "'none'", runs[name])
        assertEquals("nothing runs in one without a script", "'none'", policy(VisualPage("a1", "<p>one</p>", runs = false))["script-src"])
        // One with a picture of its computer in it reaches nothing.
        val sealed = policy(VisualPage("a1", "<p>one</p>", runs = true, sealed = true))
        assertEquals("'none'" to "data: blob:", sealed["script-src"] to sealed["img-src"])
        assertFalse((sealed - "frame-src").values.any { "https:" in it })
        val phone = PageWalls.headers(VisualPage("a1", "")).getValue("Permissions-Policy").split(", ")
        for (name in listOf("camera", "microphone", "geolocation", "clipboard-read", "accelerometer", "payment", "usb")) assertTrue(name, "$name=()" in phone)
    }

    /** The places are those that the program itself lets in. */
    @Test fun thePlacesAreTheProgramsOwn() {
        val program = File("../../crates/moonship/src/chat/visuals/document.rs").readText()
        assertEquals(PageNet.PLACES.toSet(), Regex("https://([a-z.]+)").findAll(program.substringAfter("const PLACES").substringBefore(";")).map { it.groupValues[1] }.toSet())
    }

    @Test fun itsColoursAreTheChatsFromTheFirst() {
        val html = "<head><style id=\"moonship-theme\">:root{--card:#fff}@media (prefers-color-scheme:dark){:root{--card:#000}}</style>\n<style>b{}</style><p>one</p>"
        assertEquals("<head><style id=\"moonship-theme\">:root{--card:#123456}</style>\n<style>b{}</style><p>one</p>", PageWalls.colored(html, ":root{--card:#123456}"))
        assertEquals("one without the style is as it came", "<p>one</p>", PageWalls.colored("<p>one</p>", ":root{}"))
    }

    /** The web view's own document is Moonship's, and the page is in a frame of it that belongs to nobody: never the document itself. */
    @Test fun aPageIsNeverTheViewsOwnDocument() {
        val page = VisualPage("a1", "<!doctype html>\n<html>\n<head>\n<style id=\"moonship-theme\"></style><p title=\"a &quot; b\">\"></iframe><script>top.out=1</script>")
        val look = PageLook(":root{--card:#123456}", 0xFF1C1C1E.toInt(), dark = true, letters = 100)
        val document = PageWalls.document(page, look)
        val (before, after) = document.split("<iframe sandbox=\"allow-scripts\" srcdoc=\"").also { assertEquals(document, 2, it.size) }
        val (inside, behind) = after.split('"').also { assertEquals("nothing of the page ends the frame", 2, it.size) }
        assertEquals("></iframe></body></html>", behind)
        val stands = inside.replace("&quot;", "\"").replace("&amp;", "&")
        // Before all that is in it stands what none of its own frames gets around.
        val own = Regex("^<!doctype html>\n<html>\n<head><meta http-equiv=\"Content-Security-Policy\" content=\"([^\"]+)\">").find(stands)!!
        assertTrue(own.value, "frame-src 'none'" in own.groupValues[1] && "script-src 'unsafe-inline' data:" in own.groupValues[1])
        assertEquals(PageWalls.colored(page.html, look.colors), stands.replaceFirst(Regex("<meta[^>]+>"), ""))
        assertTrue("one without a head has it, too", PageWalls.walled(VisualPage("a1", "<p>one</p>"), "").startsWith("<!doctype html><meta http-equiv="))
        assertFalse("nothing of the page is around it", listOf("<script", "<p", "--card").any { it in before })
        assertTrue("html{background:#1c1c1e}iframe{color-scheme:dark}" in before)
        assertTrue(PageWalls.goesAlong(look.copy(dark = false)).endsWith("textContent=\"html{background:#1c1c1e}iframe{color-scheme:light}\""))
    }

    @Test fun itStandsAsHighAsItSays() {
        val height = PageHeight()
        assertTrue(height.takes(420, 375, 0))
        assertEquals(420 to 375, height.high to height.wide)
        assertFalse(height.takes(420, 375, 10))
        for ((told, high) in listOf(12 to PageHeight.LEAST, 99_999 to PageHeight.MOST, 0 to PageHeight.LEAST)) {
            height.takes(told, 375, 5_000)
            assertEquals(high, height.high)
        }
    }

    /** `body{min-height:100vh;padding:20px}` is higher by as much as it is given each time. */
    @Test fun oneThatGrowsByItsOwnHeightIsHeld() {
        val height = PageHeight()
        var told = 200
        repeat(100) { if (height.takes(told, 375, it * 16L)) told = height.high!! + 40 }
        assertEquals(200 + PageHeight.GROWTHS * 40, height.high)
        // Once it rested, what is opened in it has its room.
        assertTrue(height.takes(900, 375, 60_000))
        assertEquals(900, height.high)
    }

    @Test fun oneThatGoesBackAndForthComesToRest() {
        val height = PageHeight()
        var changes = 0
        repeat(1_000) { if (height.takes(if (it % 2 == 0) 300 else 320, 375, it * 16L)) changes++ }
        assertTrue("$changes changes in 16 s", changes < 220)
        // On another width it is another matter.
        assertTrue(height.takes(240, 700, 16_100))
        assertEquals(240 to 700, height.high to height.wide)
    }

    @Test fun aFingerIsThePartsThatGoesWhereItDoes() {
        // A table that has more at its right, and a list that has more over and under it.
        val (table, list) = PagePart.of(JSONArray("[[0,100,360,200,8],[20,400,300,150,3]]"))
        assertTrue(table.has(180f, 150f))
        assertFalse(table.has(180f, 320f))
        assertTrue("to what is at its right", table.goes(-30f, 4f))
        assertFalse("there is nothing more at its left", table.goes(30f, 4f))
        assertFalse("down is the conversation's", table.goes(4f, -30f))
        assertFalse(table.upright)
        assertTrue(list.upright && list.goes(3f, 40f) && list.goes(3f, -40f))
        assertFalse(list.goes(40f, 3f))
        assertEquals(emptyList<PagePart>(), PagePart.of(JSONArray("[1,\"a\",[1,2],null,{}]")))
    }

    /** Once more by itself, and not again and again: the second time it says so. One that stopped long before is as good as any. */
    @Test fun whatStopsIsLoadedOnceMore() {
        val stops = PageStops()
        assertTrue(stops.again(1_000))
        assertFalse("so soon after that", stops.again(16_000))
        stops.forget()
        assertTrue("a person has it tried again", stops.again(20_000))
        assertTrue("long after that", stops.again(20_000 + PageStops.SOON))
        assertFalse(stops.again(50_000 + PageStops.SOON))
    }

    /** All run in one process, and with the one that ends it the others stop as well. */
    @Test fun theOneThatBroughtTheOthersDownIsFound() {
        val last = mapOf("a" to 500L, "b" to 900L, "c" to 100L)
        assertEquals("it was loading yet", listOf("c"), PageDeck.blamed(last.keys.toList(), { it != "c" }) { last.getValue(it) })
        assertEquals("it was loaded or touched last", listOf("b"), PageDeck.blamed(last.keys.toList(), { true }) { last.getValue(it) })
        assertEquals(emptyList<String>(), PageDeck.blamed(emptyList<String>(), { true }) { 0L })
    }

    @Test fun aPageIsHandedOnUnderItsName() {
        assertEquals("Latency by region.html", pageFile("Latency by region", "html"))
        assertEquals("Çarşamba, öğleden sonra.png", pageFile("Çarşamba, öğleden sonra", "png"))
        assertEquals("no sign that leads into another folder, or that a system keeps for itself", "Before - after- what-.html", pageFile("Before / after: what?", "html"))
        assertEquals("Moonship.png", pageFile(" .. ", "png"))
        // Fifty signs, whole, however many bytes each of them has.
        for (sign in listOf("a", "ş", "字", "🌧")) assertEquals(sign.repeat(50) + ".html", pageFile(sign.repeat(120), "html"))
        assertTrue(pageFile("🌧".repeat(120), "html").encodeToByteArray().size < 240)
    }

    // Which pages run.

    private fun place(name: String, far: Float, runs: Boolean = false, shown: Boolean = true, seen: Boolean = true) = PageDeck.Companion.Place(name, far, seen, runs, shown)
    private fun chosen(vararg places: PageDeck.Companion.Place<String>) = PageDeck.chosen(places.toList(), 3, 48f).toSet()

    @Test fun thoseNearestToWhatIsReadRun() {
        assertEquals(setOf("a", "b", "c"), chosen(place("d", 900f), place("c", 500f), place("a", 0f), place("b", 300f)))
        // One that runs stays before one that is hardly nearer.
        assertEquals(setOf("a", "b", "c"), chosen(place("a", 0f), place("b", 300f), place("c", 510f, runs = true), place("d", 500f)))
        assertEquals(setOf("a", "b", "d"), chosen(place("a", 0f), place("b", 300f), place("c", 600f, runs = true), place("d", 500f)))
        assertNull(PageDeck.chosen(emptyList<PageDeck.Companion.Place<String>>(), 3, 48f).firstOrNull())
    }

    /** Of more than run at a time each was drawn once, so that all in sight stand there. */
    @Test fun eachInSightHasItsTurn() {
        val near = arrayOf(place("a", 0f, runs = true), place("b", 100f, runs = true), place("c", 200f, runs = true))
        assertEquals(setOf("a", "b", "d"), chosen(*near, place("d", 300f, shown = false), place("e", 400f, shown = false)))
        assertEquals("what is out of sight waits", setOf("a", "b", "c"), chosen(*near, place("d", 900f, shown = false, seen = false)))
        assertEquals("none gives its place away that was not drawn itself", setOf("x", "y", "z"), chosen(place("x", 0f, shown = false), place("y", 1f, shown = false), place("z", 2f, shown = false), place("d", 9f, shown = false)))
    }
}
