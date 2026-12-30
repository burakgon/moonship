package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

/** What a notification says of a card that can be answered on it: what is asked and why, each once. */
class AlertDeedTest {
    private val turkish = EngineWords(File("src/main/res/raw/engine_words.tsv").readText())

    private fun card(why: String, title: String = "Run this command?", code: String = "node check.mjs", more: JSONObject.() -> Unit = {}): ChatItem {
        var tell: (ByteArray) -> Unit = {}
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            tell = receive
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        val item = JSONObject("""{"id":"a1","kind":"ask","of":"allow","state":"open","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}""")
            .put("title", title).put("code", code).put("why", why).apply(more)
        tell("""{"hello":1,"chat":"9f","epoch":"k","agent":"codex","name":"Codex","folder":"/orbit"}${"\n"}{"n":1,"set":[$item]}${"\n"}""".toByteArray())
        return line.items.single()
    }

    private fun decides(card: ChatItem) = AlertDeed.of(card) as AlertDeed.Decide

    @Test fun whyItIsAskedStandsOverTheCommandAndInOneLineBehindIt() {
        val deed = decides(card("The sandbox blocks Chromium.\nIt may then use the network."))
        assertEquals("Run this command?\nThe sandbox blocks Chromium.\nIt may then use the network.\nnode check.mjs", deed.whole(null))
        // Beside the answers there is one line: what they allow must be in it.
        assertEquals("Run node check.mjs? · The sandbox blocks Chromium. It may then use the network.", deed.line(null))
        assertEquals("Bu komut çalıştırılsın mı?\nThe sandbox blocks Chromium.\nArdından ağı kullanabilir.\nnode check.mjs", deed.whole(turkish))
        assertEquals("node check.mjs çalıştırılsın mı? · The sandbox blocks Chromium. Ardından ağı kullanabilir.", deed.line(turkish))
    }

    @Test fun whoseItIsIsSaidInTheWholeAndNotInTheLine() {
        val deed = decides(card("For a sub-agent: Turing\nTo measure it"))
        assertEquals("Bu komut çalıştırılsın mı?\nBir alt ajan için: Turing\nTo measure it\nnode check.mjs", deed.whole(turkish))
        assertEquals("node check.mjs çalıştırılsın mı? · To measure it", deed.line(turkish))
        assertEquals("Run node check.mjs?", decides(card("For a sub-agent")).line(null))
    }

    @Test fun withoutAReasonItSaysWhatAlone() {
        val deed = decides(card(""))
        assertEquals("Run this command?\nnode check.mjs", deed.whole(null))
        assertEquals("Run node check.mjs?", deed.line(null))
        // A question that says itself what it is about.
        assertEquals("Allow access to e.com?", decides(card("", title = "Allow access to e.com?", code = "npm ci")).line(null))
    }

    @Test fun onlyWhatWasShownIsAnswered() {
        val shown = decides(card("To measure it")).shown
        assertEquals(shown, decides(card("To measure it")).shown)
        for (other in listOf(card("To measure it all"), card("To measure it", code = "node check.mjs --all"), card("To measure it", title = "Run it outside?")))
            assertNotEquals(shown, decides(other).shown)
        // What has no room there is answered in the app.
        assertEquals(AlertDeed.Open, AlertDeed.of(card("word ".repeat(70))))
        assertEquals(AlertDeed.Open, AlertDeed.of(card("one\ntwo\nthree\nfour\nfive")))
        assertEquals(AlertDeed.Open, AlertDeed.of(card("It can change files here.") { put("trust", true) }))
    }
}
