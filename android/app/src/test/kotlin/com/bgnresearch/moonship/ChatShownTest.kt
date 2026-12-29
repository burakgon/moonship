package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.io.ByteArrayInputStream
import java.io.Closeable
import java.net.HttpURLConnection
import java.net.URL
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What an answer shows and names of its computer's files and of the web, and what of that comes here. */
class ChatShownTest {
    private fun item(json: JSONObject): ChatItem {
        val line = ChatLine(1, "test", "Ada")
        lateinit var hear: (ByteArray) -> Unit
        line.connect { _, receive, _ ->
            hear = receive
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        val hello = """{"hello":1,"version":"0.20.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}"""
        val set = JSONObject().put("n", 1).put("first", true).put("more", false).put("set", JSONArray(listOf(json))).put("state", JSONObject().put("phase", "quiet"))
        hear("$hello\n$set\n".toByteArray())
        return line.items.single()
    }

    private fun answer(text: String, pictures: String) = item(JSONObject().put("id", "i1").put("kind", "text").put("at", 1).put("text", text).put("pictures", JSONArray(pictures)))
    private fun placed(answer: ChatItem) = ShownPicture.placed(ChatMarkdown.read(answer.text), answer)

    @Test fun aFilmStandsWhereItIsWrittenAndWhatIsNotNamedUnderTheWords() {
        val one = item(JSONObject("""{"id":"i1","kind":"text","at":1,"text":"See:\n\n![The run](out/run.mp4)\n\nand hear it.","media":[
            {"n":0,"file":"/orbit/out/run.mp4","type":"video/mp4","play":"film","bytes":9,"w":640,"h":360,"as":"out/run.mp4"},{"n":1,"file":"/orbit/a.wav","type":"audio/wav","play":"sound","bytes":9}]}"""))
        val blocks = placed(one)
        val shown = (blocks[1] as MdBlock.Pictures).shown.single()
        assertEquals("The run" to "run.mp4", shown.words to (shown.state as ShownPicture.State.Plays).media.name)
        assertEquals(listOf("a.wav"), ShownPicture.playing(one, blocks).map { it.name })
        assertEquals(listOf("run.mp4", "a.wav"), ShownPicture.playing(one, ChatMarkdown.read(one.text)).map { it.name })
    }

    @Test fun aPictureStandsWhereItIsWritten() {
        val told = """[{"as":"shots/a.png","file":"/orbit/shots/a.png","type":"image/png","bytes":9,"w":800,"h":400},{"as":"b.png","why":"gone"},
            {"file":"/orbit/c.png","type":"image/png","bytes":9,"w":8,"h":8}]"""
        val one = answer("Look:\n\n![The new page](shots/a.png) ![](b.png)\n\n- ![Out](https://example.com/x.png)\n\nSee ![a](shots/a.png) here.", told)
        val blocks = placed(one)
        val shown = (blocks[1] as MdBlock.Pictures).shown
        assertEquals(listOf("The new page", "b.png"), shown.map { it.name })
        assertEquals(0, (shown[0].state as ShownPicture.State.There).picture.n)
        assertEquals(ShownPicture.State.Not(ShownPicture.Why.Gone), shown[1].state)
        // One of the web waits for a press, in a list, too; one among words stays a link in them.
        val inner = blocks[2].inside.single().second as MdBlock.Pictures
        assertEquals(ShownPicture.State.Web("https://example.com/x.png"), inner.shown.single().state)
        assertTrue(blocks[3] is MdBlock.Paragraph)
        // The one it names in other words stands under it.
        assertEquals(listOf("c.png"), ShownPicture.others(one, blocks).map { it.name })
        // One that nothing is known of stays words.
        assertTrue(placed(answer("![x](y.png)", "[]")).single() is MdBlock.Paragraph)
        // A program of before says the file alone.
        assertTrue(placed(answer("![x](./c.png)", told)).single() is MdBlock.Pictures)
        assertTrue(ShownPicture.leads("/orbit/c.png", "/orbit/c.png"))
        assertFalse(ShownPicture.leads("c.png", "/orbit/abc.png"))
    }

    @Test fun aPictureIsAsLargeAsItIsAndNeverWiderThanItsColumn() {
        assertEquals(100f to 50f, ShownPicture.size(100f, 50f))
        assertEquals(480f to 240f, ShownPicture.size(2000f, 1000f))
        assertEquals(300f to 150f, ShownPicture.size(2000f, 1000f, 300f))
        assertEquals(16f to 480f, ShownPicture.size(2f, 4000f))
    }

    @Test fun onlyAnHttpsAddressWithoutANameInItIsFetched() {
        assertEquals("https://example.com/a.png", ShownPicture.web("//example.com/a.png"))
        for (no in listOf("http://example.com/a.png", "https://ada:pw@example.com/a.png", "https://", "file:///etc/hosts", "data:image/png;base64,AA", "a.png")) assertNull(no, ShownPicture.web(no))
        assertEquals("xn--pple-43d.com", ShownPicture.host("https://аpple.com/x"))
    }

    private class Told(url: URL, private val code: Int, private val to: String? = null, private val data: ByteArray = ByteArray(0), private val says: Long = -1) : HttpURLConnection(url) {
        override fun connect() = Unit
        override fun disconnect() = Unit
        override fun usingProxy() = false
        override fun getResponseCode() = code
        override fun getHeaderField(name: String) = if (name == "Location") to else null
        override fun getContentLengthLong() = says
        override fun getInputStream() = ByteArrayInputStream(data)
    }

    @Test fun aPictureOfTheWebStaysOnHttpsWhereItIsSentOnAndIsNotTooLarge() {
        val asked = ArrayList<String>()
        fun data(vararg told: Pair<String, (URL) -> Told>) = WebPictures.data("https://a.example/1") { url -> asked += "$url"; told.toMap().getValue("$url")(url) }
        assertEquals(3, data("https://a.example/1" to { Told(it, 302, "/2") }, "https://a.example/2" to { Told(it, 200, data = ByteArray(3)) }).size)
        assertEquals(listOf("https://a.example/1", "https://a.example/2"), asked)
        fun lost(told: (URL) -> Told) = try { data("https://a.example/1" to told); 0 } catch (why: WebPictures.Lost) { why.words }
        assertEquals(R.string.shown_not_loaded, lost { Told(it, 302, "http://a.example/2") })
        assertEquals(R.string.shown_not_loaded, lost { Told(it, 302, "https://a.example/1") })
        assertEquals(R.string.shown_not_loaded, lost { Told(it, 404) })
        assertEquals(R.string.shown_large, lost { Told(it, 200, says = 1L shl 30) })
        assertEquals(R.string.shown_large, lost { Told(it, 200, data = ByteArray((20 shl 20) + 1)) })
    }

    private class Kept(val path: String) : Closeable { var closed = false; override fun close() { closed = true } }

    @Test fun aFileIsBroughtAtAPressAndASecondOneStopsIt() {
        val asked = ArrayList<Pair<String, CompletableDeferred<Kept>>>()
        val fetched = ChatFetched<Kept>(CoroutineScope(Job() + Dispatchers.Unconfined), { !it.closed }) { path, _, _, _ -> CompletableDeferred<Kept>().also { asked += path to it }.await() }
        val file = SentFile("notes.pdf", 5, "/orbit/notes.pdf")
        fetched.press(file)
        fetched.press(file)
        assertTrue(fetched.coming.isEmpty() && fetched.lost.isEmpty())
        fetched.press(file)
        asked.last().second.complete(Kept("one"))
        assertEquals("one", fetched.ready?.file?.path)
        // Once it is here it is not fetched again.
        fetched.press(file, share = true)
        assertEquals(2, asked.size)
        assertEquals(true, fetched.ready?.share)
        // Why it did not come is said, and no more of the computer that is there again.
        val away = SentFile("a.zip", null, "/orbit/a.zip")
        fetched.press(away)
        asked.last().second.completeExceptionally(LinkException(Failure.Offline))
        assertEquals(R.string.fetched_away, fetched.lost[away.path])
        fetched.back()
        assertTrue(fetched.lost.isEmpty())
        fetched.press(SentFile("film.mp4", 65L shl 20, "/orbit/film.mp4"))
        assertEquals(R.string.fetched_large, fetched.lost["/orbit/film.mp4"])
        // Of two links that were pressed the later one is shown.
        fetched.ready = null
        val said = ArrayList<Int>()
        fetched.open("/w/a.pdf", says = said::add)
        val first = asked.last().second
        fetched.open("/w/b.pdf", says = said::add)
        first.complete(Kept("a"))
        assertNull(fetched.ready)
        asked.last().second.completeExceptionally(LinkException(Failure.NotFound))
        assertEquals(listOf(R.string.fetched_none), said)
        assertNull(fetched.pressed)
    }

    @Test fun aFileIsToldApartByItsName() {
        assertEquals("PDF", SentFile("a.b.pdf", 1, null).ending)
        assertEquals("", SentFile("Makefile", 1, null).ending)
        assertTrue(SentFile.noText("/w/a.PDF") && SentFile.noText("film.mp4"))
        assertFalse(SentFile.noText("a.svg") || SentFile.noText("notes.md") || SentFile.noText("/w.pdf/a"))
    }

    @Test fun whatWasTypedAsMoreThanWordsLooksSo() {
        assertTrue(ChatTyped.looked("Just words.").isEmpty())
        assertTrue(ChatTyped.looked("- one\n- two").single() is MdBlock.Listing)
        assertTrue((ChatTyped.looked("Run `make` now").single() as MdBlock.Paragraph).spans.any { it.code })
    }

    @Test fun aLinkedFileHasItsWholeWayAndWhetherItWasChangedHere() {
        assertEquals("/orbit/src/a.rs", ChatLink("src/a.rs", null).whole("/orbit/"))
        assertEquals("/web/a.rs", ChatLink("../web/a.rs", null).whole("/orbit"))
        assertEquals("~/a.rs", ChatLink("~/a.rs", null).whole("/orbit"))
        fun step(verb: String) = item(JSONObject().put("id", "s1").put("kind", "step").put("at", 1).put("title", "Edit").put("verb", verb).put("what", "src/a.rs").put("files", JSONArray().put(JSONObject().put("path", "src/a.rs"))))
        assertTrue(changedHere(listOf(step("edit")), "/orbit/src/a.rs", "/orbit"))
        assertFalse(changedHere(listOf(step("read")), "/orbit/src/a.rs", "/orbit"))
        assertFalse(changedHere(listOf(step("edit")), "/orbit/src/b.rs", "/orbit"))
    }
}
